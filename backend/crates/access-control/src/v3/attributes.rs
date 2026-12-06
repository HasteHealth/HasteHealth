//! Principal-scope attributes: what a policy knows about the caller, looked up once per
//! principal rather than for every request.
//!
//! An attribute declared with scope `principal` is a read or a search written as
//! x-fhir-query, whose `{{ FHIRPath }}` expressions read the caller's built-in fields
//! (`{{%principal.user}}`, `{{%principal.practitioner}}`) and FHIR environment variables
//! such as `%loinc`. The server works out what to look up ([`AttributeQuery::of`]), looks
//! it up as the system in the request's tenant and project ([`run_attribute_query`]),
//! keeps the result for a while, and hands it to evaluation in [`PrincipalAttributes`].
//! Rules read the value as a list, through `%principal.<attributeId>` or
//! `%<attributeId>`; it goes nowhere else.
//!
//! Only the attributes a policy's rules reference are looked up
//! ([`principal_attributes`], from the manifest the server keeps on the policy). An
//! attribute left without a value, because its lookup failed or matched too much, makes
//! the rules that read it indeterminate, never an empty list a deny rule would miss.
//!
//! A constraint's search, x-fhir-query as well, also reads the policy's principal-scope
//! attributes ([`substitute_search`]).

use super::{PRINCIPAL_FIELDS, PolicyPrincipal, Principal, config};
use haste_fhir_client::{
    FHIRClient,
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::r4::generated::{
    resources::{AccessPolicyV3, AccessPolicyV3Attribute, BundleEntry, Resource, ResourceType},
    terminology::{
        AccessPolicyAttributeOperationTypes, Accesspolicyv3attributescope, IssueType,
        SearchEntryMode,
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, external_constants, fhir_environment_variable};
use haste_x_fhir_query::{ReadTemplate, SearchTemplate};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Most resources a principal-scope search may match. A search that matches more leaves
/// the attribute without a value: part of a list could leave a deny rule unmatched.
pub const MAX_ATTRIBUTE_RESOURCES: usize = 1_000;

/// The value of a principal-scope attribute: the resources its lookup returned.
pub type AttributeValue = Arc<Vec<Resource>>;

/// The caller's principal-scope attributes that have a value, by policy and attribute
/// id: two policies may declare attributes of the same id.
#[derive(Clone, Debug, Default)]
pub struct PrincipalAttributes(HashMap<String, HashMap<String, AttributeValue>>);

impl PrincipalAttributes {
    /// Records `value` as `policy`'s attribute `attribute_id`.
    pub fn insert(&mut self, policy: &AccessPolicyV3, attribute_id: &str, value: AttributeValue) {
        self.0
            .entry(policy_key(policy).to_string())
            .or_default()
            .insert(attribute_id.to_string(), value);
    }

    /// `policy`'s attributes that have a value.
    pub(super) fn of(&self, policy: &AccessPolicyV3) -> Option<&HashMap<String, AttributeValue>> {
        self.0.get(policy_key(policy))
    }
}

/// Policies are told apart by id; one evaluated without an id is "".
fn policy_key(policy: &AccessPolicyV3) -> &str {
    policy.id.as_deref().unwrap_or_default()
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

/// The principal-scope attributes `policy`'s rules reference, by the manifest the server
/// keeps on it: the ones to look up before evaluating it.
pub fn principal_attributes(
    policy: &AccessPolicyV3,
) -> impl Iterator<Item = &AccessPolicyV3Attribute> {
    let referenced: HashSet<&str> = policy
        .manifest
        .iter()
        .flatten()
        .flat_map(|entry| &entry.attribute)
        .filter(|attribute| attribute.scope == Accesspolicyv3attributescope::principal())
        .filter_map(|attribute| attribute.attributeId.value.as_deref())
        .collect();

    policy.attribute.iter().flatten().filter(move |attribute| {
        is_principal_scope(attribute)
            && attribute
                .attributeId
                .value
                .as_deref()
                .is_some_and(|id| referenced.contains(id))
    })
}

/// What a principal-scope attribute's operation asks for one principal, its
/// substitutions made. The answer depends on nothing else, so principals and policies
/// that ask the same can share it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AttributeQuery {
    Read {
        resource_type: ResourceType,
        id: String,
    },
    /// `parameters` as `name=value` pairs, values escaped.
    SearchType {
        resource_type: ResourceType,
        parameters: Vec<(String, String)>,
    },
    /// `parameters` as `name=value` pairs, values escaped.
    SearchSystem { parameters: Vec<(String, String)> },
}

impl AttributeQuery {
    /// What `attribute`'s operation asks for `principal`: its x-fhir-query evaluated with
    /// the principal's built-in fields and FHIR environment variables. `None` when an
    /// expression yields nothing, `{{%principal.practitioner}}` for a caller without a
    /// practitioner say: the attribute is then an empty list and there is nothing to look
    /// up.
    ///
    /// A read's parameters name one resource, `Type/id` or an id of the operation's
    /// `resourceType`; a search's are `name=value` pairs.
    ///
    /// # Errors
    ///
    /// The attribute has no operation, or one of an unsupported type; a search-type or a
    /// read of a bare id has no `resourceType`; a read names another type than its
    /// `resourceType`, or more than one resource; the x-fhir-query does not parse, an
    /// expression reads anything but a built-in field or an environment variable, or one
    /// fails.
    pub async fn of(
        attribute: &AccessPolicyV3Attribute,
        principal: &Principal,
    ) -> Result<Option<Self>, OperationOutcomeError> {
        // An attribute's own operation reads built-in fields only.
        let principal = PolicyPrincipal::built_in(principal);
        Self::with(attribute, &config(None, &principal), Reads::default()).await
    }

    /// What `attribute`'s operation asks, its expressions evaluated with `config`'s
    /// variables and reading nothing but what `reads` allows besides `%principal`'s
    /// built-in fields and FHIR environment variables. See [`AttributeQuery::of`].
    pub(super) async fn with(
        attribute: &AccessPolicyV3Attribute,
        config: &Arc<Config<'_>>,
        reads: Reads<'_>,
    ) -> Result<Option<Self>, OperationOutcomeError> {
        let id = attribute.attributeId.value.as_deref().unwrap_or_default();
        let fail = |message: &str| invalid(&format!("Attribute '{id}': {message}."));

        let operation = attribute
            .operation
            .as_ref()
            .ok_or_else(|| fail("it has no operation"))?;
        let resource_type = operation
            .resourceType
            .as_ref()
            .and_then(|code| code.value.as_deref())
            .map(|name| {
                ResourceType::try_from(name)
                    .map_err(|_| fail(&format!("unknown resource type '{name}'")))
            })
            .transpose()?;
        let parameters = operation
            .parameters
            .as_ref()
            .and_then(|parameters| parameters.value.as_deref())
            .unwrap_or_default();

        let operation_type = &operation.type_;
        if *operation_type == AccessPolicyAttributeOperationTypes::read() {
            let template =
                ReadTemplate::parse(parameters).map_err(|error| fail(&error.to_string()))?;
            check_reads(template.expressions(), reads).map_err(|message| fail(&message))?;
            let Some(target) = template
                .evaluate(vec![], config.clone())
                .await
                .map_err(|error| fail(&diagnostics(&error)))?
            else {
                return Ok(None);
            };
            let resource_type = match (resource_type, target.resource_type) {
                (Some(declared), Some(named)) if declared != named => {
                    return Err(fail(&format!(
                        "the read names a {}, not a {}",
                        named.as_ref(),
                        declared.as_ref()
                    )));
                }
                (Some(resource_type), _) | (None, Some(resource_type)) => resource_type,
                (None, None) => {
                    return Err(fail("a read of a bare id needs a resourceType"));
                }
            };
            Ok(Some(Self::Read {
                resource_type,
                id: target.id,
            }))
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_type() {
            let resource_type =
                resource_type.ok_or_else(|| fail("a search-type needs a resourceType"))?;
            Ok(evaluate_search(parameters, config, reads)
                .await
                .map_err(|message| fail(&message))?
                .map(|parameters| Self::SearchType {
                    resource_type,
                    parameters: pairs(&parameters),
                }))
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_system() {
            Ok(evaluate_search(parameters, config, reads)
                .await
                .map_err(|message| fail(&message))?
                .map(|parameters| Self::SearchSystem {
                    parameters: pairs(&parameters),
                }))
        } else {
            Err(fail(
                "its operation type is not read, search-type or search-system",
            ))
        }
    }
}

/// Looks `query` up through `client` as `ctx`: the attribute's value. A search's value
/// is every resource of its result, matches and includes alike.
///
/// # Errors
///
/// The lookup fails, its parameters do not parse, or a search matches more than
/// [`MAX_ATTRIBUTE_RESOURCES`] resources.
pub async fn run_attribute_query<CTX, Client>(
    client: &Client,
    ctx: CTX,
    query: &AttributeQuery,
) -> Result<Vec<Resource>, OperationOutcomeError>
where
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    run_bounded(client, ctx, query, MAX_ATTRIBUTE_RESOURCES).await
}

/// Looks `query` up as [`run_attribute_query`] does, a search matching at most `limit`
/// resources.
pub(super) async fn run_bounded<CTX, Client>(
    client: &Client,
    ctx: CTX,
    query: &AttributeQuery,
    limit: usize,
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
            client
                .search_type(ctx, *resource_type, bounded(parameters, limit)?)
                .await?
        }
        AttributeQuery::SearchSystem { parameters } => {
            client
                .search_system(ctx, bounded(parameters, limit)?)
                .await?
        }
    };

    let entries = bundle.entry.unwrap_or_default();
    if entries.iter().filter(|entry| is_match(entry)).count() > limit {
        return Err(invalid(&format!(
            "An attribute's search matches more than {limit} resources."
        )));
    }
    Ok(entries
        .into_iter()
        .filter_map(|entry| entry.resource.map(|resource| *resource))
        .collect())
}

/// `parameters` asking for one match more than the `limit` an attribute may hold, so a
/// result that holds that many is known to be cut short. Any `_count` of the policy's is
/// replaced.
fn bounded(
    parameters: &[(String, String)],
    limit: usize,
) -> Result<ParsedParameters, OperationOutcomeError> {
    let mut pairs: Vec<(&str, String)> = parameters
        .iter()
        .filter(|(name, _)| name != "_count")
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    pairs.push(("_count", (limit + 1).to_string()));
    Ok(ParsedParameters::try_from(pairs.as_slice())?)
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
    let reads = Reads {
        request: false,
        attributes: Some(&principal.attributes),
    };
    evaluate_search(search, &config(None, &principal), reads)
        .await
        .map_err(|message| invalid(&format!("'{search}': {message}.")))
}

/// What a substitution's expressions may read besides `%principal`'s built-in fields and
/// FHIR environment variables.
#[derive(Clone, Copy, Default)]
pub(super) struct Reads<'a> {
    /// `%request`, which a request-scope attribute's operation reads.
    pub request: bool,
    /// The attributes it may read, those with a value; `None` reads none.
    pub attributes: Option<&'a HashMap<String, AttributeValue>>,
}

/// `query`, a search as x-fhir-query, evaluated with `config`'s variables; its
/// expressions may read what `reads` allows and nothing else (see [`check_reads`]).
async fn evaluate_search(
    query: &str,
    config: &Arc<Config<'_>>,
    reads: Reads<'_>,
) -> Result<Option<ParsedParameters>, String> {
    let template = SearchTemplate::parse(query).map_err(|error| error.to_string())?;
    check_reads(template.expressions(), reads)?;
    template
        .evaluate(vec![], config.clone())
        .await
        .map_err(|error| diagnostics(&error))
}

/// Refuses an expression that reads what a substitution may not: `%request` unless
/// `reads` allows it, or an attribute missing from its attributes. `None` is a
/// principal-scope attribute's own operation, which reads no attribute; in a constraint
/// an attribute without a value is refused rather than read as an empty list.
/// `%principal`'s built-in fields and FHIR environment variables are always there.
fn check_reads<'e>(
    expressions: impl Iterator<Item = &'e str>,
    reads: Reads<'_>,
) -> Result<(), String> {
    for expression in expressions {
        let constants = external_constants(expression)
            .map_err(|error| format!("invalid FHIRPath in '{expression}': {error}"))?;
        for constant in constants {
            let attribute = match (constant.name.as_str(), constant.member) {
                ("principal", Some(member)) if !PRINCIPAL_FIELDS.contains(&member.as_str()) => {
                    member
                }
                ("principal", _) => continue,
                ("request", _) if reads.request => continue,
                ("request", _) => {
                    return Err(format!(
                        "'{expression}' reads %request, which a search cannot"
                    ));
                }
                (name, _) if fhir_environment_variable(name).is_some() => continue,
                (name, _) => name.to_string(),
            };
            match reads.attributes {
                None => {
                    return Err(format!(
                        "'{expression}' reads '{attribute}', but an attribute's operation reads \
                         %principal's built-in fields only"
                    ));
                }
                Some(values) if !values.contains_key(&attribute) => {
                    return Err(format!(
                        "'{expression}' reads '{attribute}', which is not a principal-scope \
                         attribute with a value"
                    ));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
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
fn diagnostics(error: &OperationOutcomeError) -> String {
    error
        .outcome()
        .issue
        .iter()
        .filter_map(|issue| issue.diagnostics.as_ref()?.value.as_deref())
        .map(|diagnostics| diagnostics.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join("; ")
}

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::{
        resources::{
            AccessPolicyV3AttributeOperation, AccessPolicyV3Manifest,
            AccessPolicyV3ManifestAttribute, CareTeam, List,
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

    fn care_team(id: &str, subject: &str) -> Resource {
        Resource::CareTeam(CareTeam {
            id: Some(id.to_string()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(subject.to_string()))),
                ..Default::default()
            })),
            ..Default::default()
        })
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
        let query = AttributeQuery::of(
            &attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        )
        .await
        .unwrap();

        assert_eq!(
            query,
            Some(AttributeQuery::SearchType {
                resource_type: ResourceType::CareTeam,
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
        let query = AttributeQuery::of(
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
            AttributeQuery::of(
                &attribute("self", "read", resource_type, parameters),
                &practitioner,
            )
            .await
        };

        let expected = Some(AttributeQuery::Read {
            resource_type: ResourceType::Practitioner,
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
                resource_type: ResourceType::User,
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
        let read_nothing = AttributeQuery::of(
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
            AttributeQuery::of(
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
                resource_type: ResourceType::Observation,
                parameters: pairs(&[("code", "http://loinc.org|1234-5")]),
            })
        );
    }

    #[tokio::test]
    async fn a_search_type_needs_a_resource_type() {
        let query = AttributeQuery::of(
            &attribute("careTeams", "search-type", None, CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        )
        .await;
        assert!(query.is_err());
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

        let ids: Vec<_> = principal_attributes(&policy)
            .filter_map(|attribute| attribute.attributeId.value.as_deref())
            .collect();
        assert_eq!(ids, ["careTeams"]);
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
        let list = Resource::List(List {
            id: Some("l-1".to_string()),
            ..Default::default()
        });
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
