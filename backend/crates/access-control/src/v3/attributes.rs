//! Principal-scope attributes: what a policy knows about the caller, looked up once per
//! principal rather than for every request.
//!
//! An attribute declared with scope `principal` is a read or a search whose parameters
//! substitute the caller's built-in fields (`%principal.user`, `%principal.practitioner`)
//! and FHIR environment variables such as `%loinc`. The server works out what to look up
//! ([`AttributeQuery::of`]), looks it up as the system in the request's tenant and
//! project ([`run_attribute_query`]), keeps the result for a while, and hands it to
//! evaluation in [`PrincipalAttributes`]. Rules read the value as a list, through
//! `%principal.<attributeId>` or `%<attributeId>`; it goes nowhere else.
//!
//! Only the attributes a policy's rules reference are looked up
//! ([`principal_attributes`], from the manifest the server keeps on the policy). An
//! attribute left without a value, because its lookup failed or matched too much, makes
//! the rules that read it indeterminate, never an empty list a deny rule would miss.
//!
//! A constraint's search string substitutes the same values ([`substitute_search`]).

use super::Principal;
use haste_fhir_client::{
    FHIRClient,
    url::{ParsedParameters, escape},
};
use haste_fhir_model::r4::{
    conversion::downcast_string,
    generated::{
        resources::{AccessPolicyV3, AccessPolicyV3Attribute, BundleEntry, Resource, ResourceType},
        terminology::{
            AccessPolicyAttributeOperationTypes, Accesspolicyv3attributescope, IssueType,
            SearchEntryMode,
        },
        types::Reference,
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::fhir_environment_variable;
use haste_reflect::MetaValue;
use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::Arc,
};

/// Most resources a principal-scope search may match. A search that matches more leaves
/// the attribute without a value: part of a list could leave a deny rule unmatched.
pub const MAX_ATTRIBUTE_RESOURCES: usize = 1_000;

/// Most values one search parameter expands to when its substitutions multiply.
const MAX_PARAMETER_VALUES: usize = 10_000;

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
    SearchType {
        resource_type: ResourceType,
        parameters: Vec<(String, String)>,
    },
    SearchSystem {
        parameters: Vec<(String, String)>,
    },
}

impl AttributeQuery {
    /// What `attribute`'s operation asks for `principal`, with the principal's built-in
    /// fields and FHIR environment variables substituted. `None` when a substitution has
    /// no value, a caller without a practitioner say: the attribute is then an empty list
    /// and there is nothing to look up.
    ///
    /// A read's parameters name one resource, `Type/id`, or an id of the operation's
    /// `resourceType`.
    ///
    /// # Errors
    ///
    /// The attribute has no operation, or one of an unsupported type; a search-type or a
    /// read of a bare id has no `resourceType`; a read names more than one resource; a
    /// substitution is not a built-in field or an environment variable.
    pub fn of(
        attribute: &AccessPolicyV3Attribute,
        principal: &Principal,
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
        // An attribute's own operation substitutes built-in fields only.
        let values = Values {
            principal,
            attributes: None,
        };

        let operation_type = &operation.type_;
        if *operation_type == AccessPolicyAttributeOperationTypes::read() {
            let targets = expand_item(parameters.trim(), &values, false, false)
                .map_err(|m| fail(m.as_str()))?;
            let target = match targets.as_slice() {
                [] => return Ok(None),
                [target] => target,
                _ => return Err(fail("a read names more than one resource")),
            };
            let (named_type, read_id) = match target.split_once('/') {
                Some((named_type, read_id)) => (Some(named_type), read_id),
                None => (None, target.as_str()),
            };
            let resource_type = match (resource_type, named_type) {
                (Some(declared), Some(named)) if declared.as_ref() != named => {
                    return Err(fail(&format!(
                        "the read names a {named}, not a {}",
                        declared.as_ref()
                    )));
                }
                (Some(declared), _) => declared,
                (None, Some(named)) => ResourceType::try_from(named)
                    .map_err(|_| fail(&format!("unknown resource type '{named}'")))?,
                (None, None) => {
                    return Err(fail("a read of a bare id needs a resourceType"));
                }
            };
            Ok(Some(Self::Read {
                resource_type,
                id: read_id.to_string(),
            }))
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_type() {
            let resource_type =
                resource_type.ok_or_else(|| fail("a search-type needs a resourceType"))?;
            Ok(substitute_pairs(parameters, &values)
                .map_err(|m| fail(m.as_str()))?
                .map(|parameters| Self::SearchType {
                    resource_type,
                    parameters,
                }))
        } else if *operation_type == AccessPolicyAttributeOperationTypes::search_system() {
            Ok(substitute_pairs(parameters, &values)
                .map_err(|m| fail(m.as_str()))?
                .map(|parameters| Self::SearchSystem { parameters }))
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
                .search_type(ctx, *resource_type, bounded(parameters)?)
                .await?
        }
        AttributeQuery::SearchSystem { parameters } => {
            client.search_system(ctx, bounded(parameters)?).await?
        }
    };

    let entries = bundle.entry.unwrap_or_default();
    if entries.iter().filter(|entry| is_match(entry)).count() > MAX_ATTRIBUTE_RESOURCES {
        return Err(invalid(&format!(
            "A principal-scope attribute's search matches more than {MAX_ATTRIBUTE_RESOURCES} resources."
        )));
    }
    Ok(entries
        .into_iter()
        .filter_map(|entry| entry.resource.map(|resource| *resource))
        .collect())
}

/// `parameters` asking for one match more than an attribute may hold, so a result that
/// holds that many is known to be cut short. Any `_count` of the policy's is replaced.
fn bounded(parameters: &[(String, String)]) -> Result<ParsedParameters, OperationOutcomeError> {
    let mut pairs: Vec<(&str, String)> = parameters
        .iter()
        .filter(|(name, _)| name != "_count")
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    pairs.push(("_count", (MAX_ATTRIBUTE_RESOURCES + 1).to_string()));
    Ok(ParsedParameters::try_from(pairs.as_slice())?)
}

fn is_match(entry: &BundleEntry) -> bool {
    entry
        .search
        .as_ref()
        .and_then(|search| search.mode.as_ref())
        .is_none_or(|mode| mode == &SearchEntryMode::match_())
}

/// `search`, a constraint's search string, with `policy`'s principal-scope attributes,
/// the principal's built-in fields and FHIR environment variables substituted, as the
/// parameters to search with.
///
/// A resource substitutes as `Type/id`, the reference a reference parameter matches on
/// type and id, or as its id in `_id` and `_list`, which take ids;
/// `%<attributeId>.element` (or `%principal.<attributeId>.element`) as the element's
/// values, a reference as its reference. Several values make the parameter match any of
/// them. `None` when a parameter is left without a value, as a principal with no care
/// teams leaves `care-team=%principal.careTeams`: the search reaches nothing.
///
/// # Errors
///
/// The search string is not `name=value` pairs, or a substitution is `%request`, an
/// attribute without a value, or anything else unknown.
pub fn substitute_search(
    search: &str,
    policy: &AccessPolicyV3,
    principal: &Principal,
) -> Result<Option<ParsedParameters>, OperationOutcomeError> {
    let none = HashMap::new();
    let values = Values {
        principal,
        attributes: Some(principal.attributes.of(policy).unwrap_or(&none)),
    };
    let Some(pairs) =
        substitute_pairs(search, &values).map_err(|m| invalid(&format!("'{search}': {m}.")))?
    else {
        return Ok(None);
    };
    Ok(Some(ParsedParameters::try_from(pairs.as_slice())?))
}

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}

/// What substitutions draw on.
struct Values<'a> {
    principal: &'a Principal,
    /// One policy's attributes that have a value; `None` in an attribute's own
    /// operation, which substitutes built-in fields only.
    attributes: Option<&'a HashMap<String, AttributeValue>>,
}

impl Values<'_> {
    /// The values `substitution` stands for, ids alone when `ids` is set.
    fn of(&self, substitution: &Substitution<'_>, ids: bool) -> Result<Vec<String>, String> {
        match (substitution.name, substitution.members.as_slice()) {
            ("principal", ["user"]) => Ok(vec![self.principal.user.clone()]),
            ("principal", ["practitioner"]) => Ok(self
                .principal
                .practitioner
                .iter()
                .map(|practitioner| reference_value(practitioner, ids))
                .collect()),
            ("principal", [attribute, element @ ..]) => self.attribute(attribute, element, ids),
            ("principal" | "request", _) => Err(format!("{substitution} cannot be substituted")),
            (name, element) => match (self.value(name), fhir_environment_variable(name)) {
                (Some(_), _) => self.attribute(name, element, ids),
                (None, Some(constant)) if element.is_empty() => Ok(vec![constant]),
                _ => Err(format!("{substitution} is not a principal value")),
            },
        }
    }

    fn value(&self, attribute: &str) -> Option<&AttributeValue> {
        self.attributes?.get(attribute)
    }

    /// The values of `attribute`, or of `element` of each of its resources.
    fn attribute(
        &self,
        attribute: &str,
        element: &[&str],
        ids: bool,
    ) -> Result<Vec<String>, String> {
        let resources = self.value(attribute).ok_or_else(|| {
            format!("'{attribute}' is not a principal-scope attribute with a value")
        })?;
        match element {
            [] => Ok(resources
                .iter()
                .filter_map(|resource| {
                    let id = resource.id().as_deref()?;
                    Some(if ids {
                        id.to_string()
                    } else {
                        format!("{}/{id}", resource.resource_type().as_ref())
                    })
                })
                .collect()),
            [element] => {
                let mut values = Vec::new();
                for resource in resources.iter() {
                    if !resource.fields().iter().any(|field| field == element) {
                        return Err(format!(
                            "a {} has no element '{element}'",
                            resource.resource_type().as_ref()
                        ));
                    }
                    for value in resource
                        .get_field(element)
                        .map(|value| value.flatten())
                        .unwrap_or_default()
                    {
                        values.push(element_value(value, ids).ok_or_else(|| {
                            format!("'{attribute}.{element}' is neither a reference nor a string")
                        })?);
                    }
                }
                Ok(values)
            }
            _ => Err(format!(
                "'{attribute}' has no nested elements to substitute"
            )),
        }
    }
}

/// A reference's target, or a string element's value.
fn element_value(value: &dyn MetaValue, ids: bool) -> Option<String> {
    if let Some(reference) = value.as_any().downcast_ref::<Reference>() {
        let target = reference.reference.as_ref()?.value.as_deref()?;
        return Some(reference_value(target, ids));
    }
    downcast_string(value).ok()
}

/// `Type/id`, or its id alone when `ids` is set.
fn reference_value(reference: &str, ids: bool) -> String {
    if !ids {
        return reference.to_string();
    }
    let reference = reference
        .split_once("/_history/")
        .map_or(reference, |(current, _)| current);
    reference
        .rsplit('/')
        .next()
        .unwrap_or(reference)
        .to_string()
}

/// `search`'s `name=value` pairs with every substitution made. `None` when a parameter
/// is left without any value.
fn substitute_pairs(
    search: &str,
    values: &Values<'_>,
) -> Result<Option<Vec<(String, String)>>, String> {
    let search = search.strip_prefix('?').unwrap_or(search);
    let mut pairs = Vec::new();
    for pair in search.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("'{pair}' is not name=value"))?;
        // `_id` and `_list` take ids; any other parameter a resource is put in is a
        // reference.
        let ids = matches!(name, "_id" | "_list") || name.starts_with("_id:");

        let mut expanded = Vec::new();
        for item in items(value) {
            expanded.extend(expand_item(item, values, ids, true)?);
            if expanded.len() > MAX_PARAMETER_VALUES {
                return Err(format!(
                    "'{name}' expands to more than {MAX_PARAMETER_VALUES} values"
                ));
            }
        }
        if expanded.is_empty() {
            return Ok(None);
        }
        pairs.push((name.to_string(), expanded.join(",")));
    }
    Ok(Some(pairs))
}

/// A parameter value's comma-separated items, escaped commas kept inside their item.
fn items(value: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (at, c) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            ',' => {
                items.push(&value[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    items.push(&value[start..]);
    items
}

/// Every text `item` stands for once each substitution in it takes each of its values:
/// none when one of them has none. Substituted values are escaped when `escaped` is set,
/// as text inside a search value must be.
fn expand_item(
    item: &str,
    values: &Values<'_>,
    ids: bool,
    escaped: bool,
) -> Result<Vec<String>, String> {
    let mut expanded = vec![String::new()];
    let mut rest = item;
    while let Some((before, substitution, after)) = next_substitution(rest) {
        let substituted = values.of(&substitution, ids)?;
        if expanded.len().saturating_mul(substituted.len()) > MAX_PARAMETER_VALUES {
            return Err(format!(
                "{substitution} expands to more than {MAX_PARAMETER_VALUES} values"
            ));
        }
        expanded = expanded
            .iter()
            .flat_map(|prefix| {
                substituted.iter().map(move |value| {
                    let value = if escaped { escape(value) } else { value.into() };
                    format!("{prefix}{before}{value}")
                })
            })
            .collect();
        rest = after;
    }
    for text in &mut expanded {
        text.push_str(rest);
    }
    Ok(expanded)
}

/// `%name`, `%name.member` or `%name.member.element` in a search string.
struct Substitution<'s> {
    name: &'s str,
    members: Vec<&'s str>,
}

impl fmt::Display for Substitution<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "%{}", self.name)?;
        for member in &self.members {
            write!(f, ".{member}")?;
        }
        Ok(())
    }
}

/// The first substitution in `text`: the text before it, it, and the text after. A `%`
/// not followed by an identifier is text.
fn next_substitution(text: &str) -> Option<(&str, Substitution<'_>, &str)> {
    let mut from = 0;
    while let Some(offset) = text[from..].find('%') {
        let at = from + offset;
        if let Some(name) = identifier(&text[at + 1..]) {
            let mut end = at + 1 + name.len();
            let mut members = Vec::new();
            while members.len() < 2 {
                let Some(member) = text[end..].strip_prefix('.').and_then(identifier) else {
                    break;
                };
                members.push(member);
                end += 1 + member.len();
            }
            return Some((&text[..at], Substitution { name, members }, &text[end..]));
        }
        from = at + 1;
    }
    None
}

/// The identifier `text` starts with, if any.
fn identifier(text: &str) -> Option<&str> {
    let starts = |c: char| c.is_ascii_alphabetic() || c == '_';
    let continues = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let end = text
        .char_indices()
        .take_while(|&(at, c)| if at == 0 { starts(c) } else { continues(c) })
        .last()
        .map(|(at, c)| at + c.len_utf8())?;
    Some(&text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::url::ParsedParameter;
    use haste_fhir_model::r4::generated::{
        resources::{
            AccessPolicyV3AttributeOperation, AccessPolicyV3Manifest,
            AccessPolicyV3ManifestAttribute, CareTeam, List,
        },
        types::{FHIRCode, FHIRId, FHIRString},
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

    const CARE_TEAMS: &str = "participant=%principal.practitioner&status=active&_elements=subject";

    #[test]
    fn a_search_substitutes_the_principal_practitioner() {
        let query = AttributeQuery::of(
            &attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        )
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

    #[test]
    fn a_principal_without_a_practitioner_has_nothing_to_look_up() {
        let query = AttributeQuery::of(
            &attribute("careTeams", "search-type", Some("CareTeam"), CARE_TEAMS),
            &principal(None),
        )
        .unwrap();

        assert_eq!(query, None);
    }

    #[test]
    fn a_read_names_one_resource() {
        let practitioner = principal(Some("Practitioner/p-1"));
        let read = |resource_type: Option<&str>, parameters: &str| {
            AttributeQuery::of(
                &attribute("self", "read", resource_type, parameters),
                &practitioner,
            )
        };

        let expected = Some(AttributeQuery::Read {
            resource_type: ResourceType::Practitioner,
            id: "p-1".to_string(),
        });
        assert_eq!(read(None, "%principal.practitioner").unwrap(), expected);
        assert_eq!(
            read(Some("Practitioner"), "%principal.practitioner").unwrap(),
            expected
        );
        assert_eq!(
            read(Some("User"), "%principal.user").unwrap(),
            Some(AttributeQuery::Read {
                resource_type: ResourceType::User,
                id: "user-1".to_string(),
            })
        );
        assert!(read(Some("Patient"), "%principal.practitioner").is_err());
        assert!(read(None, "%principal.user").is_err());
    }

    #[test]
    fn an_operation_substitutes_built_in_fields_and_constants_only() {
        let of = |parameters: &str| {
            AttributeQuery::of(
                &attribute("a", "search-type", Some("Observation"), parameters),
                &principal(Some("Practitioner/p-1")),
            )
        };

        assert!(of("patient=%principal.careTeams").is_err());
        assert!(of("patient=%careTeams").is_err());
        assert!(of("_id=%request.id").is_err());
        assert_eq!(
            of("code=%loinc|1234-5").unwrap(),
            Some(AttributeQuery::SearchType {
                resource_type: ResourceType::Observation,
                parameters: pairs(&[("code", "http://loinc.org|1234-5")]),
            })
        );
    }

    #[test]
    fn a_search_type_needs_a_resource_type() {
        let query = AttributeQuery::of(
            &attribute("careTeams", "search-type", None, CARE_TEAMS),
            &principal(Some("Practitioner/p-1")),
        );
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

    #[test]
    fn a_constraint_substitutes_principal_attributes() {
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
        let substitute = |search: &str| {
            substitute_search(search, &policy, &principal)
                .unwrap()
                .unwrap()
        };

        // A reference parameter matches type and id.
        let plans = substitute("care-team=%principal.careTeams");
        assert_eq!(
            values(&plans, "care-team"),
            ["CareTeam/ct-1", "CareTeam/ct-2"]
        );
        // `_list` takes List ids.
        let listed = substitute("_list=%lists");
        assert_eq!(values(&listed, "_list"), ["l-1"]);

        let patients = substitute("patient=%principal.careTeams.subject&status=final");
        assert_eq!(values(&patients, "patient"), ["Patient/a", "Patient/b"]);
        assert_eq!(values(&patients, "status"), ["final"]);

        let ids = substitute("_id=%careTeams.subject");
        assert_eq!(values(&ids, "_id"), ["a", "b"]);

        let mixed = substitute("participant=Practitioner/p-9,%principal.practitioner");
        assert_eq!(
            values(&mixed, "participant"),
            ["Practitioner/p-9", "Practitioner/p-1"]
        );
    }

    #[test]
    fn a_constraint_on_an_empty_attribute_reaches_nothing() {
        let (policy, principal) = with_care_teams(vec![]);

        let substituted = substitute_search("care-team=%principal.careTeams", &policy, &principal);
        assert!(substituted.unwrap().is_none());
    }

    #[test]
    fn a_constraint_on_an_attribute_without_a_value_fails() {
        let policy = AccessPolicyV3 {
            id: Some("nurse".to_string()),
            ..Default::default()
        };
        let principal = principal(Some("Practitioner/p-1"));

        assert!(substitute_search("care-team=%principal.careTeams", &policy, &principal).is_err());
        assert!(substitute_search("_id=%request.id", &policy, &principal).is_err());
    }

    #[test]
    fn a_substituted_value_is_one_value_of_one_parameter() {
        let policy = AccessPolicyV3::default();
        let principal = Principal {
            user: "a,b&_id=x".to_string(),
            ..Default::default()
        };

        let parameters = substitute_search("subject=%principal.user", &policy, &principal)
            .unwrap()
            .unwrap();
        assert_eq!(values(&parameters, "subject"), ["a,b&_id=x"]);
        assert!(parameters.get("_id").is_none());
    }
}
