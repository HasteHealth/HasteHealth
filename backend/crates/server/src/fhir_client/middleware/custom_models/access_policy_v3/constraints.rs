//! Save-time check of a policy's constraint rules: each `data` entry must compile and
//! the search planner must be able to index it, so a constraint is never dropped or
//! filtered after the query once it applies.
//!
//! An entry is planned the way a search of its type would add it, over the system's own
//! search parameters, with a stand-in for each expression's value
//! ([`v3::STAND_IN`]): its literal text is checked exactly, and each expression's place
//! for a value of the parameter's type. A parameter unknown for the type, one with no
//! expression (nothing is indexed for it), a modifier or chain the planner does not
//! search, or a parameter that shapes a result rather than narrowing it, is refused.
//! `%request` and request-scope attributes are refused before this, with the policy's
//! other references.

use super::invalid;
use haste_access_control::v3;
use haste_fhir_model::r4::generated::resources::AccessPolicyV3;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{AllOf, AnyOf, pg_search::plan_filter};

/// Refuses `policy` when one of its constraint rules does not compile or a `data` entry
/// is a search the planner cannot index. The error names the entry.
pub(super) async fn check(policy: &AccessPolicyV3) -> Result<(), OperationOutcomeError> {
    for constraint in v3::compile_constraints(policy)? {
        for (index, data) in constraint.data.iter().enumerate() {
            let path = format!("AccessPolicyV3.{}.data[{index}].search", constraint.rule);
            let parameters = data.representative()?;
            if let Err(error) =
                plan_filter(&data.resource_type, &AnyOf(vec![AllOf(parameters)])).await
            {
                return Err(invalid(
                    &path,
                    &format!(
                        "'{}' is not a search the planner can index on {}: {}",
                        data.search,
                        data.resource_type.as_ref(),
                        diagnostics(&error)
                    ),
                ));
            }
        }
    }
    Ok(())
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
    use haste_fhir_model::r4::generated::{
        resources::{AccessPolicyV3Rule, AccessPolicyV3RuleData},
        terminology::{Accesspolicyv3rulekind, Accesspolicyv3ruletype},
        types::{FHIRCode, FHIRString},
    };

    fn policy(entries: &[(&str, &str)]) -> AccessPolicyV3 {
        AccessPolicyV3 {
            rule: Some(vec![AccessPolicyV3Rule {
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
            }]),
            ..Default::default()
        }
    }

    async fn refusal(resource_type: &str, search: &str) -> String {
        check(&policy(&[(resource_type, search)]))
            .await
            .expect_err(search)
            .to_string()
    }

    #[tokio::test]
    async fn the_issue_examples_are_accepted() {
        check(&policy(&[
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
        ]))
        .await
        .unwrap();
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
    async fn a_result_parameter_or_unknown_type_is_refused() {
        assert!(
            refusal("Patient", "active=true&_count=10")
                .await
                .contains("'_count' shapes a result")
        );
        assert!(
            refusal("Nope", "active=true")
                .await
                .contains("'Nope' is not a resource type")
        );
    }
}
