//! What an `AccessPolicyV3`'s expressions reference, checked against the context schema
//! on save, and the manifest built from it: per rule, the attributes it needs and their
//! scopes. Deciding what to load from the policy text, once, keeps evaluation free of
//! discovery.

use haste_fhir_model::{FHIRRelease, terminology::IssueType};
use haste_fhir_model::{
    r4::generated::{
        resources::{
            AccessPolicyV3, AccessPolicyV3Attribute, AccessPolicyV3AttributeOperation,
            AccessPolicyV3Manifest, AccessPolicyV3ManifestAttribute, AccessPolicyV3Rule,
        },
        types::{FHIRId, FHIRString},
    },
    terminology::Accesspolicyv3attributescope,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{ExternalConstant, external_constants, fhir_environment_variable};
use haste_x_fhir_query::{ReadTemplate, SearchTemplate};
use std::collections::HashMap;

/// The fields of `%request` (`RequestReflection` in haste-access-control).
const REQUEST_FIELDS: &[&str] = &[
    "channel",
    "id",
    "level",
    "parameters",
    "resource",
    "resource_type",
    "type",
];

/// The fields every `%principal` has; `%principal.<attributeId>` names a principal-scope
/// attribute instead.
const PRINCIPAL_FIELDS: &[&str] = &["practitioner", "user"];

/// `%target`, the instance an instance-level request reads or writes: a request-scope
/// attribute every policy has without declaring it.
const TARGET: &str = "target";

/// Request-scope attributes are fetched per request, so a policy gets few of them.
const REQUEST_ATTRIBUTE_LIMIT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Principal,
    Request,
}

/// What a `%name` (and member) in a policy stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resolved<'p> {
    Request,
    Principal,
    /// A FHIR environment variable such as `%sct`.
    Environment,
    Attribute(&'p str, Scope),
}

/// Where a reference occurs, which decides what it may read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Target,
    Condition,
    Data,
    /// The parameters of an attribute's operation, with that attribute's scope.
    Operation(Scope),
}

/// The declared attributes by id.
type Declared<'p> = HashMap<&'p str, Scope>;

/// An attribute a rule references: its id and scope.
type Attribute<'p> = (&'p str, Scope);

fn invalid(path: &str, message: &str) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::invalid(), format!("{path}: {message}."))
}

/// Checks every expression and substitution of `policy` against the context schema and
/// returns the manifest: one entry per rule that references attributes.
///
/// # Errors
///
/// Names the rule and the expression of the first unknown attribute or request field,
/// request-scope reference in a target or constraint, attribute depending on another
/// beyond the one hop a request-scope attribute may take, invalid `FHIRPath` or
/// operation, or of too many request-scope attributes.
pub fn manifest(
    release: FHIRRelease,
    policy: &AccessPolicyV3,
) -> Result<Vec<AccessPolicyV3Manifest>, OperationOutcomeError> {
    let declared = declared_attributes(policy)?;
    let dependencies = operation_dependencies(release, policy, &declared)?;
    check_one_hop(&dependencies)?;
    let mut manifest = Vec::new();
    walk_rules(
        policy.rule.as_deref().unwrap_or_default(),
        "rule",
        &declared,
        &mut manifest,
    )?;

    // `%target` is fetched like a declared attribute once a rule or an operation reads it.
    let implicit_target = !declared.contains_key(TARGET)
        && (dependencies
            .iter()
            .any(|dependency| dependency.on == TARGET)
            || manifest
                .iter()
                .flat_map(|entry| &entry.attribute)
                .any(|attribute| attribute.attributeId.value.as_deref() == Some(TARGET)));
    let request_scoped = declared
        .values()
        .filter(|scope| **scope == Scope::Request)
        .count()
        + usize::from(implicit_target);
    if request_scoped > REQUEST_ATTRIBUTE_LIMIT {
        return Err(invalid(
            "AccessPolicyV3.attribute",
            &format!(
                "{request_scoped} request-scope attributes; the limit is {REQUEST_ATTRIBUTE_LIMIT}"
            ),
        ));
    }
    Ok(manifest)
}

/// The declared attributes by id.
fn declared_attributes(policy: &AccessPolicyV3) -> Result<Declared<'_>, OperationOutcomeError> {
    policy
        .attribute
        .iter()
        .flatten()
        .enumerate()
        .map(|(index, attribute)| {
            let id = attribute.attributeId.value.as_deref().unwrap_or_default();
            let scope = match attribute.scope.as_str() {
                Some("principal") => Scope::Principal,
                Some("request") => Scope::Request,
                _ => {
                    return Err(invalid(
                        &format!("AccessPolicyV3.attribute[{index}].scope"),
                        &format!("attribute '{id}' has an unknown scope"),
                    ));
                }
            };
            Ok((id, scope))
        })
        .collect()
}

/// An attribute whose operation reads another: `attribute`, the `index`th declared,
/// depends on `on`.
struct Dependency<'p> {
    index: usize,
    attribute: &'p str,
    on: &'p str,
}

/// Checks the operation of every attribute ([`operation_reads`]) and returns the
/// attributes they read.
fn operation_dependencies<'p>(
    release: FHIRRelease,
    policy: &'p AccessPolicyV3,
    declared: &Declared<'p>,
) -> Result<Vec<Dependency<'p>>, OperationOutcomeError> {
    policy.attribute.iter().flatten().enumerate().try_fold(
        Vec::new(),
        |mut dependencies, (index, attribute)| {
            let id = attribute.attributeId.value.as_deref().unwrap_or_default();
            let reads = operation_reads(release, index, attribute, declared)?;
            dependencies.extend(reads.into_iter().map(|on| Dependency {
                index,
                attribute: id,
                on,
            }));
            Ok(dependencies)
        },
    )
}

/// Checks that `attribute`, the `index`th declared, has an operation of a supported type
/// whose parameters read built-ins only, or for a request-scope attribute other
/// request-scope attributes as well ([`check_one_hop`] says how far). Returns the
/// attributes the parameters read.
fn operation_reads<'p>(
    release: FHIRRelease,
    index: usize,
    attribute: &AccessPolicyV3Attribute,
    declared: &Declared<'p>,
) -> Result<Vec<&'p str>, OperationOutcomeError> {
    let path = format!("AccessPolicyV3.attribute[{index}].operation");
    let id = attribute.attributeId.value.as_deref().unwrap_or_default();
    // The operation type is bound to read, search-type and search-system by its ValueSet.
    let Some(operation) = attribute.operation.as_ref() else {
        return Err(invalid(
            &path,
            &format!("attribute '{id}' needs an operation"),
        ));
    };
    let Some(parameters) = operation
        .parameters
        .as_ref()
        .and_then(|p| p.value.as_deref())
    else {
        return Ok(Vec::new());
    };

    let site = Site::Operation(declared[id]);
    let element = format!("{path}.parameters");
    let read = operation.type_.as_str() == Some("read");
    let form = if read {
        Form::Read(release)
    } else {
        Form::Search
    };
    let resolved = query_references(parameters, &element, form)?
        .iter()
        .map(|reference| check(reference, site, declared, parameters))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|message| invalid(&element, &message))?;
    if read {
        check_read_type(release, operation, parameters, &element)?;
    }
    Ok(resolved
        .into_iter()
        .filter_map(|resolved| match resolved {
            Resolved::Attribute(id, _) => Some(id),
            _ => None,
        })
        .collect())
}

/// A request-scope attribute's operation may read another attribute only when that one
/// reads none: one hop, which also rules out an attribute reading itself.
fn check_one_hop(dependencies: &[Dependency<'_>]) -> Result<(), OperationOutcomeError> {
    dependencies.iter().try_for_each(|dependency| {
        let Dependency {
            index,
            attribute,
            on,
        } = dependency;
        let refuse = |message: &str| {
            Err(invalid(
                &format!("AccessPolicyV3.attribute[{index}].operation.parameters"),
                message,
            ))
        };
        if attribute == on {
            return refuse(&format!("attribute '{attribute}' cannot depend on itself"));
        }
        match dependencies.iter().find(|other| other.attribute == *on) {
            Some(further) => refuse(&format!(
                "attribute '{attribute}' depends on '{on}', which depends on '{}'; one hop is \
                 the limit",
                further.on
            )),
            None => Ok(()),
        }
    })
}

/// A read whose target is written `Type/...` must name the operation's
/// `resourceType`, when it has one.
fn check_read_type(
    release: FHIRRelease,
    operation: &AccessPolicyV3AttributeOperation,
    target: &str,
    element: &str,
) -> Result<(), OperationOutcomeError> {
    let declared = operation
        .resourceType
        .as_ref()
        .and_then(|code| code.value.as_deref());
    let named = ReadTemplate::parse(release, target)
        .ok()
        .and_then(|template| template.resource_type());
    if let (Some(declared), Some(named)) = (declared, named)
        && declared != named.as_ref()
    {
        return Err(invalid(
            element,
            &format!(
                "the read names a {}, not the operation's resourceType {declared}",
                named.as_ref()
            ),
        ));
    }
    Ok(())
}

/// Appends a manifest entry for every rule under `path` that references attributes.
fn walk_rules<'p>(
    rules: &'p [AccessPolicyV3Rule],
    path: &str,
    declared: &Declared<'p>,
    manifest: &mut Vec<AccessPolicyV3Manifest>,
) -> Result<(), OperationOutcomeError> {
    for (index, rule) in rules.iter().enumerate() {
        let path = format!("{path}[{index}]");
        let mut attributes: Vec<Attribute<'p>> = Vec::new();

        let gates = [
            (Site::Target, rule.target.as_ref().map(|t| &t.expression)),
            (
                Site::Condition,
                rule.condition.as_ref().map(|c| &c.expression),
            ),
        ];
        for (site, expression) in gates {
            let Some(expression) = expression.and_then(|e| e.value.as_deref()) else {
                continue;
            };
            let element = format!("AccessPolicyV3.{path}.{}", site_name(site));
            let references = external_constants(expression).map_err(|error| {
                invalid(
                    &element,
                    &format!("invalid FHIRPath in '{expression}': {error}"),
                )
            })?;
            collect(
                &references,
                site,
                declared,
                expression,
                &element,
                &mut attributes,
            )?;
        }
        for (data_index, data) in rule.data.iter().flatten().enumerate() {
            let search = data.search.value.as_deref().unwrap_or_default();
            let element = format!("AccessPolicyV3.{path}.data[{data_index}].search");
            let references = query_references(search, &element, Form::Search)?;
            collect(
                &references,
                Site::Data,
                declared,
                search,
                &element,
                &mut attributes,
            )?;
        }

        if !attributes.is_empty() {
            manifest.push(manifest_entry(&path, &attributes));
        }
        if let Some(nested) = rule.rule.as_deref() {
            walk_rules(nested, &format!("{path}.rule"), declared, manifest)?;
        }
    }
    Ok(())
}

/// Checks each reference at `site` and records the attributes among them, once each.
fn collect<'p>(
    references: &[ExternalConstant],
    site: Site,
    declared: &Declared<'p>,
    text: &str,
    element: &str,
    attributes: &mut Vec<Attribute<'p>>,
) -> Result<(), OperationOutcomeError> {
    for reference in references {
        let resolved =
            check(reference, site, declared, text).map_err(|message| invalid(element, &message))?;
        if let Resolved::Attribute(id, scope) = resolved
            && !attributes.iter().any(|(known, _)| *known == id)
        {
            attributes.push((id, scope));
        }
    }
    Ok(())
}

/// Resolves `reference` against the schema and checks that `site` may read it.
fn check<'p>(
    reference: &ExternalConstant,
    site: Site,
    declared: &Declared<'p>,
    text: &str,
) -> Result<Resolved<'p>, String> {
    let resolved =
        resolve(reference, declared).map_err(|message| format!("{message} in '{text}'"))?;
    allowed(site, resolved).map_err(|message| format!("{message} in '{text}'"))?;
    Ok(resolved)
}

/// What `%name.member` stands for, or why it is unknown.
fn resolve<'p>(
    reference: &ExternalConstant,
    declared: &Declared<'p>,
) -> Result<Resolved<'p>, String> {
    let member = reference.member.as_deref();
    match reference.name.as_str() {
        "request" => resolve_request(member),
        "principal" => resolve_principal(member, declared),
        name => resolve_variable(name, declared),
    }
}

/// `%request`, or one of its fields.
fn resolve_request<'p>(field: Option<&str>) -> Result<Resolved<'p>, String> {
    match field {
        Some(field) if !REQUEST_FIELDS.contains(&field) => {
            Err(format!("%request has no field '{field}'"))
        }
        _ => Ok(Resolved::Request),
    }
}

/// `%principal`, one of its built-in fields, or a principal-scope attribute read
/// through it.
fn resolve_principal<'p>(
    field: Option<&str>,
    declared: &Declared<'p>,
) -> Result<Resolved<'p>, String> {
    let Some(field) = field else {
        return Ok(Resolved::Principal);
    };
    if PRINCIPAL_FIELDS.contains(&field) {
        return Ok(Resolved::Principal);
    }
    match declared.get_key_value(field) {
        Some((id, Scope::Principal)) => Ok(Resolved::Attribute(id, Scope::Principal)),
        Some(_) => Err(format!(
            "'{field}' is a request-scope attribute, not a %principal attribute"
        )),
        None => Err(format!("unknown attribute '{field}'")),
    }
}

/// Any other `%name`: a declared attribute, the implicit `%target`, or a FHIR
/// environment variable such as `%sct`.
fn resolve_variable<'p>(name: &str, declared: &Declared<'p>) -> Result<Resolved<'p>, String> {
    if let Some((id, scope)) = declared.get_key_value(name) {
        return Ok(Resolved::Attribute(id, *scope));
    }
    if name == TARGET {
        return Ok(Resolved::Attribute(TARGET, Scope::Request));
    }
    if fhir_environment_variable(name).is_some() {
        return Ok(Resolved::Environment);
    }
    Err(format!("unknown attribute '{name}'"))
}

/// Request-scope values exist only while a decision rule's condition runs, a constraint
/// substitutes principal values alone, and an attribute's operation depends on built-ins
/// alone, a request-scope attribute's also on other request-scope attributes (how far is
/// checked once every operation is read).
fn allowed(site: Site, resolved: Resolved<'_>) -> Result<(), String> {
    match (site, resolved) {
        (Site::Target, Resolved::Attribute(id, Scope::Request)) => Err(format!(
            "a rule target cannot use the request-scope attribute '{id}'"
        )),
        (Site::Data, Resolved::Attribute(id, Scope::Request)) => Err(format!(
            "a constraint cannot use the request-scope attribute '{id}'"
        )),
        (Site::Data, Resolved::Request) => {
            Err("a constraint can only substitute %principal values, not %request".to_string())
        }
        (Site::Operation(Scope::Request), Resolved::Attribute(_, Scope::Request)) => Ok(()),
        (Site::Operation(_), Resolved::Attribute(id, _)) => Err(format!(
            "an attribute cannot depend on the attribute '{id}'"
        )),
        (Site::Operation(Scope::Principal), Resolved::Request) => {
            Err("a principal-scope attribute cannot use %request".to_string())
        }
        _ => Ok(()),
    }
}

const fn site_name(site: Site) -> &'static str {
    match site {
        Site::Target => "target",
        Site::Condition => "condition",
        Site::Data => "data",
        Site::Operation(_) => "operation",
    }
}

/// How an x-fhir-query is written: search parameters, or the resource a read
/// names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Search,
    /// A read in this release, which its target's type is one of.
    Read(FHIRRelease),
}

/// The `%name` and `%name.member` references of the `{{ }}` expressions in the
/// x-fhir-query `query`: a constraint's search, or an attribute operation's
/// parameters, which for a read name the resource to read.
///
/// Text outside `{{ }}` is literal, so a `%name` there would be taken as
/// written rather than substituted; it is refused instead.
fn query_references(
    query: &str,
    element: &str,
    form: Form,
) -> Result<Vec<ExternalConstant>, OperationOutcomeError> {
    if let Some(name) = literal_text(query).find_map(variable_in) {
        return Err(invalid(
            element,
            &format!(
                "'%{name}' is outside '{{{{ }}}}' in '{query}', so it would be taken as written; \
                 write '{{{{%{name}}}}}' to substitute it"
            ),
        ));
    }
    let expressions: Vec<String> = match form {
        Form::Search => SearchTemplate::parse(query)
            .map(|template| template.expressions().map(str::to_string).collect()),
        Form::Read(release) => ReadTemplate::parse(release, query)
            .map(|template| template.expressions().map(str::to_string).collect()),
    }
    .map_err(|error| invalid(element, &format!("invalid x-fhir-query '{query}': {error}")))?;

    let mut references = Vec::new();
    for expression in &expressions {
        references.extend(external_constants(expression).map_err(|error| {
            invalid(
                element,
                &format!("invalid FHIRPath '{expression}' in '{query}': {error}"),
            )
        })?);
    }
    Ok(references)
}

/// The text of `query` outside its `{{ }}` expressions. Unbalanced braces are
/// left to parsing to report.
fn literal_text(query: &str) -> impl Iterator<Item = &str> {
    query.split("{{").enumerate().map(|(index, piece)| {
        if index == 0 {
            piece
        } else {
            piece.split_once("}}").map_or("", |(_, after)| after)
        }
    })
}

/// The first variable `text` names as `%name`, with its members. A `%` not
/// followed by a letter or `_`, as in `%25`, is not one.
fn variable_in(text: &str) -> Option<&str> {
    text.match_indices('%').find_map(|(at, _)| {
        let rest = &text[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('.');
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            .then_some(name)
    })
}

fn manifest_entry(rule: &str, attributes: &[Attribute<'_>]) -> AccessPolicyV3Manifest {
    AccessPolicyV3Manifest {
        rule: Box::new(FHIRString {
            value: Some(rule.to_string()),
            ..Default::default()
        }),
        attribute: attributes
            .iter()
            .map(|(id, scope)| AccessPolicyV3ManifestAttribute {
                attributeId: Box::new(FHIRId {
                    value: Some((*id).to_string()),
                    ..Default::default()
                }),
                scope: match scope {
                    Scope::Principal => Accesspolicyv3attributescope::principal(),
                    Scope::Request => Accesspolicyv3attributescope::request(),
                },
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::{
        r4::generated::{
            resources::{
                AccessPolicyV3Attribute, AccessPolicyV3AttributeOperation, AccessPolicyV3RuleData,
            },
            types::FHIRCode,
        },
        terminology::{
            AccessPolicyAttributeOperationTypes, Accesspolicyv3combining, Accesspolicyv3rulekind,
            Accesspolicyv3ruletype,
        },
    };

    fn string(value: &str) -> Box<FHIRString> {
        Box::new(FHIRString {
            value: Some(value.to_string()),
            ..Default::default()
        })
    }

    fn code(value: &str) -> Box<FHIRCode> {
        Box::new(FHIRCode {
            value: Some(value.to_string()),
            ..Default::default()
        })
    }

    /// A principal-scope attribute holding the caller's care teams, found with
    /// `parameters`, and a constraint on Observations for each of `searches`.
    fn care_team_policy(parameters: &str, searches: &[&str]) -> AccessPolicyV3 {
        AccessPolicyV3 {
            combining: Accesspolicyv3combining::deny_overrides(),
            attribute: Some(vec![AccessPolicyV3Attribute {
                attributeId: Box::new(FHIRId {
                    value: Some("careTeams".to_string()),
                    ..Default::default()
                }),
                scope: Accesspolicyv3attributescope::principal(),
                operation: Some(AccessPolicyV3AttributeOperation {
                    type_: AccessPolicyAttributeOperationTypes::search_type(),
                    resourceType: Some(code("CareTeam")),
                    parameters: Some(string(parameters)),
                }),
            }]),
            rule: Some(vec![AccessPolicyV3Rule {
                kind: Accesspolicyv3rulekind::constraint(),
                type_: Accesspolicyv3ruletype::permit(),
                data: Some(
                    searches
                        .iter()
                        .map(|search| AccessPolicyV3RuleData {
                            resourceType: code("Observation"),
                            search: string(search),
                        })
                        .collect(),
                ),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    const CARE_TEAMS: &str = "participant={{%principal.practitioner}}&status=active";

    /// Why `policy` is refused.
    fn refusal(policy: &AccessPolicyV3) -> String {
        let error = manifest(FHIRRelease::R4, policy).unwrap_err();
        error.outcome().issue[0]
            .diagnostics
            .as_ref()
            .and_then(|d| d.value.clone())
            .unwrap_or_default()
    }

    #[test]
    fn a_constraint_reads_principal_attributes_in_expressions() {
        let policy = care_team_policy(
            CARE_TEAMS,
            &[
                "patient={{%principal.careTeams.subject.reference}}",
                "subject=Patient/{{%principal.careTeams.subject.getReferenceKey(Patient)}}&status=final",
            ],
        );

        let manifest = manifest(FHIRRelease::R4, &policy).unwrap();

        assert_eq!(manifest.len(), 1);
        assert_eq!(manifest[0].rule.value.as_deref(), Some("rule[0]"));
        let attributes: Vec<_> = manifest[0]
            .attribute
            .iter()
            .map(|attribute| {
                (
                    attribute.attributeId.value.as_deref(),
                    attribute.scope.as_str(),
                )
            })
            .collect();
        assert_eq!(attributes, [(Some("careTeams"), Some("principal"))]);
    }

    #[test]
    fn a_percent_in_text_is_literal() {
        let policy = care_team_policy(CARE_TEAMS, &["code:text=100%25"]);
        assert!(manifest(FHIRRelease::R4, &policy).unwrap().is_empty());
    }

    #[test]
    fn a_reference_outside_an_expression_is_refused() {
        let policy = care_team_policy(CARE_TEAMS, &["patient=%principal.careTeams"]);
        assert_eq!(
            refusal(&policy),
            "AccessPolicyV3.rule[0].data[0].search: '%principal.careTeams' is outside '{{ }}' in \
             'patient=%principal.careTeams', so it would be taken as written; write \
             '{{%principal.careTeams}}' to substitute it."
        );

        let policy = care_team_policy("participant=%principal.practitioner", &[]);
        assert!(refusal(&policy).starts_with("AccessPolicyV3.attribute[0].operation.parameters: "));
    }

    #[test]
    fn a_malformed_query_is_refused() {
        let policy = care_team_policy(CARE_TEAMS, &["patient={{%principal.careTeams"]);
        assert_eq!(
            refusal(&policy),
            "AccessPolicyV3.rule[0].data[0].search: invalid x-fhir-query \
             'patient={{%principal.careTeams': a '{{' is not closed by '}}'."
        );

        let policy = care_team_policy(CARE_TEAMS, &["patient={{%principal.careTeams.where(}}"]);
        assert!(refusal(&policy).contains("invalid FHIRPath '%principal.careTeams.where('"));
    }

    #[test]
    fn an_expression_is_checked_like_a_condition() {
        // A principal-scope attribute is looked up before any request.
        let policy = care_team_policy("_id={{%request.id}}", &[]);
        assert!(refusal(&policy).contains("a principal-scope attribute cannot use %request"));

        let policy = care_team_policy(CARE_TEAMS, &["patient={{%principal.unknown}}"]);
        assert!(refusal(&policy).contains("unknown attribute 'unknown'"));

        let policy = care_team_policy(CARE_TEAMS, &["_id={{%request.id}}"]);
        assert!(
            refusal(&policy)
                .contains("a constraint can only substitute %principal values, not %request")
        );
    }

    /// The care-team policy with its attribute a read of `target`.
    fn read_policy(resource_type: Option<&str>, target: &str) -> AccessPolicyV3 {
        let mut policy = care_team_policy(CARE_TEAMS, &[]);
        let attributes = policy.attribute.as_mut().unwrap();
        let operation = attributes[0].operation.as_mut().unwrap();
        operation.type_ = AccessPolicyAttributeOperationTypes::read();
        operation.resourceType = resource_type.map(code);
        operation.parameters = Some(string(target));
        policy
    }

    #[test]
    fn a_read_names_its_resource_in_x_fhir_query() {
        for (resource_type, target) in [
            (Some("Practitioner"), "{{%principal.practitioner}}"),
            (Some("Practitioner"), "Practitioner/{{%principal.user}}"),
            (Some("Practitioner"), "{{%principal.user}}"),
            (None, "Patient/example"),
        ] {
            assert!(
                manifest(FHIRRelease::R4, &read_policy(resource_type, target)).is_ok(),
                "{target}"
            );
        }
    }

    #[test]
    fn a_read_target_is_type_and_id() {
        let policy = read_policy(Some("CareTeam"), "participant={{%principal.practitioner}}");
        assert_eq!(
            refusal(&policy),
            "AccessPolicyV3.attribute[0].operation.parameters: invalid x-fhir-query \
             'participant={{%principal.practitioner}}': a read names Type/id or an id, not \
             'participant={{%principal.practitioner}}'."
        );

        let policy = read_policy(Some("Practitioner"), "Patient/{{%principal.user}}");
        assert_eq!(
            refusal(&policy),
            "AccessPolicyV3.attribute[0].operation.parameters: the read names a Patient, not \
             the operation's resourceType Practitioner."
        );

        let policy = read_policy(Some("Practitioner"), "%principal.practitioner");
        assert!(
            refusal(&policy).ends_with("write '{{%principal.practitioner}}' to substitute it.")
        );

        let policy = read_policy(Some("Practitioner"), "{{%request.id}}");
        assert!(refusal(&policy).contains("a principal-scope attribute cannot use %request"));
    }

    /// A request-scope attribute `id` whose `type_` operation on `resource_type` has
    /// `parameters`.
    fn request_attribute(
        id: &str,
        type_: &str,
        resource_type: &str,
        parameters: &str,
    ) -> AccessPolicyV3Attribute {
        AccessPolicyV3Attribute {
            attributeId: Box::new(FHIRId {
                value: Some(id.to_string()),
                ..Default::default()
            }),
            scope: Accesspolicyv3attributescope::request(),
            operation: Some(AccessPolicyV3AttributeOperation {
                type_: if type_ == "read" {
                    AccessPolicyAttributeOperationTypes::read()
                } else {
                    AccessPolicyAttributeOperationTypes::search_type()
                },
                resourceType: Some(code(resource_type)),
                parameters: Some(string(parameters)),
            }),
        }
    }

    /// A policy declaring `attributes` that permits a read when `condition` holds.
    fn read_condition_policy(
        attributes: Vec<AccessPolicyV3Attribute>,
        condition: &str,
    ) -> AccessPolicyV3 {
        use haste_fhir_model::r4::generated::resources::{
            AccessPolicyV3RuleCondition, AccessPolicyV3RuleTarget,
        };
        AccessPolicyV3 {
            combining: Accesspolicyv3combining::deny_overrides(),
            attribute: Some(attributes),
            rule: Some(vec![AccessPolicyV3Rule {
                kind: Accesspolicyv3rulekind::decision(),
                type_: Accesspolicyv3ruletype::permit(),
                target: Some(AccessPolicyV3RuleTarget {
                    expression: string("%request.type = 'read'"),
                }),
                condition: Some(AccessPolicyV3RuleCondition {
                    expression: string(condition),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    /// The ids of the attributes a manifest entry lists.
    fn listed(entry: &AccessPolicyV3Manifest) -> Vec<&str> {
        entry
            .attribute
            .iter()
            .filter_map(|attribute| attribute.attributeId.value.as_deref())
            .collect()
    }

    #[test]
    fn a_request_attribute_may_read_one_that_reads_none() {
        // The implicit %target, read through another attribute.
        let subject = request_attribute(
            "subject",
            "read",
            "Patient",
            "{{%target.subject.reference}}",
        );
        let policy = read_condition_policy(vec![subject], "%subject.active = true");
        let entries = manifest(FHIRRelease::R4, &policy).unwrap();
        assert_eq!(listed(&entries[0]), ["subject"]);

        // A declared attribute, read through another.
        let encounter = request_attribute(
            "encounter",
            "read",
            "Encounter",
            "{{%request.resource_type}}/{{%request.id}}",
        );
        let participants = request_attribute(
            "participants",
            "search-type",
            "Practitioner",
            "_id={{%encounter.participant.individual.getReferenceKey(Practitioner)}}",
        );
        let policy = read_condition_policy(vec![encounter, participants], "%participants.exists()");
        assert!(manifest(FHIRRelease::R4, &policy).is_ok());
    }

    #[test]
    fn a_request_attribute_reads_one_hop_at_most() {
        let subject = request_attribute(
            "subject",
            "read",
            "Patient",
            "{{%target.subject.reference}}",
        );
        let linked = request_attribute(
            "linked",
            "read",
            "Patient",
            "{{%subject.link.other.reference}}",
        );
        let policy = read_condition_policy(vec![subject, linked], "%linked.exists()");
        let refused = refusal(&policy);
        assert!(refused.contains("one hop is the limit"), "{refused}");

        let itself = request_attribute("self", "read", "Patient", "Patient/{{%self.id}}");
        let policy = read_condition_policy(vec![itself], "%self.exists()");
        let refused = refusal(&policy);
        assert!(refused.contains("cannot depend on itself"), "{refused}");
    }

    #[test]
    fn a_principal_attribute_reads_no_other_attribute() {
        let policy = care_team_policy("participant={{%target.id}}", &[]);
        let refused = refusal(&policy);
        assert!(
            refused.contains("an attribute cannot depend on the attribute 'target'"),
            "{refused}"
        );
    }

    #[test]
    fn a_target_read_through_another_attribute_counts_toward_the_limit() {
        let mut attributes: Vec<_> = (0..3)
            .map(|index| {
                request_attribute(
                    &format!("a{index}"),
                    "read",
                    "Patient",
                    "Patient/{{%request.id}}",
                )
            })
            .collect();
        attributes.push(request_attribute(
            "subject",
            "read",
            "Patient",
            "{{%target.subject.reference}}",
        ));
        let policy = read_condition_policy(attributes, "%subject.exists()");
        let refused = refusal(&policy);
        assert!(refused.contains("5 request-scope attributes"), "{refused}");
    }
}
