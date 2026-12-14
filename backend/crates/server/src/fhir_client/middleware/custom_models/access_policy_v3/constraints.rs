//! Save-time check of a policy's constraint rules: the search backend must be able to
//! apply every `data` entry from its indexes, so a constraint is never dropped, or
//! applied after the query, once it narrows a search.
//!
//! A `data` entry is a resource type and a search, written as x-fhir-query, that a
//! resource of the type must match. The backend the server runs plans the entry the way
//! a search of its type would add it, in the policy's project, with a stand-in for each
//! expression's value ([`STAND_IN`]). That checks its literal text exactly, and each
//! expression's place for a value of the parameter's type. Backends differ in what they
//! search, so a constraint one accepts another may refuse.
//!
//! Refused, naming the entry:
//!
//! - a type that is not a resource type;
//! - a parameter that shapes a result rather than narrowing it (`_count`, `_sort`,
//!   `_include` and the like);
//! - a parameter unknown for the type;
//! - a parameter with no expression, which nothing is indexed for;
//! - a modifier, value or chain the backend does not search.
//!
//! `%request` and request-scope attributes are refused before this, with the policy's
//! other references.

use super::invalid;
use haste_fhir_client::url::{Parameter, ParsedParameter};
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::r4::generated::resources::{
    AccessPolicyV3, AccessPolicyV3Rule, AccessPolicyV3RuleData,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{AllOf, AnyOf, SearchEngine};
use haste_jwt::{ProjectId, TenantId};
use haste_repository::types::SupportedFHIRVersions;
use haste_x_fhir_query::SearchTemplate;
use std::collections::HashMap;

/// What stands for an expression's value when a search is planned. It reads as a value
/// of every search parameter type: a string, a token's code, a uri, a reference's id, a
/// date (a year), a number and a quantity.
const STAND_IN: &str = "2000";

/// Where a constraint is checked: the search backend that will apply it, and the
/// project whose search parameters it may name.
pub(super) struct Planner<'a, Search> {
    pub(super) search: &'a Search,
    /// The FHIR version of the project the policy is in.
    pub(super) fhir_version: &'a SupportedFHIRVersions,
    pub(super) tenant: &'a TenantId,
    pub(super) project: &'a ProjectId,
}

/// Refuses `policy` when a `data` entry of its rules is not a search `planner`'s
/// backend can index. The error names the entry.
pub(super) async fn check<Search: SearchEngine>(
    planner: &Planner<'_, Search>,
    policy: &AccessPolicyV3,
) -> Result<(), OperationOutcomeError> {
    let rules = policy.rule.as_deref().unwrap_or_default();
    for (path, data) in entries(rules, "AccessPolicyV3") {
        check_entry(planner, &path, data).await?;
    }
    Ok(())
}

/// The `data` entries of `rules` and of the rules nested in them, in document order,
/// each with its path. Only constraint rules have any: a decision rule that carries
/// data is refused before this.
fn entries<'p>(
    rules: &'p [AccessPolicyV3Rule],
    parent: &str,
) -> Vec<(String, &'p AccessPolicyV3RuleData)> {
    rules
        .iter()
        .enumerate()
        .flat_map(|(index, rule)| {
            let path = format!("{parent}.rule[{index}]");
            let own = rule
                .data
                .iter()
                .flatten()
                .enumerate()
                .map(|(index, data)| (format!("{path}.data[{index}]"), data))
                .collect::<Vec<_>>();
            let nested = entries(rule.rule.as_deref().unwrap_or_default(), &path);
            own.into_iter().chain(nested)
        })
        .collect()
}

/// Refuses the `data` entry at `path` unless `planner`'s backend can index its search on
/// its resource type.
async fn check_entry<Search: SearchEngine>(
    planner: &Planner<'_, Search>,
    path: &str,
    data: &AccessPolicyV3RuleData,
) -> Result<(), OperationOutcomeError> {
    let code = data.resourceType.value.as_deref().unwrap_or_default();
    let resource_type =
        AnyResourceType::parse(planner.fhir_version.release(), code).map_err(|_| {
            invalid(
                &format!("{path}.resourceType"),
                &format!("'{code}' is not a resource type"),
            )
        })?;

    let search = data.search.value.as_deref().unwrap_or_default();
    let refuse = |message: &str| invalid(&format!("{path}.search"), message);
    let parameters = representative(search).map_err(|message| refuse(&message))?;
    planner
        .search
        .check_filter(
            planner.fhir_version,
            planner.tenant,
            planner.project,
            &resource_type,
            &AnyOf(vec![AllOf(parameters)]),
        )
        .await
        .map_err(|error| {
            refuse(&format!(
                "'{search}' is not a search the planner can index on {}: {}",
                resource_type.as_ref(),
                diagnostics(&error)
            ))
        })
}

/// `search`'s parameters with [`STAND_IN`] in place of every expression's value: what
/// the backend gets for the search whoever the principal is, the values aside. An
/// error says why the search gives no such parameters: it is not x-fhir-query, or one
/// of its parameters shapes a result.
fn representative(search: &str) -> Result<Vec<Parameter>, String> {
    let template = SearchTemplate::parse(search)
        .map_err(|error| format!("invalid x-fhir-query '{search}': {error}"))?;
    let stand_ins: HashMap<&str, Vec<&str>> = template
        .expressions()
        .map(|expression| (expression, vec![STAND_IN]))
        .collect();
    template
        .fill(&stand_ins)
        .map_err(|error| diagnostics(&error))?
        .ok_or_else(|| format!("a parameter of '{search}' has no value"))?
        .owned_parameters()
        .into_iter()
        .map(|parameter| match parameter {
            ParsedParameter::Resource(parameter) => Ok(parameter),
            ParsedParameter::Result(parameter) => Err(format!(
                "'{}' shapes a result rather than narrowing which resources match, so a \
                 constraint cannot use it",
                parameter.name
            )),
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

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::{
        r4::generated::types::{FHIRCode, FHIRString},
        terminology::{Accesspolicyv3rulekind, Accesspolicyv3ruletype},
    };
    use haste_fhir_search::{
        memory::{R4_SEARCH_PARAMETERS_INDEX, SearchParametersIndex, search::MemorySearch},
        pg_search::PgSearchEngine,
    };
    use haste_fhirpath::FPEngine;
    use sqlx::postgres::PgPoolOptions;
    use std::sync::Arc;

    /// The `PostgreSQL` backend over the system's own search parameters. Its pool never
    /// connects: checking a filter plans it and runs nothing.
    fn postgres() -> PgSearchEngine<SearchParametersIndex> {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unused@localhost/unused")
            .expect("a lazy pool");
        PgSearchEngine::new(
            R4_SEARCH_PARAMETERS_INDEX.clone(),
            Arc::new(FPEngine::new()),
            pool,
        )
    }

    /// `policy` checked on `search`.
    async fn check_on<Search: SearchEngine>(
        search: &Search,
        policy: &AccessPolicyV3,
    ) -> Result<(), OperationOutcomeError> {
        let planner = Planner {
            fhir_version: &SupportedFHIRVersions::R4,
            search,
            tenant: &TenantId::System,
            project: &ProjectId::System,
        };
        check(&planner, policy).await
    }

    /// A constraint rule with one `data` entry per (resource type, search).
    fn constraint(entries: &[(&str, &str)]) -> AccessPolicyV3Rule {
        AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::constraint(),
            type_: Accesspolicyv3ruletype::permit(),
            data: Some(
                entries
                    .iter()
                    .map(|(resource_type, search)| AccessPolicyV3RuleData {
                        resourceType: Box::new(FHIRCode::from((*resource_type).to_string())),
                        search: Box::new(FHIRString::from((*search).to_string())),
                    })
                    .collect(),
            ),
            ..Default::default()
        }
    }

    fn policy(rules: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3 {
        AccessPolicyV3 {
            rule: Some(rules),
            ..Default::default()
        }
    }

    /// Why `PostgreSQL` refuses a constraint of `search` on `resource_type`.
    async fn refusal(resource_type: &str, search: &str) -> String {
        check_on(
            &postgres(),
            &policy(vec![constraint(&[(resource_type, search)])]),
        )
        .await
        .expect_err(search)
        .to_string()
    }

    #[tokio::test]
    async fn the_issue_examples_are_accepted() {
        let examples = policy(vec![constraint(&[
            (
                "Observation",
                "patient:Patient.organization=Organization/{{%principal.orgs.id}}\
                 &_security:not=R",
            ),
            ("Encounter", "participant={{%principal.practitioner}}"),
            (
                "Patient",
                "_id={{%principal.patientGroups.member.entity.getReferenceKey(Patient)}}",
            ),
            ("Patient", "_list={{%principal.lists.id}}"),
            (
                "Observation",
                "date=ge{{%principal.since}}&code={{%loinc}}|1234-5",
            ),
        ])]);
        check_on(&postgres(), &examples).await.unwrap();
    }

    #[tokio::test]
    async fn the_backend_that_runs_decides() {
        // A chain needs a query to follow it, which the in-memory backend has not.
        let chained = policy(vec![constraint(&[(
            "Observation",
            "patient:Patient.organization=Organization/{{%principal.orgs.id}}",
        )])]);
        check_on(&postgres(), &chained).await.unwrap();
        let message = check_on(&MemorySearch::new([]), &chained)
            .await
            .unwrap_err()
            .to_string();
        assert!(message.contains("the planner can index"), "{message}");

        let plain = policy(vec![constraint(&[("Patient", "active=true")])]);
        check_on(&MemorySearch::new([]), &plain).await.unwrap();
    }

    #[test]
    fn a_search_is_planned_with_a_stand_in_for_each_expression() {
        let parameters = representative(
            "patient:Patient.organization=Organization/{{%principal.orgs.id}}&_security:not=R",
        )
        .unwrap();
        let planned: Vec<_> = parameters
            .iter()
            .map(|parameter| (parameter.key(), parameter.values().into_owned()))
            .collect();
        assert_eq!(
            planned,
            [
                (
                    "patient:Patient.organization".to_string(),
                    vec!["Organization/2000".to_string()]
                ),
                ("_security:not".to_string(), vec!["R".to_string()]),
            ]
        );
    }

    #[tokio::test]
    async fn a_nested_rule_is_checked_and_its_entry_named_by_path() {
        let parent = AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::decision(),
            type_: Accesspolicyv3ruletype::permit(),
            rule: Some(vec![
                constraint(&[("Patient", "active=true")]),
                constraint(&[("Patient", "active=true"), ("Encounter", "nope=x")]),
            ]),
            ..Default::default()
        };
        let nested = policy(vec![constraint(&[("Patient", "active=true")]), parent]);
        let message = check_on(&postgres(), &nested)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("AccessPolicyV3.rule[1].rule[1].data[1].search"),
            "{message}"
        );
    }

    #[tokio::test]
    async fn a_parameter_unknown_for_the_type_is_refused() {
        let message = refusal("Encounter", "nope={{%principal.practitioner}}").await;
        assert!(
            message.contains("AccessPolicyV3.rule[0].data[0].search"),
            "{message}"
        );
        assert!(message.contains("'nope' not found"), "{message}");
        // Known, but on another type.
        assert!(
            refusal("Patient", "participant={{%principal.practitioner}}")
                .await
                .contains("'participant' not found")
        );
        // A chain's later link is checked on the type it reaches.
        assert!(
            refusal("Observation", "patient:Patient.nope=x")
                .await
                .contains("'nope' not found")
        );
    }

    #[tokio::test]
    async fn a_predicate_the_planner_cannot_index_is_refused() {
        for (resource_type, search, reason) in [
            ("Patient", "_text={{%principal.user}}", "nothing is indexed"),
            ("Observation", "code:in=http://example.org/vs", "modifier"),
            ("Observation", "code:below={{%loinc}}|1", "modifier"),
            ("Patient", "name:text={{%principal.user}}", "modifier"),
            (
                "Patient",
                "general-practitioner:identifier={{%principal.user}}",
                "modifier",
            ),
            ("Patient", "name.family=x", "cannot be chained"),
            (
                "Observation",
                "subject:Patient.organization.partof.partof.name=x",
                "at most 3",
            ),
            ("Location", "near=1|2|3|km", "Unsupported parameter"),
            ("Patient", "_list=$current-allergies", "not supported"),
        ] {
            let message = refusal(resource_type, search).await;
            assert!(message.contains("the planner can index"), "{message}");
            assert!(message.contains(reason), "{search}: {message}");
        }
    }

    #[tokio::test]
    async fn what_is_not_a_search_of_a_resource_type_is_refused() {
        assert!(
            refusal("Patient", "active=true&_count=10")
                .await
                .contains("'_count' shapes a result")
        );
        assert!(
            refusal("Nope", "active=true")
                .await
                .contains("rule[0].data[0].resourceType: 'Nope' is not a resource type")
        );
        assert!(
            refusal("Patient", "_id={{%principal.user")
                .await
                .contains("invalid x-fhir-query")
        );
    }
}
