//! Compiles a policy into one action trie per resource type.
//!
//! Every rule is resolved here against the element tree: a path rule to the
//! element it names, a type rule to every element of that type. What is left
//! for the walk over a resource is to read, at each element, the action the
//! trie holds for it. Extension rules are the exception, as an extension is
//! known by its url only once it is met.

use crate::{
    policy::{self, Action, Generalize, PolicyError, TargetKey, invalid},
    schema::{Element, Schema, TypeKind, is_system_type},
    transform::{Assign, replacement},
};
use haste_fhir_model::{
    FHIRRelease, shared::generated::resources::DeidentificationPolicy,
    terminology::Deidentificationpolicydefault as DefaultCode,
};
use haste_reflect::MetaValue;
use std::{
    collections::{HashMap, HashSet},
    fmt, ptr,
    sync::Arc,
};

/// How many elements a rule's path names below its type. What is compiled under
/// a path is as deep as the path, and the elements FHIR defines are far
/// shallower.
const MAX_PATH_ELEMENTS: usize = 32;

/// How many nodes a policy compiles to. Without path rules it is one for each
/// type and backbone element: 704 in R4, 875 in R5. A path rule adds one for
/// each element it passes, and again for every set of other path rules that
/// reach the element with it: paths through each other's types (extensions in
/// extensions) multiply, which is what this bounds.
const MAX_NODES: usize = 10_000;

pub(crate) type NodeId = usize;
pub(crate) type ActionId = usize;

/// What a rule does to the element it targets, fitted to that element's type.
pub(crate) enum Act {
    Keep,
    Redact,
    Substitute(Assign),
    Generalize(Generalize),
    /// An action that takes a project key. See [`Action::Keyed`].
    Keyed(&'static str),
}

impl Act {
    /// The action's code in the policy.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Act::Keep => "keep",
            Act::Redact => "redact",
            Act::Substitute(_) => "substitute",
            Act::Generalize(_) => "generalize",
            Act::Keyed(code) => code,
        }
    }
}

/// What decided how an element is treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A rule naming the element's path.
    Path,
    /// A rule naming the extension's url.
    Extension,
    /// A rule naming the element's type.
    Type,
    /// A `keep` on an element that holds this one.
    Inherited,
    /// No rule: the policy's default.
    Default,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    pub action: ActionId,
    pub source: Source,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// A FHIR primitive: a value, with an id and extensions of its own.
    Primitive,
    /// A bare value: a resource id, an element id.
    System,
    /// An element with children, and the node that lists them.
    Node(NodeId),
    /// A resource inside a resource, whose node is known by its type.
    Resource,
    /// Never touched: the url that says which extension an extension is.
    Fixed,
}

/// How an element is treated when its value is of one type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    /// The path or type rule for the element, if there is one.
    pub rule: Option<Rule>,
    pub kind: Kind,
}

/// One of the types a choice element can take.
#[derive(Debug)]
pub(crate) struct Variant {
    pub type_name: Arc<str>,
    /// The element as it is named with this type: `valueQuantity`.
    pub name: Arc<str>,
    pub slot: Slot,
}

#[derive(Debug)]
pub(crate) enum Shape {
    Single(Slot),
    /// A choice element: its types, ordered by name.
    Choice(Box<[Variant]>),
}

#[derive(Debug)]
pub(crate) struct Edge {
    pub name: Arc<str>,
    pub required: bool,
    /// Holds extensions, which are also matched by url.
    pub extension: bool,
    pub shape: Shape,
}

impl Edge {
    fn variant(&self, value: &dyn MetaValue) -> Option<&Variant> {
        match &self.shape {
            Shape::Single(_) => None,
            Shape::Choice(variants) => {
                let type_name = value.fhir_type();
                variants
                    .binary_search_by(|variant| (*variant.type_name).cmp(type_name))
                    .ok()
                    .map(|found| &variants[found])
            }
        }
    }

    /// The slot for `value`: of a choice element, the one for its type.
    pub(crate) fn slot(&self, value: &dyn MetaValue) -> Option<&Slot> {
        match &self.shape {
            Shape::Single(slot) => Some(slot),
            Shape::Choice(_) => self.variant(value).map(|variant| &variant.slot),
        }
    }

    /// The element's name with `value` in it: a choice is named with its type.
    pub(crate) fn label(&self, value: &dyn MetaValue) -> &str {
        self.variant(value)
            .map_or(&self.name, |variant| &variant.name)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Node {
    pub edges: Box<[Edge]>,
}

/// The policy's action for an element no rule matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultAction {
    Keep,
    Redact,
}

/// A policy ready to apply: every rule resolved to the elements it covers.
pub struct CompiledPolicy {
    pub(crate) default: DefaultAction,
    pub(crate) actions: Box<[Act]>,
    pub(crate) nodes: Box<[Node]>,
    /// The node of each resource type.
    pub(crate) roots: HashMap<Arc<str>, NodeId>,
    /// Extension rules, by url.
    pub(crate) extensions: HashMap<String, ActionId>,
    /// The extensions of a primitive, which no node lists: a primitive is
    /// where the trie ends.
    pub(crate) extension: Edge,
}

impl fmt::Debug for CompiledPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompiledPolicy")
            .field("default", &self.default)
            .field("actions", &self.actions.len())
            .field("nodes", &self.nodes.len())
            .field("roots", &self.roots.len())
            .finish_non_exhaustive()
    }
}

/// The path rules, as a trie from the type each path starts at.
#[derive(Debug, Default)]
struct PathRules {
    action: Option<ActionId>,
    children: HashMap<Arc<str>, PathRules>,
    /// Under a choice element, the rules that name one of its types.
    variants: HashMap<Arc<str>, PathRules>,
}

#[derive(Default)]
struct Rules {
    paths: HashMap<Arc<str>, PathRules>,
    types: HashMap<Arc<str>, ActionId>,
    extensions: HashMap<String, ActionId>,
}

/// Fits an action to the types its target can take: a replacement has to be
/// of the one type it replaces, and a reduction has to apply to at least one.
fn fit(
    release: FHIRRelease,
    action: Action,
    types: &[Arc<str>],
    at: &str,
) -> Result<Act, PolicyError> {
    Ok(match action {
        Action::Keep => Act::Keep,
        Action::Redact => Act::Redact,
        Action::Keyed(code) => Act::Keyed(code),
        Action::Substitute(value) => {
            let [type_name] = types else {
                return Err(invalid(
                    at,
                    "substitute needs a target of one type: name the type of a choice element, as in valueString",
                ));
            };
            Act::Substitute(
                replacement(release, type_name, &value).map_err(|error| invalid(at, error))?,
            )
        }
        Action::Generalize(generalize) => {
            if let Some(reduce) = generalize
                .reductions()
                .find(|reduce| !types.iter().any(|t| reduce.fits(t)))
            {
                return Err(invalid(
                    at,
                    format!(
                        "generalize to '{reduce}' does not apply to {}",
                        types.iter().map(|t| &**t).collect::<Vec<_>>().join(" or ")
                    ),
                ));
            }
            Act::Generalize(generalize)
        }
    })
}

/// Checks every rule against the element tree and files it by what it targets.
fn rules(
    schema: &Schema,
    policy: &DeidentificationPolicy,
) -> Result<(Rules, Vec<Act>), PolicyError> {
    let mut rules = Rules::default();
    let mut actions = Vec::new();
    let mut seen = HashSet::new();
    for (index, rule) in policy.rule.iter().flatten().enumerate() {
        let at = format!("DeidentificationPolicy.rule[{index}]");
        let key = policy::target_key(rule).ok_or_else(|| {
            invalid(
                &at,
                "target requires exactly one of path, type and extension",
            )
        })?;
        let action = policy::action(rule, &at)?;
        let id = actions.len();
        match &key {
            TargetKey::Path(path) => {
                if path.split('.').count() > MAX_PATH_ELEMENTS + 1 {
                    return Err(invalid(
                        &at,
                        format!("a path names at most {MAX_PATH_ELEMENTS} elements below its type"),
                    ));
                }
                let resolved = schema
                    .resolve(path)
                    .ok_or_else(|| invalid(&at, format!("unknown element path '{path}'")))?;
                if resolved.names_extension_url() {
                    return Err(invalid(
                        &at,
                        "the url of an extension is what tells extensions apart and stays as it is: target the extension by its url",
                    ));
                }
                actions.push(fit(schema.release(), action, &resolved.types(), &at)?);
                let root = rules.paths.entry(resolved.root.clone()).or_default();
                resolved
                    .steps
                    .iter()
                    .fold(root, |node, (element, variant)| {
                        let node = node.children.entry(element.name.clone()).or_default();
                        match variant {
                            Some(variant) => node.variants.entry((*variant).clone()).or_default(),
                            None => node,
                        }
                    })
                    .action = Some(id);
            }
            TargetKey::Type(kind) => {
                if !schema.is_datatype(kind) {
                    return Err(invalid(&at, format!("unknown datatype '{kind}'")));
                }
                let kind = Arc::<str>::from(kind.as_str());
                actions.push(fit(
                    schema.release(),
                    action,
                    std::slice::from_ref(&kind),
                    &at,
                )?);
                rules.types.insert(kind, id);
            }
            TargetKey::Extension(url) => {
                actions.push(fit(
                    schema.release(),
                    action,
                    &[Arc::from("Extension")],
                    &at,
                )?);
                rules.extensions.insert(url.clone(), id);
            }
        }
        if !seen.insert(key) {
            return Err(invalid(&at, "duplicate target"));
        }
    }
    Ok((rules, actions))
}

struct Builder<'a> {
    schema: &'a Schema,
    rules: &'a Rules,
    nodes: Vec<Node>,
    /// The nodes built so far, by type or backbone element and the path rules
    /// that reach into it from the elements above. Elements with the same of
    /// both share the one node, which is also what ends the recursion of types
    /// that hold themselves: under a rule as well, since the rules reaching
    /// into such a type repeat once the rule's path is used up.
    built: HashMap<(&'a str, Vec<*const PathRules>), NodeId>,
    /// The nodes that have an id and no edges yet, with what [`node`](Self::node)
    /// was given for them. A list, not recursion: paths through each other's
    /// types nest nodes thousands deep.
    pending: Vec<(NodeId, &'a str, Vec<&'a PathRules>)>,
    /// The policy needs more than [`MAX_NODES`]: it is refused, and nothing
    /// more is built.
    exceeded: bool,
}

impl<'a> Builder<'a> {
    /// The path rules that start at `key`: at the type, or at a type it
    /// specializes, nearest first. A backbone element has those of its base.
    fn rooted(&self, key: &'a str) -> impl Iterator<Item = &'a PathRules> {
        let start = if self.schema.kind(key).is_some() {
            key
        } else {
            "BackboneElement"
        };
        let (schema, rules) = (self.schema, self.rules);
        schema
            .lineage(start)
            .filter_map(move |name| rules.paths.get(name))
    }

    /// The node of `key` under the path rules that reach into it from the
    /// elements above: `inherited`, most specific first. A new one has no edges
    /// until [`build`](Self::build) gives it them.
    fn node(&mut self, key: &'a str, inherited: &[&'a PathRules]) -> NodeId {
        let reached_by = inherited.iter().map(|rules| ptr::from_ref(*rules));
        let built = (key, reached_by.collect());
        if let Some(id) = self.built.get(&built) {
            return *id;
        }
        let id = self.nodes.len();
        if id == MAX_NODES {
            self.exceeded = true;
            return 0;
        }
        self.nodes.push(Node::default());
        self.built.insert(built, id);
        self.pending.push((id, key, inherited.to_vec()));
        id
    }

    /// Gives every pending node its edges, and the nodes those lead to theirs.
    fn build(&mut self) {
        let schema = self.schema;
        while let Some((id, key, inherited)) = self.pending.pop() {
            if self.exceeded {
                return;
            }
            let reaching: Vec<&PathRules> = inherited.into_iter().chain(self.rooted(key)).collect();
            let edges = schema
                .children(key)
                .iter()
                .map(|element| self.edge(key, element, &reaching))
                .collect();
            self.nodes[id].edges = edges;
        }
    }

    fn edge(&mut self, key: &str, element: &'a Element, reaching: &[&'a PathRules]) -> Edge {
        let rules: Vec<&PathRules> = reaching
            .iter()
            .filter_map(|rules| rules.children.get(&element.name))
            .collect();
        let shape = if element.choice {
            let mut variants: Vec<Variant> = element
                .types
                .iter()
                .map(|type_name| {
                    // A rule naming the type comes before one for any type.
                    let action = rules.iter().find_map(|rules| {
                        rules
                            .variants
                            .get(type_name)
                            .and_then(|v| v.action)
                            .or(rules.action)
                    });
                    let below: Vec<&PathRules> = rules
                        .iter()
                        .filter_map(|rules| rules.variants.get(type_name))
                        .collect();
                    Variant {
                        type_name: type_name.clone(),
                        name: element.variant_name(type_name).into(),
                        slot: self.slot(key, element, type_name, action, &below),
                    }
                })
                .collect();
            variants.sort_by(|a, b| a.type_name.cmp(&b.type_name));
            Shape::Choice(variants.into())
        } else {
            let type_name = element.types.first().map_or("", |t| &**t);
            let action = rules.iter().find_map(|rules| rules.action);
            Shape::Single(self.slot(key, element, type_name, action, &rules))
        };
        Edge {
            name: element.name.clone(),
            required: element.required,
            extension: !element.choice && element.types.iter().any(|t| &**t == "Extension"),
            shape,
        }
    }

    fn slot(
        &mut self,
        key: &str,
        element: &'a Element,
        type_name: &'a str,
        path_action: Option<ActionId>,
        below: &[&'a PathRules],
    ) -> Slot {
        let rule = path_action
            .map(|action| Rule {
                action,
                source: Source::Path,
            })
            .or_else(|| {
                self.rules.types.get(type_name).map(|action| Rule {
                    action: *action,
                    source: Source::Type,
                })
            });
        let below: Vec<&PathRules> = below
            .iter()
            .copied()
            .filter(|rules| !rules.children.is_empty())
            .collect();
        let kind = if key == "Extension" && &*element.name == "url" {
            Kind::Fixed
        } else if let Some(child) = self.schema.child_key(element, type_name) {
            Kind::Node(self.node(child, &below))
        } else if is_system_type(type_name) {
            Kind::System
        } else {
            match self.schema.kind(type_name) {
                Some(TypeKind::Resource) => Kind::Resource,
                Some(TypeKind::Primitive) => Kind::Primitive,
                // A type without a definition is one opaque value.
                _ => Kind::System,
            }
        };
        Slot { rule, kind }
    }
}

impl CompiledPolicy {
    /// Checks `policy` against `schema` and compiles it. The policy is taken
    /// as it is: one that is `basedOn` another is merged over it first, with
    /// [`merge`](crate::merge).
    ///
    /// # Errors
    ///
    /// A [`PolicyError`] naming the first rule that is wrong, and why: a
    /// target that names no element or datatype, a duplicate target, an action
    /// given a parameter that is missing, does not apply to it, or does not
    /// fit the type of its target. Or the rules together, when their paths
    /// reach into more elements than a policy is compiled for.
    pub fn compile(schema: &Schema, policy: &DeidentificationPolicy) -> Result<Self, PolicyError> {
        let version = policy.version.value.as_deref().unwrap_or_default();
        if !policy::is_semver(version) {
            return Err(invalid(
                "DeidentificationPolicy.version",
                "must be a SemVer version such as 1.0.0",
            ));
        }
        let default = match &policy.default {
            code if *code == DefaultCode::keep() => DefaultAction::Keep,
            code if *code == DefaultCode::redact() => DefaultAction::Redact,
            _ => {
                return Err(invalid(
                    "DeidentificationPolicy.default",
                    "must be redact or keep",
                ));
            }
        };
        let (rules, actions) = rules(schema, policy)?;
        let mut builder = Builder {
            schema,
            rules: &rules,
            nodes: Vec::new(),
            built: HashMap::new(),
            pending: Vec::new(),
            exceeded: false,
        };
        let roots = schema
            .resource_types()
            .map(|name| (name.clone(), builder.node(name, &[])))
            .collect();
        let extension = Edge {
            name: Arc::from("extension"),
            required: false,
            extension: true,
            shape: Shape::Single(Slot {
                rule: rules.types.get("Extension").map(|action| Rule {
                    action: *action,
                    source: Source::Type,
                }),
                kind: Kind::Node(builder.node("Extension", &[])),
            }),
        };
        builder.build();
        if builder.exceeded {
            return Err(invalid(
                "DeidentificationPolicy.rule",
                "the path rules reach into too many elements: use fewer of them, or shorter paths",
            ));
        }
        let nodes = builder.nodes.into();
        Ok(Self {
            default,
            actions: actions.into(),
            nodes,
            roots,
            extensions: rules.extensions,
            extension,
        })
    }
}
