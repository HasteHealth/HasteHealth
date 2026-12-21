//! Attributes: what a policy looks up for its rules to read.
//!
//! An attribute is a read or a search written as x-fhir-query, whose `{{ FHIRPath }}`
//! expressions stand for the values it is made with. Its scope says what those
//! expressions read and how long the result holds:
//!
//! - `principal`, about the caller. The expressions read `%principal`'s built-in fields
//!   (`{{%principal.user}}`, `{{%principal.practitioner}}`). The result is looked up once
//!   per principal and kept ([`principal_attributes`]), and rules read it as
//!   `%principal.<attributeId>` or `%<attributeId>`.
//! - `request`, about the instance a request reaches. The expressions read `%request`
//!   as well, and one hop of other request-scope attributes. The result is looked up
//!   for that request alone ([`request_attributes()`](super::request_attributes())), and
//!   rules read it as `%<attributeId>`.
//!
//! Both read FHIR environment variables such as `%loinc`, and both take the same steps,
//! which this module holds. An operation is parsed ([`Operation::parse`]) and its
//! expressions evaluated into what to look up ([`AttributeQuery`]). The lookups of a
//! batch run together, each distinct one once ([`settle`]), as the system in the
//! request's tenant and project and within the scope's [`Limits`]
//! ([`run_attribute_query`]). The values go to evaluation in [`AttributeValues`] and
//! nowhere else.
//!
//! Only the attributes a policy's rules reference are looked up, by the manifest the
//! server keeps on the policy. An attribute left without a value, because its lookup
//! failed or went over a limit, makes the rules that read it indeterminate: read as an
//! empty list, it could leave a deny rule unmatched.
//!
//! A constraint's search, x-fhir-query as well, reads the policy's principal-scope
//! attributes ([`substitute_search`]).

use super::{PRINCIPAL_FIELDS, PolicyPrincipal, Principal, config};
use futures_util::future::join_all;
use haste_fhir_client::{
    FHIRClient,
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_model::{
    Bundle, BundleEntry,
    shared::generated::resources::{AccessPolicyV3, AccessPolicyV3Attribute},
    terminology::{
        AccessPolicyAttributeOperationTypes, Accesspolicyv3attributescope, BoundCode,
        SearchEntryMode,
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, ExternalConstant, external_constants, fhir_environment_variable};
use haste_x_fhir_query::{ReadTemplate, SearchTemplate};
use std::{collections::HashMap, fmt, future::Future, sync::Arc, time::Duration};

/// An attribute's value: the resources its lookup returned.
pub type AttributeValue = Arc<Vec<Resource>>;

/// One policy's attributes that have a value, by attribute id.
pub(super) type PolicyValues = HashMap<String, AttributeValue>;

/// Attributes that have a value, by policy and attribute id: two policies may declare
/// attributes of the same id. A caller's principal-scope attributes are one of these
/// ([`Principal::attributes`]), the request-scope attributes of a request another
/// ([`Environment::request_attributes`](super::Environment::request_attributes)).
#[derive(Clone, Debug, Default)]
pub struct AttributeValues(HashMap<String, PolicyValues>);

impl AttributeValues {
    /// Records `value` as `policy`'s attribute `attribute_id`.
    pub fn insert(&mut self, policy: &AccessPolicyV3, attribute_id: &str, value: AttributeValue) {
        self.0
            .entry(policy_key(policy).to_string())
            .or_default()
            .insert(attribute_id.to_string(), value);
    }

    /// How many resources `policy`'s attribute `attribute_id` holds, when it has a
    /// value.
    #[must_use]
    pub fn count(&self, policy: &AccessPolicyV3, attribute_id: &str) -> Option<usize> {
        self.of(policy)?.get(attribute_id).map(|value| value.len())
    }

    /// `policy`'s attributes that have a value.
    pub(super) fn of(&self, policy: &AccessPolicyV3) -> Option<&PolicyValues> {
        self.0.get(policy_key(policy))
    }
}

/// Policies are told apart by id; one evaluated without an id is "".
fn policy_key(policy: &AccessPolicyV3) -> &str {
    policy.id.as_deref().unwrap_or_default()
}

fn attribute_id(attribute: &AccessPolicyV3Attribute) -> &str {
    attribute.attributeId.value.as_deref().unwrap_or_default()
}

fn is_principal_scope(attribute: &AccessPolicyV3Attribute) -> bool {
    attribute.scope == Accesspolicyv3attributescope::principal()
}

/// The ids of every principal-scope attribute `policy` declares.
pub(super) fn declared_principal_attributes(policy: &AccessPolicyV3) -> impl Iterator<Item = &str> {
    policy
        .attribute
        .iter()
        .flatten()
        .filter(|attribute| is_principal_scope(attribute))
        .filter_map(|attribute| attribute.attributeId.value.as_deref())
}

/// The ids of the `scope` attributes `policy`'s rules reference, by the manifest the
/// server keeps on it: the ones worth looking up. An id comes once for each rule that
/// references it.
pub(super) fn referenced(
    policy: &AccessPolicyV3,
    scope: BoundCode<Accesspolicyv3attributescope>,
) -> impl Iterator<Item = &str> {
    policy
        .manifest
        .iter()
        .flatten()
        .flat_map(|entry| &entry.attribute)
        .filter(move |attribute| attribute.scope == scope)
        .filter_map(|attribute| attribute.attributeId.value.as_deref())
}

/// The principal-scope attributes `policy` declares that its rules reference.
fn referenced_principal_attributes(
    policy: &AccessPolicyV3,
) -> impl Iterator<Item = &AccessPolicyV3Attribute> {
    policy.attribute.iter().flatten().filter(move |attribute| {
        is_principal_scope(attribute)
            && referenced(policy, Accesspolicyv3attributescope::principal())
                .any(|id| id == attribute_id(attribute))
    })
}

/// The principal-scope attributes the rules of `policies` reference, for `principal`,
/// in a project of `release`.
///
/// Each attribute's operation is evaluated with the principal's built-in fields into
/// what to look up, and `lookup` answers it: with [`run_attribute_query`] under
/// [`Limits::PRINCIPAL`], or from what the caller keeps of an earlier answer. The
/// lookups run together, each distinct one once. An attribute whose lookup fails is
/// logged and left without a value.
pub async fn principal_attributes<'p, Lookup, Answer>(
    release: FHIRRelease,
    principal: &Principal,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    lookup: Lookup,
) -> AttributeValues
where
    Lookup: Fn(AttributeQuery) -> Answer,
    Answer: Future<Output = Result<AttributeValue, OperationOutcomeError>>,
{
    let mut values = AttributeValues::default();
    let attributes: Vec<_> = policies
        .into_iter()
        .flat_map(|policy| {
            referenced_principal_attributes(policy).map(move |attribute| (policy, attribute))
        })
        .collect();
    // Most policies reference none: nothing is evaluated for them.
    if attributes.is_empty() {
        return values;
    }

    // An attribute's own operation reads `%principal`'s built-in fields, never its
    // attributes.
    let built_in = PolicyPrincipal::built_in(principal);
    let config = config(None, &built_in);
    let queries = join_all(
        attributes
            .iter()
            .map(|(_, attribute)| query_of(release, attribute, &config, Reads::BuiltIn)),
    )
    .await;
    let pending = attributes
        .iter()
        .zip(queries)
        .map(|((policy, attribute), query)| (*policy, attribute_id(attribute), query.into()));

    settle(&mut values, pending, lookup).await;
    values
}

/// What `attribute`'s operation asks; see [`Operation::parse`] and [`Operation::query`].
async fn query_of(
    release: FHIRRelease,
    attribute: &AccessPolicyV3Attribute,
    config: &Arc<Config<'_>>,
    allowed: Reads<'_>,
) -> Result<Option<AttributeQuery>, String> {
    Operation::parse(release, attribute)?
        .query(config, allowed)
        .await
}

/// How an attribute comes by its value.
#[derive(Clone, Debug)]
pub(super) enum Pending {
    /// Without a lookup: the caller holds it, or an expression of its operation yields
    /// nothing and it is an empty list.
    Known(AttributeValue),
    /// By looking this up.
    Query(AttributeQuery),
    /// Not at all, and why.
    Failed(String),
}

impl From<Result<Option<AttributeQuery>, String>> for Pending {
    fn from(query: Result<Option<AttributeQuery>, String>) -> Self {
        match query {
            Ok(Some(query)) => Pending::Query(query),
            Ok(None) => Pending::Known(Arc::default()),
            Err(message) => Pending::Failed(message),
        }
    }
}

/// Gives the attributes in `pending` their values in `values`. Each distinct query is
/// answered once by `lookup`, however many attributes and policies ask it, and the
/// lookups run together. An attribute that fails, or whose lookup does, is logged and
/// left without a value.
pub(super) async fn settle<'p, Lookup, Answer>(
    values: &mut AttributeValues,
    pending: impl IntoIterator<Item = (&'p AccessPolicyV3, &'p str, Pending)>,
    lookup: Lookup,
) where
    Lookup: Fn(AttributeQuery) -> Answer,
    Answer: Future<Output = Result<AttributeValue, OperationOutcomeError>>,
{
    let mut queries: Vec<AttributeQuery> = Vec::new();
    // (policy, attribute id, the index of its query in `queries`)
    let mut waiting = Vec::new();
    for (policy, id, pending) in pending {
        match pending {
            Pending::Known(value) => values.insert(policy, id, value),
            Pending::Failed(message) => no_value(policy, id, &message),
            Pending::Query(query) => {
                let asked = queries.iter().position(|asked| *asked == query);
                let index = asked.unwrap_or_else(|| {
                    queries.push(query);
                    queries.len() - 1
                });
                waiting.push((policy, id, index));
            }
        }
    }

    let answers = join_all(queries.into_iter().map(lookup)).await;
    for (policy, id, index) in waiting {
        match &answers[index] {
            Ok(value) => values.insert(policy, id, value.clone()),
            Err(error) => no_value(policy, id, error),
        }
    }
}

fn no_value(policy: &AccessPolicyV3, attribute: &str, error: &dyn fmt::Display) {
    tracing::warn!(
        policy = policy_key(policy),
        attribute,
        %error,
        "AccessPolicyV3 attribute has no value"
    );
}

/// What an attribute's operation asks, its expressions evaluated. The answer depends on
/// nothing else, so the attributes, principals and policies that ask the same share
/// one lookup, and a principal-scope answer can be kept under it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AttributeQuery {
    Read {
        resource_type: AnyResourceType,
        id: String,
    },
    /// `parameters` as `name=value` pairs, values escaped.
    SearchType {
        resource_type: AnyResourceType,
        parameters: Vec<(String, String)>,
    },
    /// `parameters` as `name=value` pairs, values escaped.
    SearchSystem { parameters: Vec<(String, String)> },
}

/// An attribute's operation, its x-fhir-query parsed: what it will ask once its
/// expressions are evaluated ([`Operation::query`]).
#[derive(Debug)]
pub(super) struct Operation<'p> {
    /// The attribute's id, which names it in a failure.
    id: &'p str,
    template: Template,
    /// What its expressions read.
    reads: Vec<ExternalConstant>,
}

#[derive(Debug)]
enum Template {
    /// One resource: `Type/id`, or an id of `resource_type`.
    Read {
        resource_type: Option<AnyResourceType>,
        target: ReadTemplate,
    },
    /// A search of `resource_type`, or of every type when there is none.
    Search {
        resource_type: Option<AnyResourceType>,
        parameters: SearchTemplate,
    },
}

impl<'p> Operation<'p> {
    /// `attribute`'s operation, its resource types read as types of `release`. A read's
    /// parameters name one resource, `Type/id` or an id of the operation's
    /// `resourceType`; a search's are `name=value` pairs.
    ///
    /// # Errors
    ///
    /// Says why the attribute has no operation to ask: it declares none, or one of an
    /// unsupported type; its `resourceType` is unknown, or missing from a search-type;
    /// its parameters do not parse as x-fhir-query, or hold invalid `FHIRPath`.
    pub(super) fn parse(
        release: FHIRRelease,
        attribute: &'p AccessPolicyV3Attribute,
    ) -> Result<Self, String> {
        let id = attribute_id(attribute);
        Template::parse(release, attribute)
            .and_then(|template| {
                let reads = template.reads()?;
                Ok(Operation {
                    id,
                    template,
                    reads,
                })
            })
            .map_err(|message| failure(id, &message))
    }

    /// The external constants its expressions read.
    pub(super) fn reads(&self) -> &[ExternalConstant] {
        &self.reads
    }

    /// What the operation asks: its expressions evaluated with `config`'s variables,
    /// reading nothing but what `allowed` holds. `None` when an expression yields
    /// nothing, `{{%principal.practitioner}}` for a caller without a practitioner say:
    /// the attribute is then an empty list and there is nothing to look up.
    ///
    /// # Errors
    ///
    /// Says why there is nothing to ask: an expression reads what `allowed` does not
    /// hold, or fails; a read names more than one resource, another type than its
    /// `resourceType`, or a bare id without one.
    pub(super) async fn query(
        &self,
        config: &Arc<Config<'_>>,
        allowed: Reads<'_>,
    ) -> Result<Option<AttributeQuery>, String> {
        let asked = async {
            check_reads(&self.reads, allowed)?;
            match &self.template {
                Template::Read {
                    resource_type,
                    target,
                } => target
                    .evaluate(vec![], config.clone())
                    .await
                    .map_err(|error| diagnostics(&error))?
                    .map(|named| {
                        Ok(AttributeQuery::Read {
                            resource_type: read_type(*resource_type, named.resource_type)?,
                            id: named.id,
                        })
                    })
                    .transpose(),
                Template::Search {
                    resource_type,
                    parameters,
                } => Ok(parameters
                    .evaluate(vec![], config.clone())
                    .await
                    .map_err(|error| diagnostics(&error))?
                    .map(|parameters| {
                        let parameters = pairs(&parameters);
                        match *resource_type {
                            Some(resource_type) => AttributeQuery::SearchType {
                                resource_type,
                                parameters,
                            },
                            None => AttributeQuery::SearchSystem { parameters },
                        }
                    })),
            }
        };
        asked
            .await
            .map_err(|message: String| failure(self.id, &message))
    }
}

impl Template {
    fn parse(release: FHIRRelease, attribute: &AccessPolicyV3Attribute) -> Result<Self, String> {
        let operation = attribute.operation.as_ref().ok_or("it has no operation")?;
        let resource_type = operation
            .resourceType
            .as_ref()
            .and_then(|code| code.value.as_deref())
            .map(|name| {
                AnyResourceType::parse(release, name)
                    .map_err(|_| format!("unknown resource type '{name}'"))
            })
            .transpose()?;
        let parameters = operation
            .parameters
            .as_ref()
            .and_then(|parameters| parameters.value.as_deref())
            .unwrap_or_default();
        let search = || SearchTemplate::parse(parameters).map_err(|error| error.to_string());

        let operation_type = &operation.type_;
        if *operation_type == AccessPolicyAttributeOperationTypes::read() {
            Ok(Template::Read {
                resource_type,
                target: ReadTemplate::parse(release, parameters)
                    .map_err(|error| error.to_string())?,
            })
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_type() {
            Ok(Template::Search {
                resource_type: Some(resource_type.ok_or("a search-type needs a resourceType")?),
                parameters: search()?,
            })
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_system() {
            Ok(Template::Search {
                resource_type: None,
                parameters: search()?,
            })
        } else {
            Err("its operation type is not read, search-type or search-system".to_string())
        }
    }

    fn reads(&self) -> Result<Vec<ExternalConstant>, String> {
        match self {
            Template::Read { target, .. } => constants(target.expressions()),
            Template::Search { parameters, .. } => constants(parameters.expressions()),
        }
    }
}

/// The type a read is of: its operation's `resourceType`, or the one its target names.
/// When there are both they agree.
fn read_type(
    declared: Option<AnyResourceType>,
    named: Option<AnyResourceType>,
) -> Result<AnyResourceType, String> {
    match (declared, named) {
        (Some(declared), Some(named)) if declared != named => Err(format!(
            "the read names a {}, not a {}",
            named.as_ref(),
            declared.as_ref()
        )),
        (Some(resource_type), _) | (None, Some(resource_type)) => Ok(resource_type),
        (None, None) => Err("a read of a bare id needs a resourceType".to_string()),
    }
}

fn failure(attribute_id: &str, message: &str) -> String {
    format!("Attribute '{attribute_id}': {message}.")
}

/// What a lookup may cost. One that costs more leaves its attribute without a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most resources a search may match. Part of a list could leave a deny rule
    /// unmatched, so a search that matches more is refused, not cut short.
    pub resources: usize,
    /// How long a search may take, when it is timed. A read is one resource by its id
    /// and is not.
    pub search_timeout: Option<Duration>,
}

impl Limits {
    /// Principal scope: looked up once per principal and kept.
    pub const PRINCIPAL: Self = Self {
        resources: 1_000,
        search_timeout: None,
    };

    /// Request scope: looked up while the request waits.
    pub const REQUEST: Self = Self {
        resources: 100,
        search_timeout: Some(Duration::from_millis(10)),
    };
}

/// Looks `query` up through `client` as `ctx`, within `limits`: the attribute's value.
/// A search's value is every resource of its result, matches and includes alike.
///
/// # Errors
///
/// The lookup fails, a search's parameters do not parse, or a search goes over
/// `limits`: it matches more resources or takes longer.
pub async fn run_attribute_query<CTX, Client>(
    client: &Client,
    ctx: CTX,
    query: &AttributeQuery,
    limits: Limits,
) -> Result<Vec<Resource>, OperationOutcomeError>
where
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    let bundle = match query {
        AttributeQuery::Read { resource_type, id } => {
            return Ok(client
                .read(ctx, *resource_type, id.clone())
                .await?
                .into_iter()
                .collect());
        }
        AttributeQuery::SearchType {
            resource_type,
            parameters,
        } => {
            let parameters = bounded(parameters, limits)?;
            timed(limits, client.search_type(ctx, *resource_type, parameters)).await?
        }
        AttributeQuery::SearchSystem { parameters } => {
            let parameters = bounded(parameters, limits)?;
            timed(limits, client.search_system(ctx, parameters)).await?
        }
    };
    resources(bundle, limits)
}

/// `parameters` asking for one match more than `limits` lets an attribute hold, so a
/// result that holds that many is known to be cut short. Any `_count` of the policy's is
/// replaced.
fn bounded(
    parameters: &[(String, String)],
    limits: Limits,
) -> Result<ParsedParameters, OperationOutcomeError> {
    let pairs: Vec<(&str, String)> = parameters
        .iter()
        .filter(|(name, _)| name != "_count")
        .map(|(name, value)| (name.as_str(), value.clone()))
        .chain([("_count", (limits.resources + 1).to_string())])
        .collect();
    Ok(ParsedParameters::try_from(pairs.as_slice())?)
}

/// `search`, given up once it has taken longer than `limits` lets it.
async fn timed<T>(
    limits: Limits,
    search: impl Future<Output = Result<T, OperationOutcomeError>>,
) -> Result<T, OperationOutcomeError> {
    let Some(timeout) = limits.search_timeout else {
        return search.await;
    };
    tokio::time::timeout(timeout, search)
        .await
        .unwrap_or_else(|_| {
            Err(OperationOutcomeError::error(
                IssueType::timeout(),
                format!(
                    "An attribute's search took longer than {} ms.",
                    timeout.as_millis()
                ),
            ))
        })
}

/// The resources of a search's result, unless it matches more than `limits` lets an
/// attribute hold.
fn resources(bundle: Bundle, limits: Limits) -> Result<Vec<Resource>, OperationOutcomeError> {
    let entries = bundle.entry.unwrap_or_default();
    if entries.iter().filter(|entry| is_match(entry)).count() > limits.resources {
        return Err(invalid(format!(
            "An attribute's search matches more than {} resources.",
            limits.resources
        )));
    }
    Ok(entries
        .into_iter()
        .filter_map(|entry| entry.resource.map(|resource| *resource))
        .collect())
}

fn is_match(entry: &BundleEntry) -> bool {
    entry
        .search
        .as_ref()
        .and_then(|search| search.mode.as_ref())
        .is_none_or(|mode| mode == &SearchEntryMode::match_())
}

/// `search`, a constraint's search as x-fhir-query, evaluated with `policy`'s
/// principal-scope attributes, the principal's built-in fields and FHIR environment
/// variables, as the parameters to search with.
///
/// Each value an expression yields is one value of its parameter, escaped; navigate to
/// what the parameter takes, as in `care-team=CareTeam/{{%principal.careTeams.id}}` or
/// `patient={{%careTeams.subject.reference}}`. `None` when a parameter is left without
/// a value, as a principal with no care teams leaves that `care-team`: the search
/// reaches nothing.
///
/// # Errors
///
/// The search does not parse as x-fhir-query, an expression reads `%request` or an
/// attribute without a value, or an expression fails.
pub async fn substitute_search(
    search: &str,
    policy: &AccessPolicyV3,
    principal: &Principal,
) -> Result<Option<ParsedParameters>, OperationOutcomeError> {
    let principal = PolicyPrincipal::of(principal, policy);
    substitute(search, &principal, &config(None, &principal))
        .await
        .map_err(|message| invalid(format!("'{search}': {message}.")))
}

/// [`substitute_search`] for `principal`, already one policy's `%principal`, with
/// `config`, its configuration without `%request`. Says why when it fails.
pub(super) async fn substitute(
    search: &str,
    principal: &PolicyPrincipal,
    config: &Arc<Config<'_>>,
) -> Result<Option<ParsedParameters>, String> {
    let template = SearchTemplate::parse(search).map_err(|error| error.to_string())?;
    let reads = constants(template.expressions())?;
    check_reads(&reads, Reads::Principal(&principal.attributes))?;
    template
        .evaluate(vec![], config.clone())
        .await
        .map_err(|error| diagnostics(&error))
}

/// What an external constant in a policy's expression stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reference<'c> {
    /// `%request`, or a field of it.
    Request,
    /// `%principal`, or one of its built-in fields.
    Principal,
    /// `%principal.<attributeId>`: a principal-scope attribute.
    PrincipalAttribute(&'c str),
    /// `%<name>`: an attribute by its id, or a FHIR environment variable.
    Variable(&'c str),
}

impl<'c> Reference<'c> {
    pub(super) fn of(constant: &'c ExternalConstant) -> Self {
        match (constant.name.as_str(), constant.member.as_deref()) {
            ("request", _) => Reference::Request,
            ("principal", Some(member)) if !PRINCIPAL_FIELDS.contains(&member) => {
                Reference::PrincipalAttribute(member)
            }
            ("principal", _) => Reference::Principal,
            (name, _) => Reference::Variable(name),
        }
    }

    /// The id of the attribute it reads, when it reads one. A FHIR environment
    /// variable's name comes back as well: it is one no attribute has.
    pub(super) fn attribute(self) -> Option<&'c str> {
        match self {
            Reference::PrincipalAttribute(id) | Reference::Variable(id) => Some(id),
            Reference::Request | Reference::Principal => None,
        }
    }
}

/// What an x-fhir-query's expressions may read besides `%principal`'s built-in fields
/// and FHIR environment variables, which every one may.
#[derive(Clone, Copy, Debug)]
pub(super) enum Reads<'a> {
    /// Nothing more: a principal-scope attribute's operation.
    BuiltIn,
    /// The principal-scope attributes that have a value, as `%principal.<attributeId>`
    /// or `%<attributeId>`: a constraint's search.
    Principal(&'a PolicyValues),
    /// `%request` and the request-scope attributes that have a value, as
    /// `%<attributeId>`: a request-scope attribute's operation.
    Request(Option<&'a PolicyValues>),
}

/// Refuses a read that `allowed` does not hold. An attribute without a value is refused
/// rather than read as the empty list `%principal.<attributeId>` would then be.
fn check_reads(reads: &[ExternalConstant], allowed: Reads<'_>) -> Result<(), String> {
    reads.iter().try_for_each(|constant| {
        let readable = match (Reference::of(constant), allowed) {
            (Reference::Principal, _) | (Reference::Request, Reads::Request(_)) => true,
            (
                Reference::PrincipalAttribute(id) | Reference::Variable(id),
                Reads::Principal(values),
            )
            | (Reference::Variable(id), Reads::Request(Some(values)))
                if values.contains_key(id) =>
            {
                true
            }
            (Reference::Variable(name), _) => fhir_environment_variable(name).is_some(),
            (Reference::Request | Reference::PrincipalAttribute(_), _) => false,
        };
        if readable {
            return Ok(());
        }
        let name = &constant.name;
        Err(match &constant.member {
            Some(member) => format!("it cannot read %{name}.{member}, or that has no value"),
            None => format!("it cannot read %{name}, or that has no value"),
        })
    })
}

/// The external constants `expressions` read.
fn constants<'e>(
    mut expressions: impl Iterator<Item = &'e str>,
) -> Result<Vec<ExternalConstant>, String> {
    expressions.try_fold(Vec::new(), |mut found, expression| {
        let constants = external_constants(expression)
            .map_err(|error| format!("invalid FHIRPath in '{expression}': {error}"))?;
        found.extend(constants);
        Ok(found)
    })
}

/// `parameters` as `name=value` pairs, escapes intact: what a query asks, to compare and
/// to keep.
fn pairs(parameters: &ParsedParameters) -> Vec<(String, String)> {
    parameters
        .parameters()
        .iter()
        .map(|parameter| match parameter {
            ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter) => {
                (parameter.key(), parameter.value_string())
            }
        })
        .collect()
}

/// What `error`'s issues say.
pub(super) fn diagnostics(error: &OperationOutcomeError) -> String {
    error
        .outcome()
        .issue
        .iter()
        .filter_map(|issue| issue.diagnostics.as_ref()?.value.as_deref())
        .map(|diagnostics| diagnostics.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join("; ")
}

fn invalid(message: String) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::{
        r4::generated::resources::{CareTeam, List},
        shared::generated::resources::{
            AccessPolicyV3AttributeOperation, AccessPolicyV3Manifest,
            AccessPolicyV3ManifestAttribute,
        },
        types::{FHIRCode, FHIRId, FHIRString, Reference},
    };

    fn attribute(
        id: &str,
        type_: &str,
        resource_type: Option<&str>,
        parameters: &str,
    ) -> AccessPolicyV3Attribute {
        AccessPolicyV3Attribute {
            attributeId: Box::new(FHIRId::from(id.to_string())),
            scope: Accesspolicyv3attributescope::principal(),
            operation: Some(AccessPolicyV3AttributeOperation {
                type_: match type_ {
                    "read" => AccessPolicyAttributeOperationTypes::read(),
                    "search-type" => AccessPolicyAttributeOperationTypes::search_type(),
                    _ => AccessPolicyAttributeOperationTypes::search_system(),
                },
                resourceType: resource_type.map(|name| Box::new(FHIRCode::from(name.to_string()))),
                parameters: Some(Box::new(FHIRString::from(parameters.to_string()))),
            }),
        }
    }

    fn principal(practitioner: Option<&str>) -> Principal {
        Principal {
            user: "user-1".to_string(),
            practitioner: practitioner.map(ToString::to_string),
            ..Default::default()
        }
    }

    /// What `attribute`'s operation asks for `principal`, as a principal-scope
    /// attribute's does.
    async fn asked(
        attribute: &AccessPolicyV3Attribute,
        principal: &Principal,
    ) -> Result<Option<AttributeQuery>, String> {
        let built_in = PolicyPrincipal::built_in(principal);
        query_of(
            FHIRRelease::R4,
            attribute,
            &config(None, &built_in),
            Reads::BuiltIn,
        )
        .await
    }

    fn care_team(id: &str, subject: &str) -> Resource {
        Resource::R4(r4::Resource::CareTeam(CareTeam {
            id: Some(id.to_string()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(subject.to_string()))),
                ..Default::default()
            })),
            ..Default::default()
        }))
    }

    fn pairs(parameters: &[(&str, &str)]) -> Vec<(String, String)> {
        parameters
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect()
    }

    /// The values of `name`, escapes resolved.
    fn values(parameters: &ParsedParameters, name: &str) -> Vec<String> {
        match parameters.get(name) {
            Some(ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter)) => {
                parameter.values().into_owned()
            }
            None => vec![],
        }
    }

    const CARE_TEAMS: &str =
        "participant={{%principal.practitioner}}&status=active&_elements=subject";

    #[tokio::test]
    async fn a_search_substitutes_the_principal_practitioner() {
        let query = asked(
            &attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        )
        .await
        .unwrap();

        assert_eq!(
            query,
            Some(AttributeQuery::SearchType {
                resource_type: AnyResourceType::CareTeam,
                parameters: pairs(&[
                    ("participant", "Practitioner/p-1"),
                    ("status", "active"),
                    ("_elements", "subject"),
                ]),
            })
        );
    }

    #[tokio::test]
    async fn a_principal_without_a_practitioner_has_nothing_to_look_up() {
        let query = asked(
            &attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
            &principal(None),
        )
        .await
        .unwrap();

        assert_eq!(query, None);
    }

    #[tokio::test]
    async fn a_read_names_one_resource() {
        let practitioner = principal(Some("Practitioner/p-1"));
        let read = async |resource_type: Option<&str>, parameters: &str| {
            asked(
                &attribute("self", "read", resource_type, parameters),
                &practitioner,
            )
            .await
        };

        let expected = Some(AttributeQuery::Read {
            resource_type: AnyResourceType::Practitioner,
            id: "p-1".to_string(),
        });
        assert_eq!(
            read(None, "{{%principal.practitioner}}").await.unwrap(),
            expected
        );
        assert_eq!(
            read(Some("Practitioner"), "{{%principal.practitioner}}")
                .await
                .unwrap(),
            expected
        );
        assert_eq!(
            read(
                None,
                "Practitioner/{{%principal.practitioner.substring(13)}}"
            )
            .await
            .unwrap(),
            expected
        );
        assert_eq!(
            read(Some("User"), "{{%principal.user}}").await.unwrap(),
            Some(AttributeQuery::Read {
                resource_type: AnyResourceType::User,
                id: "user-1".to_string(),
            })
        );
        // The read names another type than its resourceType.
        assert!(
            read(Some("Patient"), "{{%principal.practitioner}}")
                .await
                .is_err()
        );
        // A bare id with no resourceType.
        assert!(read(None, "{{%principal.user}}").await.is_err());
        // Search parameters are not a read's target.
        assert!(
            read(Some("Practitioner"), "_id={{%principal.user}}")
                .await
                .is_err()
        );
        // A caller without a practitioner reads nothing.
        let nobody = principal(None);
        let read_nothing = asked(
            &attribute("self", "read", None, "{{%principal.practitioner}}"),
            &nobody,
        )
        .await;
        assert_eq!(read_nothing.unwrap(), None);
    }

    #[tokio::test]
    async fn an_operation_substitutes_built_in_fields_and_constants_only() {
        let practitioner = principal(Some("Practitioner/p-1"));
        let of = async |parameters: &str| {
            asked(
                &attribute("a", "search-type", Some("Observation"), parameters),
                &practitioner,
            )
            .await
        };

        assert!(of("patient={{%principal.careTeams}}").await.is_err());
        assert!(of("patient={{%careTeams}}").await.is_err());
        assert!(of("_id={{%request.id}}").await.is_err());
        assert_eq!(
            of("code={{%loinc}}|1234-5").await.unwrap(),
            Some(AttributeQuery::SearchType {
                resource_type: AnyResourceType::Observation,
                parameters: pairs(&[("code", "http://loinc.org|1234-5")]),
            })
        );
    }

    #[tokio::test]
    async fn a_search_type_needs_a_resource_type() {
        let query = asked(
            &attribute("careTeams", "search-type", None, CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        )
        .await;
        assert!(query.is_err());
    }

    /// R5 added `DeviceAssociation`, which an R4 project's attribute cannot ask for.
    #[test]
    fn an_operation_names_resource_types_of_the_release() {
        let search = attribute("devices", "search-type", Some("DeviceAssociation"), "");
        let read = attribute("device", "read", None, "DeviceAssociation/1");

        let refused = Operation::parse(FHIRRelease::R4, &search).unwrap_err();
        assert!(
            refused.contains("unknown resource type 'DeviceAssociation'"),
            "{refused}"
        );
        assert!(Operation::parse(FHIRRelease::R4, &read).is_err());
        assert!(Operation::parse(FHIRRelease::R5, &search).is_ok());
        assert!(Operation::parse(FHIRRelease::R5, &read).is_ok());
    }

    #[test]
    fn only_the_principal_attributes_the_manifest_lists_are_looked_up() {
        let mut request_scope = attribute("encounter", "search-type", Some("Encounter"), "");
        request_scope.scope = Accesspolicyv3attributescope::request();
        let manifest_attribute = |id: &str, scope| AccessPolicyV3ManifestAttribute {
            attributeId: Box::new(FHIRId::from(id.to_string())),
            scope,
        };
        let policy = AccessPolicyV3 {
            attribute: Some(vec![
                attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
                attribute("unused", "search-type", Some("Group"), ""),
                request_scope,
            ]),
            manifest: Some(vec![AccessPolicyV3Manifest {
                rule: Box::new(FHIRString::from("rule[0]".to_string())),
                attribute: vec![
                    manifest_attribute("careTeams", Accesspolicyv3attributescope::principal()),
                    manifest_attribute("encounter", Accesspolicyv3attributescope::request()),
                ],
            }]),
            ..Default::default()
        };

        let ids: Vec<_> = referenced_principal_attributes(&policy)
            .map(attribute_id)
            .collect();
        assert_eq!(ids, ["careTeams"]);
    }

    #[tokio::test]
    async fn a_query_asked_more_than_once_is_looked_up_once() {
        let policy = |id: &str| AccessPolicyV3 {
            id: Some(id.to_string()),
            ..Default::default()
        };
        let (nurse, doctor) = (policy("nurse"), policy("doctor"));
        let read = |id: &str| AttributeQuery::Read {
            resource_type: AnyResourceType::CareTeam,
            id: id.to_string(),
        };
        let asked = std::sync::Mutex::new(Vec::new());
        let lookup = |query: AttributeQuery| {
            asked.lock().unwrap().push(query.clone());
            async move {
                if query == read("ct-1") {
                    Ok(Arc::new(vec![care_team("ct-1", "Patient/a")]))
                } else {
                    Err(invalid("The read failed.".to_string()))
                }
            }
        };

        let mut values = AttributeValues::default();
        let pending = [
            (&nurse, "team", Pending::Query(read("ct-1"))),
            (&nurse, "same", Pending::Query(read("ct-1"))),
            (&doctor, "team", Pending::Query(read("ct-1"))),
            (&doctor, "failing", Pending::Query(read("ct-2"))),
            (&doctor, "empty", Pending::Known(Arc::default())),
            (
                &doctor,
                "broken",
                Pending::Failed("no operation".to_string()),
            ),
        ];
        settle(&mut values, pending, lookup).await;

        assert_eq!(*asked.lock().unwrap(), [read("ct-1"), read("ct-2")]);
        let valued = |policy: &AccessPolicyV3| {
            let mut ids: Vec<_> = values.of(policy).unwrap().keys().cloned().collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(valued(&nurse), ["same", "team"]);
        // The attributes that failed, or whose lookup did, have no value.
        assert_eq!(valued(&doctor), ["empty", "team"]);
    }

    #[test]
    fn a_request_scope_operation_reads_request_attributes_by_id_alone() {
        let known = PolicyValues::from([(
            "target".to_string(),
            Arc::new(vec![care_team("ct-1", "Patient/a")]),
        )]);
        let reads = |expression: &str, allowed: Reads<'_>| {
            check_reads(&constants(std::iter::once(expression)).unwrap(), allowed)
        };
        let with_target = Reads::Request(Some(&known));

        assert!(reads("%target.subject.reference", with_target).is_ok());
        assert!(reads("%request.id", with_target).is_ok());
        assert!(reads("%principal.practitioner", with_target).is_ok());
        assert!(reads("%loinc", with_target).is_ok());
        // `%principal` holds principal-scope attributes, which no operation reads.
        assert!(reads("%principal.target", with_target).is_err());
        assert!(reads("%encounter", with_target).is_err());
        // Before the first lookups no attribute has a value.
        assert!(reads("%target.id", Reads::Request(None)).is_err());
    }

    /// A policy whose principal holds `careTeams`.
    fn with_care_teams(teams: Vec<Resource>) -> (AccessPolicyV3, Principal) {
        let policy = AccessPolicyV3 {
            id: Some("nurse".to_string()),
            ..Default::default()
        };
        let mut principal = principal(Some("Practitioner/p-1"));
        principal
            .attributes
            .insert(&policy, "careTeams", Arc::new(teams));
        (policy, principal)
    }

    #[tokio::test]
    async fn a_constraint_substitutes_principal_attributes() {
        let (policy, mut principal) = with_care_teams(vec![
            care_team("ct-1", "Patient/a"),
            care_team("ct-2", "Patient/b"),
        ]);
        let list = Resource::R4(r4::Resource::List(List {
            id: Some("l-1".to_string()),
            ..Default::default()
        }));
        principal
            .attributes
            .insert(&policy, "lists", Arc::new(vec![list]));
        let substitute = async |search: &str| {
            substitute_search(search, &policy, &principal)
                .await
                .unwrap()
                .unwrap()
        };

        // A reference parameter matches type and id.
        let plans = substitute("care-team=CareTeam/{{%principal.careTeams.id}}").await;
        assert_eq!(
            values(&plans, "care-team"),
            ["CareTeam/ct-1", "CareTeam/ct-2"]
        );
        // `_list` takes List ids.
        let listed = substitute("_list={{%lists.id}}").await;
        assert_eq!(values(&listed, "_list"), ["l-1"]);

        let patients =
            substitute("patient={{%principal.careTeams.subject.reference}}&status=final").await;
        assert_eq!(values(&patients, "patient"), ["Patient/a", "Patient/b"]);
        assert_eq!(values(&patients, "status"), ["final"]);

        let ids = substitute("_id={{%careTeams.subject.getReferenceKey(Patient)}}").await;
        assert_eq!(values(&ids, "_id"), ["a", "b"]);

        let mixed = substitute("participant=Practitioner/p-9,{{%principal.practitioner}}").await;
        assert_eq!(
            values(&mixed, "participant"),
            ["Practitioner/p-9", "Practitioner/p-1"]
        );
    }

    #[tokio::test]
    async fn a_constraint_on_an_empty_attribute_reaches_nothing() {
        let (policy, principal) = with_care_teams(vec![]);

        let substituted = substitute_search(
            "care-team=CareTeam/{{%principal.careTeams.id}}",
            &policy,
            &principal,
        )
        .await;
        assert!(substituted.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_constraint_on_an_attribute_without_a_value_fails() {
        let policy = AccessPolicyV3 {
            id: Some("nurse".to_string()),
            ..Default::default()
        };
        let principal = principal(Some("Practitioner/p-1"));
        let substitute = async |search: &str| substitute_search(search, &policy, &principal).await;

        assert!(
            substitute("care-team=CareTeam/{{%principal.careTeams.id}}")
                .await
                .is_err()
        );
        assert!(substitute("_id={{%careTeams.id}}").await.is_err());
        assert!(substitute("_id={{%request.id}}").await.is_err());
    }

    #[tokio::test]
    async fn a_substituted_value_is_one_value_of_one_parameter() {
        let policy = AccessPolicyV3::default();
        let principal = Principal {
            user: "a,b&_id=x".to_string(),
            ..Default::default()
        };

        let parameters = substitute_search("subject={{%principal.user}}", &policy, &principal)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(values(&parameters, "subject"), ["a,b&_id=x"]);
        assert!(parameters.get("_id").is_none());
    }
}
