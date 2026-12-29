//! Assembles the profiles and value sets one validation needs into a
//! [`ProfileGraph`], and caches compiled profiles, value set codes and whole
//! graphs for as long as the resolver keeps handing out the same resources.
//!
//! Every cache is keyed by the identity of the `Arc<Resource>` the resolver
//! returned and holds a `Weak` to it. An entry is current while that `Arc` is
//! still alive somewhere, which for the server means the resolver's own cache
//! still serves it; once the resolver drops a resource (its TTL passed, a
//! package was installed), the entry is stale and the next validation builds
//! it again. The `Weak` also keeps the allocation from being reused, so a key
//! can never match a different resource.

use std::{
    collections::{HashMap, HashSet},
    iter,
    sync::{Arc, LazyLock, PoisonError, RwLock, Weak},
};

use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;

use crate::{
    compile::{
        CompileError, CompiledProfile, DiscriminatorKind, DiscriminatorPath, Node, NodeId, compile,
    },
    slicing::{ValueSetCodes, ValueSetWalk, value_set_codes},
};

/// The closure of profiles one validation can reach, with the discriminator
/// matchers of every slice resolved.
#[derive(Debug)]
pub(crate) struct ProfileGraph {
    /// `profiles[0]` is the profile being validated.
    pub profiles: Vec<GraphProfile>,
    /// Every resource the graph was built from.
    sources: Vec<Weak<Resource>>,
}

#[derive(Debug)]
pub(crate) struct GraphProfile {
    pub compiled: Arc<CompiledProfile>,
    /// What each canonical slot of `compiled` resolved to.
    pub links: Vec<Link>,
    /// One per `(slice, discriminator)` pair, at the slice's `matchers` offset.
    pub matchers: Vec<Matcher>,
}

#[derive(Debug, Clone)]
pub(crate) enum Link {
    Profile(usize),
    /// The resolver does not know the canonical.
    Missing(String),
    NotStructureDefinition,
    NoRootElement,
}

impl Link {
    /// The error validation reports when a value reaches a link that is not a
    /// profile.
    pub(crate) fn error(&self) -> OperationOutcomeError {
        match self {
            Link::Profile(_) => unreachable!("a resolved profile is not an error"),
            Link::Missing(canonical) => OperationOutcomeError::error(
                IssueType::exception(),
                format!("Failed to resolve profile canonical: {canonical}"),
            ),
            Link::NotStructureDefinition => OperationOutcomeError::error(
                IssueType::invalid(),
                "Profile resource must be a StructureDefinition".to_string(),
            ),
            Link::NoRootElement => OperationOutcomeError::error(
                IssueType::exception(),
                "Invalid element path: /snapshot/element/0".to_string(),
            ),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Matcher {
    /// The element whose `fixed[x]`, `pattern[x]`, binding or types decide the
    /// slice: a graph profile and a node in it.
    pub target: Result<(usize, NodeId), TargetError>,
    pub binding: BindingCodes,
}

/// Why a discriminator path has no target element; reported when a value is
/// tested against the slice, as before.
#[derive(Debug, Clone)]
pub(crate) enum TargetError {
    /// No element on the path.
    NotFound,
    /// A profile on the path could not be used.
    Link(Link),
}

/// For a `value` discriminator on a slice defined by its binding alone, the
/// codes that binding allows.
#[derive(Debug)]
pub(crate) enum BindingCodes {
    /// The target has no binding, or has a fixed value or pattern instead.
    None,
    Codes(Arc<ValueSetCodes>),
    /// A mandatory slice whose value set cannot be resolved; reported when a
    /// value is tested against the slice.
    Unresolvable(String),
}

impl ProfileGraph {
    fn is_current(&self) -> bool {
        self.sources.iter().all(|source| source.strong_count() > 0)
    }
}

/// A cache keyed by the address of an `Arc<Resource>`, valid while that `Arc`
/// is alive.
struct ResourceCache<T>(RwLock<HashMap<usize, (Weak<Resource>, T)>>);

/// Above this many entries an insert first drops the stale ones.
const SWEEP_ABOVE: usize = 256;

impl<T: Clone> ResourceCache<T> {
    fn new() -> Self {
        Self(RwLock::new(HashMap::new()))
    }

    fn get(&self, resource: &Arc<Resource>, current: impl Fn(&T) -> bool) -> Option<T> {
        let cache = self.0.read().unwrap_or_else(PoisonError::into_inner);
        cache
            .get(&key(resource))
            .filter(|(source, value)| source.strong_count() > 0 && current(value))
            .map(|(_, value)| value.clone())
    }

    fn insert(&self, resource: &Arc<Resource>, value: T, current: impl Fn(&T) -> bool) {
        let mut cache = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= SWEEP_ABOVE {
            cache.retain(|_, (source, value)| source.strong_count() > 0 && current(value));
        }
        cache.insert(key(resource), (Arc::downgrade(resource), value));
    }
}

#[cfg(test)]
impl<T> ResourceCache<T> {
    fn holds(&self, resource: &Arc<Resource>) -> bool {
        let cache = self.0.read().unwrap_or_else(PoisonError::into_inner);
        cache.contains_key(&key(resource))
    }
}

fn key(resource: &Arc<Resource>) -> usize {
    Arc::as_ptr(resource) as usize
}

fn always<T>(_: &T) -> bool {
    true
}

type Compiled = Result<Arc<CompiledProfile>, Link>;

static COMPILED: LazyLock<ResourceCache<Compiled>> = LazyLock::new(ResourceCache::new);
/// A value set's codes and the resources (it and the value sets it includes)
/// they were read from.
#[derive(Debug)]
struct ValueSetEntry {
    codes: Option<Arc<ValueSetCodes>>,
    sources: Vec<Weak<Resource>>,
}

static VALUE_SETS: LazyLock<ResourceCache<Arc<ValueSetEntry>>> = LazyLock::new(ResourceCache::new);
static GRAPHS: LazyLock<ResourceCache<Arc<ProfileGraph>>> = LazyLock::new(ResourceCache::new);

/// `resource` compiled, or why it cannot be.
fn compile_resource(resource: &Resource) -> Compiled {
    match resource.as_structure_definition() {
        Some(sd) => compile(sd).map(Arc::new).map_err(|error| match error {
            CompileError::NoRootElement => Link::NoRootElement,
        }),
        None => Err(Link::NotStructureDefinition),
    }
}

/// The compiled form of `resource`, or why it has none.
fn compiled(resource: &Arc<Resource>) -> Compiled {
    if let Some(compiled) = COMPILED.get(resource, always) {
        return compiled;
    }
    let compiled = compile_resource(resource);
    COMPILED.insert(resource, compiled.clone(), always);
    compiled
}

/// The graph for `root`, from the cache when the resolver still serves every
/// resource it was built from.
///
/// A root that is not `kept` is one no resolver serves (a draft, a resource
/// read for this validation alone): it is never given again, so its compiled
/// form and its graph are built for this validation and dropped with it. Kept,
/// each would stay in the cache until the next sweep.
///
/// # Errors
///
/// Returns the resolver's error, or an error when `root` is not a
/// `StructureDefinition` with a snapshot.
pub(crate) async fn graph_for(
    resolver: &impl CanonicalResolver,
    root: &Arc<Resource>,
    kept: bool,
) -> Result<Arc<ProfileGraph>, OperationOutcomeError> {
    if !kept {
        return Ok(Arc::new(
            assemble(resolver, root, compile_resource(root)).await?,
        ));
    }
    if let Some(graph) = GRAPHS.get(root, |graph| graph.is_current()) {
        return Ok(graph);
    }
    let graph = Arc::new(assemble(resolver, root, compiled(root)).await?);
    GRAPHS.insert(root, graph.clone(), |graph| graph.is_current());
    Ok(graph)
}

/// How many distinct canonicals one graph may resolve: each is a resolver call
/// and, when it resolves, a profile to link and match.
const MAX_GRAPH_CANONICALS: usize = 512;

async fn assemble(
    resolver: &impl CanonicalResolver,
    root: &Arc<Resource>,
    root_compiled: Compiled,
) -> Result<ProfileGraph, OperationOutcomeError> {
    let mut sources = vec![Arc::downgrade(root)];
    let mut profiles = vec![GraphProfile {
        compiled: root_compiled.map_err(|link| link.error())?,
        links: Vec::new(),
        matchers: Vec::new(),
    }];
    let mut by_canonical: HashMap<String, Link> = HashMap::new();
    // The root answers to its own canonical like every other profile does, so
    // a profile that names itself is not added a second time.
    if let Some(url) = root.as_structure_definition().and_then(|sd| sd.url()) {
        by_canonical.insert(url.to_string(), Link::Profile(0));
    }

    // Every profile reachable through `type.profile`, breadth first. A
    // canonical the resolver does not know, or that is not a usable
    // StructureDefinition, is linked to the error to report if a value reaches
    // it; a branch no value takes never fails a validation.
    let mut next = 0;
    while next < profiles.len() {
        let canonicals = profiles[next].compiled.canonicals.clone();
        let mut links = Vec::with_capacity(canonicals.len());
        for canonical in canonicals {
            let link = if let Some(link) = by_canonical.get(&canonical) {
                link.clone()
            } else {
                if by_canonical.len() >= MAX_GRAPH_CANONICALS {
                    return Err(OperationOutcomeError::error(
                        IssueType::too_costly(),
                        format!("Profile refers to more than {MAX_GRAPH_CANONICALS} profiles"),
                    ));
                }
                let link = link(resolver, &canonical, &mut profiles, &mut sources).await?;
                by_canonical.insert(canonical, link.clone());
                link
            };
            links.push(link);
        }
        profiles[next].links = links;
        next += 1;
    }

    for index in 0..profiles.len() {
        let matchers = matchers(resolver, &profiles, index, &mut sources).await?;
        profiles[index].matchers = matchers;
    }

    Ok(ProfileGraph { profiles, sources })
}

/// Resolves `canonical`, adding its profile to the graph when it has one.
async fn link(
    resolver: &impl CanonicalResolver,
    canonical: &str,
    profiles: &mut Vec<GraphProfile>,
    sources: &mut Vec<Weak<Resource>>,
) -> Result<Link, OperationOutcomeError> {
    let Some(resource) = resolver
        .resolve(AnyResourceType::StructureDefinition, canonical)
        .await?
    else {
        return Ok(Link::Missing(canonical.to_string()));
    };
    Ok(match compiled(&resource) {
        Ok(compiled) => {
            sources.push(Arc::downgrade(&resource));
            profiles.push(GraphProfile {
                compiled,
                links: Vec::new(),
                matchers: Vec::new(),
            });
            Link::Profile(profiles.len() - 1)
        }
        Err(link) => link,
    })
}

async fn matchers(
    resolver: &impl CanonicalResolver,
    profiles: &[GraphProfile],
    index: usize,
    sources: &mut Vec<Weak<Resource>>,
) -> Result<Vec<Matcher>, OperationOutcomeError> {
    let compiled = &profiles[index].compiled;
    let mut matchers = Vec::with_capacity(compiled.matcher_count);
    for node in &compiled.nodes {
        for slicing in &node.slicings {
            let Ok(discriminators) = &slicing.discriminators else {
                continue;
            };
            for slice in &slicing.slices {
                debug_assert_eq!(matchers.len(), slice.matchers);
                for discriminator in discriminators {
                    let mut visited = HashSet::new();
                    let target = match &discriminator.path {
                        DiscriminatorPath::This => Ok((index, slice.node)),
                        DiscriminatorPath::Members(segments) => {
                            find_target(profiles, index, slice.node, segments, 0, &mut visited)
                        }
                        DiscriminatorPath::Expression(expression) => find_target(
                            profiles,
                            index,
                            slice.node,
                            &expression_segments(expression),
                            0,
                            &mut visited,
                        ),
                    };
                    let binding = match target {
                        Ok((profile, node)) if discriminator.kind == DiscriminatorKind::Value => {
                            binding_codes(
                                resolver,
                                &profiles[profile].compiled.nodes[node],
                                compiled.nodes[slice.node].min,
                                sources,
                            )
                            .await?
                        }
                        _ => BindingCodes::None,
                    };
                    matchers.push(Matcher { target, binding });
                }
            }
        }
    }
    Ok(matchers)
}

/// The segments an expression discriminator path would walk, for finding its
/// target element: the `FHIRPath` form is only used for the values.
fn expression_segments(expression: &str) -> Vec<String> {
    expression
        .replace("$this", "")
        .split('.')
        .filter(|segment| !segment.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Deepest chain of elements and profiles a discriminator path may cross.
const MAX_TARGET_DEPTH: usize = 32;

/// A point of the search: a node of a profile with so many segments left.
type SearchPoint = (usize, NodeId, usize);

/// The element `segments` lead to from `node`: at each step a profile the
/// element's type names is searched before the element's own children, as the
/// element path search always has, and a profile that cannot be used stops the
/// search with its error.
fn find_target(
    profiles: &[GraphProfile],
    profile: usize,
    node: NodeId,
    segments: &[String],
    depth: usize,
    visited: &mut HashSet<SearchPoint>,
) -> Result<(usize, NodeId), TargetError> {
    let Some((segment, rest)) = segments.split_first() else {
        return Ok((profile, node));
    };
    // Profiles may link in cycles, and a point the search has been through
    // did not lead to the target, or the search would have ended there.
    if depth > MAX_TARGET_DEPTH || !visited.insert((profile, node, segments.len())) {
        return Err(TargetError::NotFound);
    }
    let graph_profile = &profiles[profile];
    let current = &graph_profile.compiled.nodes[node];
    for slot in current
        .types
        .iter()
        .flatten()
        .flat_map(|type_| &type_.profiles)
    {
        match &graph_profile.links[*slot] {
            Link::Profile(nested) => {
                if let Ok(found) = find_target(profiles, *nested, 0, segments, depth + 1, visited) {
                    return Ok(found);
                }
            }
            link => return Err(TargetError::Link(link.clone())),
        }
    }
    all_children(current)
        .filter(|child| {
            let child = &graph_profile.compiled.nodes[*child];
            child.segment == *segment || child.field == *segment
        })
        .find_map(|child| find_target(profiles, profile, child, rest, depth + 1, visited).ok())
        .ok_or(TargetError::NotFound)
}

/// Every child of `node` in snapshot order, the named slices included.
///
/// Validation walks `children` alone, since a slice applies only to the values
/// its slicing group assigns to it, but a discriminator path may name an
/// element inside a slice. Node ids are snapshot indices and a slicing group
/// holds the slices that directly follow its root, so emitting each group's
/// slices after their root restores the original order.
fn all_children(node: &Node) -> impl Iterator<Item = NodeId> + '_ {
    node.children.iter().flat_map(move |child| {
        let slices = node
            .slicings
            .iter()
            .find(|slicing| slicing.root == *child)
            .map_or(&[][..], |slicing| slicing.slices.as_slice());
        iter::once(*child).chain(slices.iter().map(|slice| slice.node))
    })
}

/// For a `value` discriminator on a slice defined by its binding alone (no
/// `fixed[x]` or `pattern[x]`), the codes that binding allows. Only a required
/// binding discriminates; any other allows none. A value set that cannot be
/// resolved allows none, or is reported when the slice is mandatory.
async fn binding_codes(
    resolver: &impl CanonicalResolver,
    target: &Node,
    slice_min: u64,
    sources: &mut Vec<Weak<Resource>>,
) -> Result<BindingCodes, OperationOutcomeError> {
    let Some(binding) = target
        .binding
        .as_ref()
        .filter(|_| target.fixed.is_none() && target.pattern.is_none())
    else {
        return Ok(BindingCodes::None);
    };
    let Some(url) = binding.value_set.as_deref().filter(|_| binding.required) else {
        return Ok(BindingCodes::Codes(Arc::new(ValueSetCodes::default())));
    };
    let codes = match resolver.resolve(AnyResourceType::ValueSet, url).await? {
        None => None,
        Some(resource) => {
            let entry = if let Some(entry) = VALUE_SETS.get(&resource, always) {
                entry
            } else {
                let mut read = Vec::new();
                let codes = value_set_codes(resolver, url, &mut ValueSetWalk::default(), &mut read)
                    .await?
                    .map(Arc::new);
                let entry = Arc::new(ValueSetEntry {
                    codes,
                    sources: read,
                });
                VALUE_SETS.insert(&resource, entry.clone(), always);
                entry
            };
            sources.push(Arc::downgrade(&resource));
            sources.extend(entry.sources.iter().cloned());
            entry.codes.clone()
        }
    };
    Ok(match codes {
        Some(codes) => BindingCodes::Codes(codes),
        None if slice_min == 0 => BindingCodes::Codes(Arc::new(ValueSetCodes::default())),
        None => BindingCodes::Unresolvable(url.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::FHIRRelease;
    use serde_json::json;

    /// A project with no profiles of its own.
    struct Nothing;

    impl CanonicalResolver for Nothing {
        fn resolve(
            &self,
            _resource_type: AnyResourceType,
            _canonical_url: &str,
        ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send
        {
            std::future::ready(Ok(None))
        }
    }

    fn profile() -> Arc<Resource> {
        let profile = json!({
            "resourceType": "StructureDefinition",
            "url": "http://example.org/StructureDefinition/draft",
            "name": "Draft",
            "status": "draft",
            "kind": "resource",
            "abstract": false,
            "type": "Patient",
            "baseDefinition": "http://hl7.org/fhir/StructureDefinition/Patient",
            "derivation": "constraint",
            "snapshot": {
                "element": [{"id": "Patient", "path": "Patient", "min": 0, "max": "*"}]
            }
        });
        Arc::new(FHIRRelease::R4.parse_any_type_value(profile).unwrap())
    }

    #[tokio::test]
    async fn a_profile_validated_once_leaves_nothing_cached() {
        let served = profile();
        graph_for(&Nothing, &served, true).await.unwrap();
        assert!(COMPILED.holds(&served));
        assert!(GRAPHS.holds(&served));

        // A draft is in its own allocation every time it is given.
        let draft = profile();
        let graph = graph_for(&Nothing, &draft, false).await.unwrap();
        assert_eq!(graph.profiles.len(), 1);
        assert!(!COMPILED.holds(&draft));
        assert!(!GRAPHS.holds(&draft));
    }
}
