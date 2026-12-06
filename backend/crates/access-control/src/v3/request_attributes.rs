//! Request-scope attributes: what a policy reads about the instance a request reaches,
//! looked up for that request alone.
//!
//! An attribute declared with scope `request` is a read or a search written as
//! x-fhir-query whose expressions read `%request`, `%principal`'s built-in fields, FHIR
//! environment variables, and at most one hop further: other request-scope attributes
//! that read none themselves. `%target`, the instance an instance-level request reads or
//! writes, is one every policy has without declaring it: a read of the request's type and
//! id, unless the caller already holds the instance.
//!
//! [`request_attributes`] looks them up before any rule is evaluated, and only those the
//! decision rules reaching the request reference, by the manifest the server keeps on
//! each policy. A rule reaches the request when its target, and the target of every rule
//! it is nested in, holds; a target never reads a request-scope attribute. Nothing is
//! looked up for a request that is not instance-level, so a search never reads
//! `%target`. The lookups run together, those that read another attribute after it, and
//! a lookup asking what another asks runs once. A search asks for at most
//! [`MAX_REQUEST_ATTRIBUTE_RESOURCES`] matches and has [`REQUEST_SEARCH_TIMEOUT`] to
//! answer. An attribute whose lookup fails, matches more or takes longer has no value,
//! and the rules reading it are indeterminate.

use super::{
    PolicyPrincipal, Principal,
    attributes::{AttributeQuery, AttributeValue, PrincipalAttributes, Reads, run_bounded},
    config, config_with,
};
use crate::request_reflection::RequestReflection;
use futures_util::future::join_all;
use haste_fhir_client::FHIRClient;
use haste_fhir_model::r4::{
    conversion::downcast_bool,
    generated::{
        resources::{
            AccessPolicyV3, AccessPolicyV3Attribute, AccessPolicyV3Rule, Resource, ResourceType,
        },
        terminology::{
            AccessPolicyAttributeOperationTypes, Accesspolicyv3attributescope,
            Accesspolicyv3rulekind, IssueType,
        },
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, FPEngine, external_constants};
use haste_reflect::MetaValue;
use haste_x_fhir_query::{ReadTemplate, SearchTemplate};
use std::{collections::HashMap, sync::Arc, time::Duration};

/// Most resources a request-scope search may match. It asks for one more, and one that
/// returns more leaves its attribute without a value.
pub const MAX_REQUEST_ATTRIBUTE_RESOURCES: usize = 100;

/// How long a request-scope search may take before its attribute is left without a
/// value.
pub const REQUEST_SEARCH_TIMEOUT: Duration = Duration::from_millis(10);

/// `%target`, which every policy has without declaring it.
const TARGET: &str = "target";

/// The request-scope attributes looked up for one request that have a value, by policy
/// and attribute id.
#[derive(Clone, Debug, Default)]
pub struct RequestAttributes(PrincipalAttributes);

impl RequestAttributes {
    /// Records `value` as `policy`'s attribute `attribute_id`.
    pub fn insert(&mut self, policy: &AccessPolicyV3, attribute_id: &str, value: AttributeValue) {
        self.0.insert(policy, attribute_id, value);
    }

    /// `policy`'s request-scope attributes that have a value.
    pub(super) fn of(&self, policy: &AccessPolicyV3) -> Option<&HashMap<String, AttributeValue>> {
        self.0.of(policy)
    }
}

/// The request-scope attributes `policy`'s rules reference, by its manifest.
pub(super) fn referenced(policy: &AccessPolicyV3) -> impl Iterator<Item = &str> {
    policy
        .manifest
        .iter()
        .flatten()
        .flat_map(|entry| &entry.attribute)
        .filter(|attribute| attribute.scope == Accesspolicyv3attributescope::request())
        .filter_map(|attribute| attribute.attributeId.value.as_deref())
}

/// Looks up, through `client` as `ctx`, the request-scope attributes the decision rules
/// of `policies` that reach `request` reference, with those they read in turn; see the
/// module documentation. `target` is the instance the request reads, when the caller
/// already holds it: it is then `%target` rather than read again.
///
/// An attribute left without a value is logged and missing from the result.
pub async fn request_attributes<'p, CTX, Client>(
    client: &Client,
    ctx: CTX,
    request: &RequestReflection,
    principal: &Principal,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    target: Option<&Resource>,
) -> RequestAttributes
where
    CTX: Clone,
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    let mut values = RequestAttributes::default();
    let Some(instance) = Instance::of(request) else {
        return values;
    };

    let mut plans = Vec::new();
    for policy in policies {
        let needed = needed(policy, request, principal).await;
        if !needed.is_empty() {
            plans.push((policy, needed));
        }
    }
    if plans.is_empty() {
        return values;
    }

    // Operations read `%principal`'s built-in fields, never its attributes.
    let built_in = PolicyPrincipal::built_in(principal);
    let reads_request = Reads {
        request: true,
        attributes: None,
    };

    // First the attributes that read no other.
    let first_config = config(Some(request), &built_in);
    let mut first = Vec::new();
    for (policy, needed) in &plans {
        for item in needed.iter().filter(|item| item.depends.is_empty()) {
            let pending = match (item.attribute, target) {
                (None, Some(target)) => Pending::Known(Arc::new(vec![target.clone()])),
                (None, None) => Pending::Query(AttributeQuery::Read {
                    resource_type: instance.resource_type,
                    id: instance.id.clone(),
                }),
                (Some(attribute), _) => {
                    Pending::of(AttributeQuery::with(attribute, &first_config, reads_request).await)
                }
            };
            first.push((*policy, item.id, pending));
        }
    }
    look_up(client, &ctx, first, &mut values).await;

    // Then those that read one of them: one hop.
    let mut second = Vec::new();
    for (policy, needed) in &plans {
        let known = values.of(policy).cloned().unwrap_or_default();
        let config = config_with(Some(request), &built_in, Some(&known));
        let reads = Reads {
            request: true,
            attributes: Some(&known),
        };
        for item in needed.iter().filter(|item| !item.depends.is_empty()) {
            let one_hop = item.depends.iter().all(|depended| {
                needed
                    .iter()
                    .any(|other| other.id == *depended && other.depends.is_empty())
            });
            let pending = match item.attribute {
                Some(attribute) if one_hop => {
                    Pending::of(AttributeQuery::with(attribute, &config, reads).await)
                }
                _ => Pending::Failed(invalid(
                    "it reads an attribute that reads another; one hop is the limit",
                )),
            };
            second.push((*policy, item.id, pending));
        }
    }
    look_up(client, &ctx, second, &mut values).await;

    values
}

/// The instance an instance-level request reads or writes.
struct Instance {
    resource_type: ResourceType,
    id: String,
}

impl Instance {
    fn of(request: &RequestReflection) -> Option<Self> {
        let field = |name: &str| {
            request
                .get_field(name)
                .and_then(|value| value.as_any().downcast_ref::<String>())
        };
        if field("level")? != "instance" {
            return None;
        }
        Some(Instance {
            resource_type: ResourceType::try_from(field("resource_type")?.as_str()).ok()?,
            id: field("id")?.clone(),
        })
    }
}

/// A request-scope attribute one policy needs looked up.
struct Needed<'p> {
    id: &'p str,
    /// Its declaration; `None` is the implicit `%target`.
    attribute: Option<&'p AccessPolicyV3Attribute>,
    /// The request-scope attributes its operation reads.
    depends: Vec<&'p str>,
}

/// What `policy` needs looked up for `request`: the request-scope attributes its
/// decision rules reaching the request reference, and those these read.
async fn needed<'p>(
    policy: &'p AccessPolicyV3,
    request: &RequestReflection,
    principal: &Principal,
) -> Vec<Needed<'p>> {
    let by_rule: HashMap<&str, Vec<&str>> = policy
        .manifest
        .iter()
        .flatten()
        .filter_map(|entry| {
            let ids: Vec<&str> = entry
                .attribute
                .iter()
                .filter(|attribute| attribute.scope == Accesspolicyv3attributescope::request())
                .filter_map(|attribute| attribute.attributeId.value.as_deref())
                .collect();
            let rule = entry.rule.value.as_deref()?;
            (!ids.is_empty()).then_some((rule, ids))
        })
        .collect();
    if by_rule.is_empty() {
        return Vec::new();
    }

    let principal = PolicyPrincipal::of(principal, policy);
    let config = config(Some(request), &principal);
    let mut ids: Vec<&'p str> = Vec::new();
    for rule in reaching(policy, &config).await {
        for id in by_rule.get(rule.as_str()).into_iter().flatten() {
            if let Some(id) = request_attribute(policy, id)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }

    let mut needed: Vec<Needed<'p>> = Vec::new();
    let mut next = 0;
    while next < ids.len() {
        let id = ids[next];
        next += 1;
        let attribute = declared(policy, id);
        // Parameters that do not parse read nothing here; the lookup fails with the reason.
        let depends = attribute
            .and_then(|attribute| depends_on(policy, attribute))
            .unwrap_or_default();
        for depended in &depends {
            if !ids.contains(depended) {
                ids.push(depended);
            }
        }
        needed.push(Needed {
            id,
            attribute,
            depends,
        });
    }
    needed
}

/// The paths, as the manifest writes them (`rule[0].rule[1]`), of `policy`'s decision
/// rules whose target, and the target of every rule they are nested in, holds.
async fn reaching(policy: &AccessPolicyV3, config: &Arc<Config<'_>>) -> Vec<String> {
    let engine = FPEngine::new();
    let mut reached = Vec::new();
    let mut pending: Vec<(&[AccessPolicyV3Rule], String)> = vec![(
        policy.rule.as_deref().unwrap_or_default(),
        "rule".to_string(),
    )];
    while let Some((rules, prefix)) = pending.pop() {
        for (index, rule) in rules.iter().enumerate() {
            if rule.kind == Accesspolicyv3rulekind::constraint() {
                continue;
            }
            let target = rule
                .target
                .as_ref()
                .and_then(|target| target.expression.value.as_deref());
            if let Some(target) = target
                && !holds(&engine, config, target).await
            {
                continue;
            }
            let path = format!("{prefix}[{index}]");
            if let Some(nested) = rule.rule.as_deref() {
                pending.push((nested, format!("{path}.rule")));
            }
            reached.push(path);
        }
    }
    reached
}

/// Whether `expression` is true. One that fails is not: its rule is then indeterminate
/// whatever an attribute holds.
async fn holds(engine: &FPEngine, config: &Arc<Config<'_>>, expression: &str) -> bool {
    let Ok(result) = engine
        .evaluate_with_config(expression, vec![], config.clone())
        .await
    else {
        return false;
    };
    matches!(result.values(), [value] if downcast_bool(*value).unwrap_or(false))
}

/// The attribute `policy` declares as `id`.
fn declared<'p>(policy: &'p AccessPolicyV3, id: &str) -> Option<&'p AccessPolicyV3Attribute> {
    policy
        .attribute
        .iter()
        .flatten()
        .find(|attribute| attribute.attributeId.value.as_deref() == Some(id))
}

/// The request-scope attribute `name` stands for in `policy`: a declared one, or the
/// implicit `%target`.
fn request_attribute<'p>(policy: &'p AccessPolicyV3, name: &str) -> Option<&'p str> {
    match declared(policy, name) {
        Some(attribute) if attribute.scope == Accesspolicyv3attributescope::request() => {
            attribute.attributeId.value.as_deref()
        }
        Some(_) => None,
        None => (name == TARGET).then_some(TARGET),
    }
}

/// The request-scope attributes `attribute`'s operation reads; `None` when its
/// parameters do not parse.
fn depends_on<'p>(
    policy: &'p AccessPolicyV3,
    attribute: &AccessPolicyV3Attribute,
) -> Option<Vec<&'p str>> {
    let operation = attribute.operation.as_ref()?;
    let parameters = operation
        .parameters
        .as_ref()
        .and_then(|parameters| parameters.value.as_deref())
        .unwrap_or_default();
    let expressions: Vec<String> = if operation.type_ == AccessPolicyAttributeOperationTypes::read()
    {
        ReadTemplate::parse(parameters)
            .ok()?
            .expressions()
            .map(str::to_string)
            .collect()
    } else {
        SearchTemplate::parse(parameters)
            .ok()?
            .expressions()
            .map(str::to_string)
            .collect()
    };

    let mut depends = Vec::new();
    for expression in &expressions {
        for constant in external_constants(expression).ok()? {
            if let Some(id) = request_attribute(policy, &constant.name)
                && !depends.contains(&id)
            {
                depends.push(id);
            }
        }
    }
    Some(depends)
}

/// One attribute's value, or how it is to be had.
enum Pending {
    /// Known without a lookup: the instance the caller holds, or an empty list when an
    /// expression of the operation yields nothing.
    Known(AttributeValue),
    Query(AttributeQuery),
    Failed(OperationOutcomeError),
}

impl Pending {
    fn of(query: Result<Option<AttributeQuery>, OperationOutcomeError>) -> Self {
        match query {
            Ok(Some(query)) => Pending::Query(query),
            Ok(None) => Pending::Known(Arc::default()),
            Err(error) => Pending::Failed(error),
        }
    }
}

/// Settles `pending` into `values`, the lookups running together and each distinct
/// query once.
async fn look_up<'p, CTX, Client>(
    client: &Client,
    ctx: &CTX,
    pending: Vec<(&'p AccessPolicyV3, &'p str, Pending)>,
    values: &mut RequestAttributes,
) where
    CTX: Clone,
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    let mut queries: Vec<AttributeQuery> = Vec::new();
    let mut waiting = Vec::new();
    for (policy, id, pending) in pending {
        match pending {
            Pending::Known(value) => values.insert(policy, id, value),
            Pending::Failed(error) => no_value(policy, id, &error),
            Pending::Query(query) => {
                let asked = queries.iter().position(|known| *known == query);
                let index = if let Some(index) = asked {
                    index
                } else {
                    queries.push(query);
                    queries.len() - 1
                };
                waiting.push((policy, id, index));
            }
        }
    }
    if queries.is_empty() {
        return;
    }

    let results = join_all(queries.iter().map(|query| run(client, ctx.clone(), query))).await;
    for (policy, id, index) in waiting {
        match &results[index] {
            Ok(value) => values.insert(policy, id, value.clone()),
            Err(error) => no_value(policy, id, error),
        }
    }
}

/// Looks `query` up, a search bounded to [`MAX_REQUEST_ATTRIBUTE_RESOURCES`] matches and
/// [`REQUEST_SEARCH_TIMEOUT`].
async fn run<CTX, Client>(
    client: &Client,
    ctx: CTX,
    query: &AttributeQuery,
) -> Result<AttributeValue, OperationOutcomeError>
where
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    let lookup = run_bounded(client, ctx, query, MAX_REQUEST_ATTRIBUTE_RESOURCES);
    let resources = if matches!(query, AttributeQuery::Read { .. }) {
        lookup.await?
    } else {
        tokio::time::timeout(REQUEST_SEARCH_TIMEOUT, lookup)
            .await
            .map_err(|_| {
                OperationOutcomeError::error(
                    IssueType::timeout(),
                    format!(
                        "A request-scope attribute's search took longer than {} ms.",
                        REQUEST_SEARCH_TIMEOUT.as_millis()
                    ),
                )
            })??
    };
    Ok(Arc::new(resources))
}

fn no_value(policy: &AccessPolicyV3, attribute: &str, error: &OperationOutcomeError) {
    tracing::warn!(
        policy = policy.id.as_deref().unwrap_or_default(),
        attribute,
        %error,
        "AccessPolicyV3 request-scope attribute has no value"
    );
}

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}
