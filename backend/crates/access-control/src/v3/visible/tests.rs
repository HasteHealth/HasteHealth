//! The visible set: per granting policy, deny constraints from every policy, gates,
//! substitution, failing closed, and normalization.

use super::{Branch, Visible, constrained_types, constrains, visible};
use crate::{
    request_reflection::RequestReflection,
    v3::{AttributeValues, Environment, Principal},
};
use haste_fhir_client::{
    request::{
        FHIRHistorySystemRequest, FHIRHistoryTypeRequest, FHIRInvokeInstanceRequest, FHIRRequest,
        FHIRSearchSystemRequest, FHIRSearchTypeRequest, HistoryRequest, InvocationRequest,
        Operation, SearchRequest,
    },
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Parameters};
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

/// A type is constrained when a constraint rule names it, at any depth, in any policy.
#[test]
fn a_type_is_constrained_when_a_constraint_rule_names_it() {
    let nested = policy(
        "nested",
        vec![decision(
            "permit",
            "true",
            vec![constraint("deny", "Observation", "status=cancelled")],
        )],
    );
    let plain = policy("plain", vec![decision("permit", "true", vec![])]);
    assert!(constrains([&plain, &nested], AnyResourceType::Observation));
    assert!(!constrains([&plain, &nested], AnyResourceType::Patient));
    assert!(!constrains([&plain], AnyResourceType::Observation));
    assert!(!constrains([], AnyResourceType::Observation));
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

/// A constraint under a rule for requests on its own type holds that type's rows for a
/// search of the type and for a search of another type that includes them.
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

const FOR_PATIENTS: &str = "%request.resource_type = 'Patient'";
const FOR_OBSERVATIONS: &str = "%request.resource_type = 'Observation'";

/// A request that names no type returns rows of many: it is held to the rules for each.
#[tokio::test]
async fn a_request_of_no_type_is_held_to_the_rules_for_each_type_it_returns() {
    let nested = policy(
        "nested",
        vec![
            decision("permit", "true", vec![]),
            decision(
                "permit",
                FOR_OBSERVATIONS,
                vec![constraint("permit", "Observation", "patient=Patient/A")],
            ),
        ],
    );
    let no_parameters = || ParsedParameters::new(vec![]);
    let across_types = FHIRRequest::Search(SearchRequest::System(FHIRSearchSystemRequest {
        parameters: no_parameters(),
    }));
    let every_history = FHIRRequest::History(HistoryRequest::System(FHIRHistorySystemRequest {
        parameters: no_parameters(),
    }));
    let everything =
        FHIRRequest::Invocation(InvocationRequest::Instance(FHIRInvokeInstanceRequest {
            operation: Operation::new("everything"),
            resource_type: AnyResourceType::Patient,
            id: "A".to_string(),
            parameters: Parameters::default(),
        }));

    for request in [across_types, every_history, everything] {
        let request = RequestReflection::from(request);
        let rows = observations_brought_along(&nested, &request).await;
        assert_eq!(
            read(&rows),
            (Some(strings(&[&["patient=Patient/A"]])), vec![]),
            "{request:?}"
        );
    }
}

/// A request for the type is read as itself alone: a history of Observations is not held
/// to what is written for searches of them.
#[tokio::test]
async fn a_request_for_the_type_stands_for_no_search_of_it() {
    let for_searches = policy(
        "for-searches",
        vec![
            decision("permit", "true", vec![]),
            targeted(
                constraint("permit", "Observation", "patient=Patient/A"),
                "%request.type = 'search'",
            ),
        ],
    );
    let history = RequestReflection::from(FHIRRequest::History(HistoryRequest::Type(
        FHIRHistoryTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        },
    )));
    assert!(
        observations_brought_along(&for_searches, &history)
            .await
            .is_everything()
    );
}

/// A rule applies to the request or to the search it stands for, each read whole: never
/// by one rule's target holding for the one and a nested rule's for the other.
#[tokio::test]
async fn a_rule_applies_to_the_request_or_to_the_search_and_not_to_a_mix_of_them() {
    let never = || constraint("deny", "Observation", "_tag=never");
    let mixed = policy(
        "mixed",
        vec![
            decision("permit", "true", vec![]),
            // No request is for both types, whichever is asked first.
            decision(
                "permit",
                FOR_PATIENTS,
                vec![decision("permit", FOR_OBSERVATIONS, vec![never()])],
            ),
            decision(
                "permit",
                FOR_OBSERVATIONS,
                vec![decision("permit", FOR_PATIENTS, vec![never()])],
            ),
            // Both are searches: each rule under this one is reached by one of them.
            decision(
                "permit",
                "%request.type = 'search'",
                vec![
                    decision(
                        "permit",
                        FOR_PATIENTS,
                        vec![constraint("deny", "Observation", "_tag=for-patients")],
                    ),
                    decision(
                        "permit",
                        FOR_OBSERVATIONS,
                        vec![constraint("deny", "Observation", "_tag=for-observations")],
                    ),
                ],
            ),
            // Holds for both, and is taken once.
            targeted(
                constraint("deny", "Observation", "_tag=for-searches"),
                "%request.type = 'search'",
            ),
        ],
    );
    let included = observations_brought_along(&mixed, &search(AnyResourceType::Patient)).await;
    assert_eq!(
        read(&included),
        (
            None,
            strings(&[
                &["_tag=for-patients"],
                &["_tag=for-observations"],
                &["_tag=for-searches"]
            ])
        )
    );
}

/// A target, and whether it holds for user-1's search of Patients and for the search of
/// Observations that request stands for: `None` where it fails.
type Target = (Option<&'static str>, Option<bool>, Option<bool>);

const TARGETS: [Target; 14] = [
    (None, Some(true), Some(true)),
    // The same for every request.
    (Some("%principal.user = 'user-1'"), Some(true), Some(true)),
    (Some("%principal.user = 'user-2'"), Some(false), Some(false)),
    (Some("(1 | 2).single() = 1"), None, None),
    (Some("%request.type = 'search'"), Some(true), Some(true)),
    (Some("%request.type = 'read'"), Some(false), Some(false)),
    (
        Some("(%request.type | 'read').single() = 'read'"),
        None,
        None,
    ),
    // For one of the two.
    (Some(FOR_PATIENTS), Some(true), Some(false)),
    (Some(FOR_OBSERVATIONS), Some(false), Some(true)),
    // The request's name spelled with an escape.
    (
        Some("%`\\u0072equest`.resource_type = 'Observation'"),
        Some(false),
        Some(true),
    ),
    // Two types in hand, so `single()` fails, for one of the two.
    (
        Some("(%request.resource_type | 'Observation').single() = 'Observation'"),
        None,
        Some(true),
    ),
    (
        Some("(%request.resource_type | 'Observation').single() = 'Patient'"),
        None,
        Some(false),
    ),
    (
        Some("(%request.resource_type | 'Patient').single() = 'Patient'"),
        Some(true),
        None,
    ),
    (
        Some("(%request.resource_type | 'Patient').single() = 'Observation'"),
        Some(false),
        None,
    ),
];

/// Whether a rule applies to a request its targets said `held` of: not when one is false,
/// and otherwise when every one is true. `None` when one failed and none is false.
fn applies(held: impl Iterator<Item = Option<bool>> + Clone) -> Option<bool> {
    if held.clone().any(|held| held == Some(false)) {
        Some(false)
    } else {
        held.collect::<Option<Vec<bool>>>().map(|_| true)
    }
}

/// Rules nested each in the one before, behind `targets`, each holding a constraint of
/// `type_` on the Observations tagged with its depth.
fn nested_behind(type_: &str, targets: &[Target]) -> Vec<AccessPolicyV3Rule> {
    targets
        .iter()
        .enumerate()
        .rev()
        .fold(Vec::new(), |deeper, (depth, (expression, ..))| {
            let mut holds = vec![constraint(type_, "Observation", &format!("_tag={depth}"))];
            holds.extend(deeper);
            vec![AccessPolicyV3Rule {
                target: expression.and_then(target),
                ..decision("permit", "true", holds)
            }]
        })
}

/// The rule itself, over every nesting of three targets: a constraint applies when the
/// targets it is behind hold for the request, or hold for the search it stands for.
/// Where that is unknown a deny applies and a permit narrows and reaches nothing.
#[tokio::test]
async fn a_constraint_applies_when_its_targets_hold_for_the_request_or_for_the_search() {
    let patients = search(AnyResourceType::Patient);
    let nestings = TARGETS.iter().flat_map(|first| {
        TARGETS
            .iter()
            .flat_map(move |second| TARGETS.iter().map(move |third| [*first, *second, *third]))
    });

    for targets in nestings {
        // Whether the constraint at each depth applies.
        let applying: Vec<Option<bool>> = (1..=targets.len())
            .map(|depth| {
                let behind = &targets[..depth];
                let to_request = applies(behind.iter().map(|target| target.1));
                let to_search = applies(behind.iter().map(|target| target.2));
                match (to_request, to_search) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                }
            })
            .collect();
        let tagged = |wanted: fn(Option<bool>) -> bool| -> Vec<Vec<String>> {
            (0..targets.len())
                .filter(|depth| wanted(applying[*depth]))
                .map(|depth| vec![format!("_tag={depth}")])
                .collect()
        };
        let written = targets.map(|target| target.0);

        let denying = policy("denying", nested_behind("deny", &targets));
        assert_eq!(
            read(&observations_brought_along(&denying, &patients).await),
            (None, tagged(|known| known != Some(false))),
            "deny constraints behind {written:?}"
        );

        let permitting = policy("permitting", nested_behind("permit", &targets));
        let narrows = applying.contains(&Some(true)) || applying.contains(&None);
        assert_eq!(
            read(&observations_brought_along(&permitting, &patients).await),
            (narrows.then(|| tagged(|known| known == Some(true))), vec![]),
            "permit constraints behind {written:?}"
        );
    }
}
