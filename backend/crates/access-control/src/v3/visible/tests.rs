//! The visible set: per granting policy, deny constraints from every policy, gates,
//! substitution, failing closed, and normalization.

use super::{Branch, Visible, constrained_types, visible};
use crate::{
    request_reflection::RequestReflection,
    v3::{AttributeValues, Environment, Principal},
};
use haste_fhir_client::{
    request::{FHIRRequest, FHIRSearchTypeRequest, SearchRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_model::{
    shared::generated::resources::{
        AccessPolicyV3, AccessPolicyV3Rule, AccessPolicyV3RuleData, AccessPolicyV3RuleTarget,
    },
    terminology::{Accesspolicyv3combining, Accesspolicyv3rulekind, Accesspolicyv3ruletype},
    types::{FHIRCode, FHIRString},
};

fn type_of(type_: &str) -> haste_fhir_model::terminology::BoundCode<Accesspolicyv3ruletype> {
    if type_ == "permit" {
        Accesspolicyv3ruletype::permit()
    } else {
        Accesspolicyv3ruletype::deny()
    }
}

fn target(expression: &str) -> Option<AccessPolicyV3RuleTarget> {
    Some(AccessPolicyV3RuleTarget {
        expression: Box::new(FHIRString::from(expression.to_string())),
    })
}

/// A constraint rule of `type_` on `resource_type`'s rows matching `search`.
fn constraint(type_: &str, resource_type: &str, search: &str) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        kind: Accesspolicyv3rulekind::constraint(),
        type_: type_of(type_),
        data: Some(vec![AccessPolicyV3RuleData {
            resourceType: Box::new(FHIRCode::from(resource_type.to_string())),
            search: Box::new(FHIRString::from(search.to_string())),
        }]),
        ..Default::default()
    }
}

fn targeted(mut rule: AccessPolicyV3Rule, expression: &str) -> AccessPolicyV3Rule {
    rule.target = target(expression);
    rule
}

/// A decision rule of `type_` whose target is `expression`, holding `nested`.
fn decision(type_: &str, expression: &str, nested: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        kind: Accesspolicyv3rulekind::decision(),
        type_: type_of(type_),
        target: target(expression),
        rule: (!nested.is_empty()).then_some(nested),
        ..Default::default()
    }
}

fn policy(id: &str, rules: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3 {
    AccessPolicyV3 {
        id: Some(id.to_string()),
        combining: Accesspolicyv3combining::deny_overrides(),
        rule: Some(rules),
        ..Default::default()
    }
}

fn search(resource_type: AnyResourceType) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Search(SearchRequest::Type(
        FHIRSearchTypeRequest {
            resource_type,
            parameters: ParsedParameters::try_from("status=final").unwrap(),
        },
    )))
}

/// Each side's branches as `key=values` strings.
fn read(visible: &Visible) -> (Option<Vec<Vec<String>>>, Vec<Vec<String>>) {
    let branches = |branches: &[Branch]| {
        branches
            .iter()
            .map(|branch| {
                branch
                    .iter()
                    .map(|parameter| format!("{}={}", parameter.key(), parameter.value.join(",")))
                    .collect()
            })
            .collect()
    };
    (
        visible.permit.as_deref().map(branches),
        branches(&visible.deny),
    )
}

fn strings(branches: &[&[&str]]) -> Vec<Vec<String>> {
    branches
        .iter()
        .map(|branch| branch.iter().map(ToString::to_string).collect())
        .collect()
}

/// The visible Observations for user-1's search, `granting` naming the policies that
/// grant it by index.
async fn observations(policies: &[AccessPolicyV3], granting: &[usize]) -> Visible {
    let principal = Principal {
        user: "user-1".to_string(),
        ..Default::default()
    };
    let request = search(AnyResourceType::Observation);
    let request_attributes = AttributeValues::default();
    let environment = Environment {
        request: &request,
        principal: &principal,
        request_attributes: &request_attributes,
    };
    let granting: Vec<&AccessPolicyV3> = granting.iter().map(|index| &policies[*index]).collect();
    visible(
        &environment,
        policies.iter(),
        &granting,
        AnyResourceType::Observation,
    )
    .await
}

/// The issue's acceptance: A's rows and none of B's.
#[tokio::test]
async fn a_permit_on_one_patient_and_a_deny_on_another() {
    let policies = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            constraint("permit", "Observation", "patient=Patient/A"),
            constraint("deny", "Observation", "patient=Patient/B"),
        ],
    )];
    assert_eq!(
        read(&observations(&policies, &[0]).await),
        (
            Some(strings(&[&["patient=Patient/A"]])),
            strings(&[&["patient=Patient/B"]])
        )
    );
}

#[tokio::test]
async fn a_granting_policy_without_constraints_makes_every_row_visible() {
    let policies = [
        policy(
            "narrow",
            vec![
                decision("permit", "true", vec![]),
                constraint("permit", "Observation", "patient=Patient/A"),
            ],
        ),
        policy("broad", vec![decision("permit", "true", vec![])]),
    ];
    // Alone, the narrow policy narrows.
    assert_eq!(
        read(&observations(&policies, &[0]).await),
        (Some(strings(&[&["patient=Patient/A"]])), vec![])
    );
    // Beside one that grants every row, it hides none of them.
    assert!(observations(&policies, &[0, 1]).await.is_everything());
}

/// A guardrail with no decision rule grants nothing, and its deny applies to what the
/// others grant.
#[tokio::test]
async fn a_deny_applies_from_a_policy_that_grants_nothing() {
    let policies = [
        policy("broad", vec![decision("permit", "true", vec![])]),
        policy(
            "guardrail",
            vec![
                constraint("permit", "Observation", "patient=Patient/Z"),
                constraint("deny", "Observation", "_security=R"),
            ],
        ),
    ];
    assert_eq!(
        read(&observations(&policies, &[0]).await),
        (None, strings(&[&["_security=R"]]))
    );
}

#[tokio::test]
async fn gates_decide_which_constraints_apply() {
    let policies = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            // Its parent's target does not hold.
            decision(
                "permit",
                "%request.resource_type = 'Patient'",
                vec![constraint("deny", "Observation", "patient=Patient/A")],
            ),
            // Its own target holds.
            targeted(
                constraint("deny", "Observation", "patient=Patient/B"),
                "%request.type = 'search'",
            ),
            // Its own target does not.
            targeted(
                constraint("permit", "Observation", "patient=Patient/C"),
                "%request.type = 'read'",
            ),
            // Another type.
            constraint("permit", "Patient", "_id=D"),
        ],
    )];
    assert_eq!(
        read(&observations(&policies, &[0]).await),
        (None, strings(&[&["patient=Patient/B"]]))
    );
}

#[tokio::test]
async fn a_constraint_reads_the_principals_values() {
    let policies = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            constraint(
                "permit",
                "Observation",
                "performer=Practitioner/{{%principal.user}}",
            ),
            // No practitioner: the parameter has no value and matches nothing.
            constraint(
                "permit",
                "Observation",
                "performer={{%principal.practitioner}}",
            ),
        ],
    )];
    assert_eq!(
        read(&observations(&policies, &[0]).await),
        (Some(strings(&[&["performer=Practitioner/user-1"]])), vec![])
    );
}

#[tokio::test]
async fn what_cannot_be_read_hides_rows() {
    // A target that fails: the permit narrows and reaches nothing.
    let unknown_permit = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            targeted(
                constraint("permit", "Observation", "patient=Patient/A"),
                "(%request.type | %request.level).single() = 'search'",
            ),
        ],
    )];
    assert!(observations(&unknown_permit, &[0]).await.is_nothing());

    // A deny whose target fails applies.
    let unknown_deny = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            targeted(
                constraint("deny", "Observation", "patient=Patient/B"),
                "(%request.type | %request.level).single() = 'search'",
            ),
        ],
    )];
    assert_eq!(
        read(&observations(&unknown_deny, &[0]).await),
        (None, strings(&[&["patient=Patient/B"]]))
    );

    // A deny whose search reads an attribute without a value hides every row.
    let unread_deny = [policy(
        "p",
        vec![
            decision("permit", "true", vec![]),
            constraint("deny", "Observation", "patient={{%principal.missing}}"),
        ],
    )];
    assert!(observations(&unread_deny, &[0]).await.is_nothing());
}

/// R5 added `DeviceAssociation`: a constraint on it narrows nothing in an R4 project,
/// which has no such rows.
#[test]
fn the_constrained_types_are_types_of_the_release() {
    let policy = policy(
        "p",
        vec![
            constraint("permit", "Observation", "status=final"),
            constraint("permit", "DeviceAssociation", "status=active"),
            constraint("deny", "Observation", "status=cancelled"),
        ],
    );
    assert_eq!(
        constrained_types(FHIRRelease::R4, [&policy]),
        [AnyResourceType::Observation]
    );
    assert_eq!(
        constrained_types(FHIRRelease::R5, [&policy]),
        [
            AnyResourceType::Observation,
            AnyResourceType::DeviceAssociation
        ]
    );
}

#[test]
fn the_predicate_is_normalized() {
    let branch = |search: &str| -> Branch {
        ParsedParameters::try_from(search)
            .unwrap()
            .owned_parameters()
            .into_iter()
            .map(|parameter| match parameter {
                haste_fhir_client::url::ParsedParameter::Resource(parameter)
                | haste_fhir_client::url::ParsedParameter::Result(parameter) => parameter,
            })
            .collect()
    };

    let visible = Visible::new(
        Some(vec![
            branch("patient=Patient/B,Patient/A&patient=Patient/A,Patient/B,Patient/C"),
            // Within the first.
            branch("patient=Patient/A&status=final"),
            // Within the deny.
            branch("code=x&subject=Patient/C"),
            branch("code=y"),
        ]),
        vec![branch("subject=Patient/C"), branch("subject=Patient/C")],
    );
    assert_eq!(
        read(&visible),
        (
            Some(strings(&[&["patient=Patient/A,Patient/B"], &["code=y"]])),
            strings(&[&["subject=Patient/C"]])
        )
    );

    // A permit branch with no parameters reaches every row; a deny one hides them all.
    assert!(Visible::new(Some(vec![branch("code=y"), vec![]]), vec![]).is_everything());
    assert!(Visible::new(None, vec![vec![]]).is_nothing());
    // A `:not` parameter's values are not alternatives.
    let not = Visible::new(
        Some(vec![branch("code:not=a"), branch("code:not=a,b")]),
        vec![],
    );
    assert_eq!(not.permit.as_ref().map(Vec::len), Some(2));
}

/// The Observations user-1's `request` may return, under the policy alone and granted
/// by it.
async fn observations_brought_along(
    policy: &AccessPolicyV3,
    request: &RequestReflection,
) -> Visible {
    let principal = Principal {
        user: "user-1".to_string(),
        ..Default::default()
    };
    let request_attributes = AttributeValues::default();
    let environment = Environment {
        request,
        principal: &principal,
        request_attributes: &request_attributes,
    };
    visible(
        &environment,
        [policy],
        &[policy],
        AnyResourceType::Observation,
    )
    .await
}

/// Regression test: a constraint under a rule for requests on its own type was not
/// reached by a search of another type, whose includes then got every row.
#[tokio::test]
async fn a_constraint_under_a_rule_for_its_type_holds_what_another_search_includes() {
    let nested = policy(
        "nested",
        vec![
            decision("permit", "%request.resource_type = 'Patient'", vec![]),
            decision(
                "permit",
                "%request.resource_type = 'Observation'",
                vec![
                    decision("permit", "true", vec![]),
                    constraint("permit", "Observation", "patient=Patient/A"),
                    constraint("deny", "Observation", "_tag=hidden"),
                ],
            ),
        ],
    );
    let narrowed = (
        Some(strings(&[&["patient=Patient/A"]])),
        strings(&[&["_tag=hidden"]]),
    );

    // A search of Observations, and a search of Patients that includes them.
    for searched in [AnyResourceType::Observation, AnyResourceType::Patient] {
        let rows = observations_brought_along(&nested, &search(searched)).await;
        assert_eq!(read(&rows), narrowed, "{}", searched.as_ref());
    }
}

#[tokio::test]
async fn a_constraint_for_the_request_itself_still_holds_what_it_includes() {
    // Written for searches of Patients: it holds the Observations they include, and
    // says nothing of a search of Observations.
    let for_patients = policy(
        "for-patients",
        vec![
            decision("permit", "true", vec![]),
            targeted(
                constraint("permit", "Observation", "patient=Patient/A"),
                "%request.resource_type = 'Patient'",
            ),
        ],
    );
    let included =
        observations_brought_along(&for_patients, &search(AnyResourceType::Patient)).await;
    assert_eq!(
        read(&included),
        (Some(strings(&[&["patient=Patient/A"]])), vec![])
    );
    let searched =
        observations_brought_along(&for_patients, &search(AnyResourceType::Observation)).await;
    assert!(searched.is_everything());

    // With one written for each, an include gets the rows of both.
    let both = policy(
        "both",
        vec![
            decision("permit", "true", vec![]),
            targeted(
                constraint("permit", "Observation", "patient=Patient/A"),
                "%request.resource_type = 'Patient'",
            ),
            targeted(
                constraint("permit", "Observation", "patient=Patient/B"),
                "%request.resource_type = 'Observation'",
            ),
        ],
    );
    let included = observations_brought_along(&both, &search(AnyResourceType::Patient)).await;
    assert_eq!(
        read(&included),
        (
            Some(strings(&[&["patient=Patient/A"], &["patient=Patient/B"]])),
            vec![]
        )
    );
}

#[test]
fn a_request_stands_for_a_search_of_the_other_types_it_returns() {
    use haste_reflect::MetaValue;

    let patients = search(AnyResourceType::Patient);
    assert!(patients.search_of(AnyResourceType::Patient).is_none());

    let observations = patients.search_of(AnyResourceType::Observation).unwrap();
    let field = |name: &str| {
        observations
            .get_field(name)
            .and_then(|value| value.as_any().downcast_ref::<String>().cloned())
    };
    assert_eq!(field("type").as_deref(), Some("search"));
    assert_eq!(field("level").as_deref(), Some("type"));
    assert_eq!(field("resource_type").as_deref(), Some("Observation"));
    assert_eq!(
        field("channel"),
        patients
            .get_field("channel")
            .and_then(|value| value.as_any().downcast_ref::<String>().cloned())
    );
}
