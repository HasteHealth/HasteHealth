//! The policy-set decision: deny-overrides across policies, a broken policy denying
//! only the requests its rule reaches, and obligations only on a permit.

use super::{
    AttributeValues, Decision, Environment, Principal, RuleStep, evaluate, evaluate_explained,
    evaluate_set,
};
use crate::request_reflection::RequestReflection;
use haste_fhir_client::{
    request::{
        FHIRCreateRequest, FHIRReadRequest, FHIRRequest, FHIRSearchSystemRequest,
        FHIRSearchTypeRequest, SearchRequest,
    },
    url::ParsedParameters,
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_model::{
    r4::generated::{
        resources::{
            AccessPolicyV3, AccessPolicyV3Attribute, AccessPolicyV3Manifest,
            AccessPolicyV3ManifestAttribute, AccessPolicyV3Rule, AccessPolicyV3RuleCondition,
            AccessPolicyV3RuleObligation, AccessPolicyV3RuleTarget, CareTeam, Observation,
        },
        types::{FHIRId, FHIRString},
    },
    terminology::{
        Accesspolicyv3attributescope, Accesspolicyv3combining, Accesspolicyv3obligation,
        Accesspolicyv3rulekind, Accesspolicyv3ruletype,
    },
};
use std::sync::Arc;

fn string(value: &str) -> FHIRString {
    FHIRString::from(value.to_string())
}

fn rule(type_: &str, target: &str) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        kind: Accesspolicyv3rulekind::decision(),
        type_: if type_ == "permit" {
            Accesspolicyv3ruletype::permit()
        } else {
            Accesspolicyv3ruletype::deny()
        },
        target: Some(AccessPolicyV3RuleTarget {
            expression: Box::new(string(target)),
        }),
        ..Default::default()
    }
}

fn with_condition(mut rule: AccessPolicyV3Rule, condition: &str) -> AccessPolicyV3Rule {
    rule.condition = Some(AccessPolicyV3RuleCondition {
        expression: Box::new(string(condition)),
    });
    rule
}

fn with_obligation(mut rule: AccessPolicyV3Rule, value: &str) -> AccessPolicyV3Rule {
    rule.obligation = Some(vec![AccessPolicyV3RuleObligation {
        code: Accesspolicyv3obligation::max_results(),
        value: Some(Box::new(string(value))),
    }]);
    rule
}

fn policy(id: &str, rules: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3 {
    AccessPolicyV3 {
        id: Some(id.to_string()),
        combining: Accesspolicyv3combining::deny_overrides(),
        rule: Some(rules),
        ..Default::default()
    }
}

/// Permits every request on Patient and Observation.
fn permissive() -> AccessPolicyV3 {
    policy(
        "permissive",
        vec![rule(
            "permit",
            "%request.resource_type in ('Patient' | 'Observation')",
        )],
    )
}

/// Denies writing an Observation.
fn guardrail() -> AccessPolicyV3 {
    policy(
        "guardrail",
        vec![rule(
            "deny",
            "%request.resource_type = 'Observation' and %request.type in ('create' | 'update' | 'patch' | 'delete')",
        )],
    )
}

/// A rule that reaches Observation requests and fails on every one: `single()` of two
/// strings is an error.
fn broken() -> AccessPolicyV3 {
    policy(
        "broken",
        vec![with_condition(
            rule("permit", "%request.resource_type = 'Observation'"),
            "(%request.type | %request.level).single() = 'read'",
        )],
    )
}

fn read(resource_type: AnyResourceType) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Read(FHIRReadRequest {
        resource_type,
        id: "1".to_string(),
    }))
}

fn create_observation() -> RequestReflection {
    RequestReflection::from(FHIRRequest::Create(FHIRCreateRequest {
        resource_type: AnyResourceType::Observation,
        resource: Resource::R4(r4::Resource::Observation(Observation::default())),
    }))
}

/// The decision and the obligations' values.
async fn decide(
    request: &RequestReflection,
    policies: &[AccessPolicyV3],
) -> (Decision, Vec<String>) {
    decide_as(
        &Principal {
            user: "user-1".to_string(),
            ..Default::default()
        },
        request,
        policies,
    )
    .await
}

/// The decision and the obligations' values, for `principal`.
async fn decide_as(
    principal: &Principal,
    request: &RequestReflection,
    policies: &[AccessPolicyV3],
) -> (Decision, Vec<String>) {
    let request_attributes = AttributeValues::default();
    let environment = Environment {
        request,
        principal,
        request_attributes: &request_attributes,
    };
    let (decision, obligations) = evaluate_set(&environment, policies).await;
    let values = obligations
        .iter()
        .filter_map(|obligation| obligation.value.as_ref()?.value.clone())
        .collect();
    (decision, values)
}

/// A policy that permits searches of a type and denies searches across every type,
/// by `%request.level`.
fn searches_by_level() -> AccessPolicyV3 {
    policy(
        "searches-by-level",
        vec![
            rule(
                "permit",
                "%request.type = 'search' and %request.level = 'type'",
            ),
            rule(
                "deny",
                "%request.type = 'search' and %request.level = 'system'",
            ),
        ],
    )
}

#[tokio::test]
async fn a_policy_tells_a_search_across_every_type_from_a_search_of_one() {
    let system = RequestReflection::from(FHIRRequest::Search(SearchRequest::System(
        FHIRSearchSystemRequest {
            parameters: ParsedParameters::new(vec![]),
        },
    )));
    let observations = RequestReflection::from(FHIRRequest::Search(SearchRequest::Type(
        FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        },
    )));

    assert_eq!(
        decide(&system, &[searches_by_level()]).await.0,
        Decision::Deny
    );
    assert_eq!(
        decide(&observations, &[searches_by_level()]).await.0,
        Decision::Permit
    );
}

#[tokio::test]
async fn a_deny_in_one_policy_wins_over_a_permit_in_another() {
    let request = create_observation();

    assert_eq!(
        decide(&request, &[permissive(), guardrail()]).await.0,
        Decision::Deny
    );
    assert_eq!(
        decide(&request, &[guardrail(), permissive()]).await.0,
        Decision::Deny
    );
}

#[tokio::test]
async fn a_policy_combining_permit_overrides_does_not_change_the_set() {
    let mut lenient = permissive();
    lenient.combining = Accesspolicyv3combining::permit_overrides();

    let (decision, _) = decide(&create_observation(), &[lenient, guardrail()]).await;
    assert_eq!(decision, Decision::Deny);
}

#[tokio::test]
async fn a_guardrail_does_not_deny_what_it_does_not_target() {
    let (decision, _) = decide(
        &read(AnyResourceType::Observation),
        &[permissive(), guardrail()],
    )
    .await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn a_broken_policy_denies_the_requests_its_rule_reaches() {
    let (decision, _) = decide(
        &read(AnyResourceType::Observation),
        &[permissive(), broken()],
    )
    .await;
    assert_eq!(decision, Decision::Indeterminate);
}

#[tokio::test]
async fn a_broken_policy_leaves_other_requests_to_the_other_policies() {
    let (decision, _) = decide(&read(AnyResourceType::Patient), &[broken(), permissive()]).await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn the_policies_after_a_broken_one_are_still_evaluated() {
    let (decision, _) = decide(&create_observation(), &[broken(), guardrail()]).await;
    assert_eq!(decision, Decision::Deny);
}

#[tokio::test]
async fn no_applicable_rule_is_not_applicable() {
    let request = read(AnyResourceType::Practitioner);

    assert_eq!(
        decide(&request, &[permissive(), guardrail()]).await.0,
        Decision::NotApplicable
    );
    assert_eq!(decide(&request, &[]).await.0, Decision::NotApplicable);
}

#[tokio::test]
async fn a_permit_carries_the_obligations_of_every_permitting_policy() {
    let capped = policy(
        "capped",
        vec![with_obligation(
            rule("permit", "%request.resource_type = 'Patient'"),
            "50",
        )],
    );
    let capped_more = policy(
        "capped-more",
        vec![with_obligation(
            rule("permit", "%request.type = 'read'"),
            "10",
        )],
    );
    // Not applicable to a Patient read: its obligation does not travel.
    let other = policy(
        "other",
        vec![with_obligation(
            rule("permit", "%request.resource_type = 'Observation'"),
            "5",
        )],
    );

    let (decision, obligations) = decide(
        &read(AnyResourceType::Patient),
        &[capped, other, capped_more],
    )
    .await;
    assert_eq!(decision, Decision::Permit);
    assert_eq!(obligations, vec!["50".to_string(), "10".to_string()]);
}

#[tokio::test]
async fn a_deny_drops_the_obligations_of_the_permits() {
    let capped = policy(
        "capped",
        vec![with_obligation(
            rule("permit", "%request.resource_type = 'Observation'"),
            "50",
        )],
    );

    let (decision, obligations) = decide(&create_observation(), &[capped, guardrail()]).await;
    assert_eq!(decision, Decision::Deny);
    assert!(obligations.is_empty());
}

/// A principal-scope attribute declaration; evaluation reads only its id and scope.
fn principal_attribute(id: &str) -> AccessPolicyV3Attribute {
    AccessPolicyV3Attribute {
        attributeId: Box::new(FHIRId::from(id.to_string())),
        scope: Accesspolicyv3attributescope::principal(),
        operation: None,
    }
}

fn with_attributes(mut policy: AccessPolicyV3, ids: &[&str]) -> AccessPolicyV3 {
    policy.attribute = Some(ids.iter().map(|id| principal_attribute(id)).collect());
    policy
}

fn care_team(id: &str) -> Resource {
    Resource::R4(r4::Resource::CareTeam(CareTeam {
        id: Some(id.to_string()),
        ..Default::default()
    }))
}

/// A principal holding `values` as `policy`'s attributes.
fn principal_with(values: &[(&AccessPolicyV3, &str, Vec<Resource>)]) -> Principal {
    let mut attributes = AttributeValues::default();
    for (policy, id, resources) in values {
        attributes.insert(policy, id, Arc::new(resources.clone()));
    }
    Principal {
        user: "user-1".to_string(),
        practitioner: Some("Practitioner/p-1".to_string()),
        attributes,
    }
}

#[tokio::test]
async fn a_principal_attribute_is_a_list_by_either_name() {
    let policy = with_attributes(
        policy(
            "care-team",
            vec![with_condition(
                rule("permit", "%request.resource_type = 'Patient'"),
                "%principal.careTeams.count() = 2 and %careTeams.where(id = 'ct-2').exists() \
                 and %principal.practitioner = 'Practitioner/p-1'",
            )],
        ),
        &["careTeams"],
    );
    let principal = principal_with(&[(
        &policy,
        "careTeams",
        vec![care_team("ct-1"), care_team("ct-2")],
    )]);

    let (decision, _) = decide_as(&principal, &read(AnyResourceType::Patient), &[policy]).await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn an_attribute_without_a_value_makes_the_rules_reading_it_indeterminate() {
    let reads_it = with_attributes(
        policy(
            "reads-it",
            vec![
                with_condition(
                    rule("permit", "%request.resource_type = 'Patient'"),
                    "%principal.careTeams.exists()",
                ),
                rule("permit", "%request.resource_type = 'Observation'"),
            ],
        ),
        &["careTeams"],
    );
    let principal = principal_with(&[]);

    // Not an empty list: the rule cannot tell.
    let (decision, _) = decide_as(
        &principal,
        &read(AnyResourceType::Patient),
        std::slice::from_ref(&reads_it),
    )
    .await;
    assert_eq!(decision, Decision::Indeterminate);
    // A rule that does not read it still decides.
    let (decision, _) =
        decide_as(&principal, &read(AnyResourceType::Observation), &[reads_it]).await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn a_deny_reading_an_attribute_without_a_value_still_denies() {
    let blocked = with_attributes(
        policy(
            "blocked",
            vec![with_condition(
                rule("deny", "%request.resource_type = 'Observation'"),
                "%blocked.exists()",
            )],
        ),
        &["blocked"],
    );

    let (decision, _) = decide_as(
        &principal_with(&[]),
        &read(AnyResourceType::Observation),
        &[permissive(), blocked],
    )
    .await;
    assert_eq!(decision, Decision::Indeterminate);
}

#[tokio::test]
async fn each_policy_sees_its_own_attributes() {
    let permits = with_attributes(
        policy(
            "permits",
            vec![with_condition(
                rule("permit", "%request.resource_type = 'Patient'"),
                "%teams.exists()",
            )],
        ),
        &["teams"],
    );
    let denies = with_attributes(
        policy(
            "denies",
            vec![with_condition(
                rule("deny", "%request.resource_type = 'Patient'"),
                "%teams.exists()",
            )],
        ),
        &["teams"],
    );
    let principal = principal_with(&[
        (&permits, "teams", vec![care_team("ct-1")]),
        (&denies, "teams", vec![]),
    ]);

    let (decision, _) = decide_as(
        &principal,
        &read(AnyResourceType::Patient),
        &[permits, denies],
    )
    .await;
    assert_eq!(decision, Decision::Permit);
}

/// `policy` with the manifest the server computes on save for a first rule reading the
/// request-scope attributes `ids`.
fn reading_request_attributes(mut policy: AccessPolicyV3, ids: &[&str]) -> AccessPolicyV3 {
    policy.manifest = Some(vec![AccessPolicyV3Manifest {
        rule: Box::new(string("rule[0]")),
        attribute: ids
            .iter()
            .map(|id| AccessPolicyV3ManifestAttribute {
                attributeId: Box::new(FHIRId::from((*id).to_string())),
                scope: Accesspolicyv3attributescope::request(),
            })
            .collect(),
    }]);
    policy
}

/// The decision with `request_attributes` looked up for the request.
async fn decide_with(
    request_attributes: &AttributeValues,
    request: &RequestReflection,
    policies: &[AccessPolicyV3],
) -> Decision {
    let principal = principal_with(&[]);
    let environment = Environment {
        request,
        principal: &principal,
        request_attributes,
    };
    evaluate_set(&environment, policies).await.0
}

#[tokio::test]
async fn a_condition_reads_the_request_attributes_looked_up() {
    let policy = reading_request_attributes(
        policy(
            "own",
            vec![with_condition(
                rule("permit", "%request.resource_type = 'CareTeam'"),
                "%target.id = 'ct-1'",
            )],
        ),
        &["target"],
    );
    let request = read(AnyResourceType::CareTeam);

    let mut found = AttributeValues::default();
    found.insert(&policy, "target", Arc::new(vec![care_team("ct-1")]));
    let decision = decide_with(&found, &request, std::slice::from_ref(&policy)).await;
    assert_eq!(decision, Decision::Permit);

    // Not looked up, or the lookup failed: the rule cannot tell.
    let decision = decide_with(&AttributeValues::default(), &request, &[policy]).await;
    assert_eq!(decision, Decision::Indeterminate);
}

#[tokio::test]
async fn each_policy_sees_its_own_request_attributes() {
    let reads = |id: &str| {
        reading_request_attributes(
            policy(
                id,
                vec![with_condition(
                    rule("permit", "%request.resource_type = 'CareTeam'"),
                    "%target.id = 'ct-1'",
                )],
            ),
            &["target"],
        )
    };
    let (looked_up, missed) = (reads("looked-up"), reads("missed"));
    let mut found = AttributeValues::default();
    found.insert(&looked_up, "target", Arc::new(vec![care_team("ct-1")]));

    let decision = decide_with(
        &found,
        &read(AnyResourceType::CareTeam),
        &[looked_up, missed],
    )
    .await;
    assert_eq!(decision, Decision::Indeterminate);
}

fn step(path: &str, decision: Decision, reason: Option<&str>) -> RuleStep {
    RuleStep {
        path: path.to_string(),
        decision,
        reason: reason.map(ToString::to_string),
    }
}

#[tokio::test]
async fn an_explained_evaluation_says_what_each_rule_decided_and_why() {
    let nested = AccessPolicyV3Rule {
        combining: Some(Accesspolicyv3combining::deny_overrides()),
        rule: Some(vec![
            rule("permit", "%request.type = 'read'"),
            with_condition(
                rule("deny", "true"),
                "%request.resource_type = 'Observation'",
            ),
        ]),
        ..rule("permit", "%request.resource_type = 'Patient'")
    };
    let constraint = AccessPolicyV3Rule {
        kind: Accesspolicyv3rulekind::constraint(),
        ..rule("permit", "true")
    };
    let policy = policy(
        "explained",
        vec![
            rule("deny", "%request.type = 'delete'"),
            constraint,
            nested,
            with_condition(rule("permit", "true"), "(1 | 2).single() = 1"),
        ],
    );

    let request = read(AnyResourceType::Patient);
    let principal = Principal::default();
    let request_attributes = AttributeValues::default();
    let environment = Environment {
        request: &request,
        principal: &principal,
        request_attributes: &request_attributes,
    };
    let ((decision, _), explanation) = evaluate_explained(&environment, &policy).await;

    // The broken rule makes the policy indeterminate, which a set of policies counts
    // as a deny.
    assert_eq!(decision, Decision::Indeterminate);
    assert_eq!(
        evaluate(&environment, &policy).await.0,
        decision,
        "explaining does not change the decision"
    );
    let [first, second, permit, deny, parent, broken] = explanation.rules.as_slice() else {
        panic!("{:?}", explanation.rules);
    };
    assert_eq!(
        first,
        &step(
            "rule[0]",
            Decision::NotApplicable,
            Some("its target is false")
        )
    );
    assert_eq!(second.path, "rule[1]");
    assert_eq!(second.decision, Decision::NotApplicable);
    assert_eq!(permit, &step("rule[2].rule[0]", Decision::Permit, None));
    assert_eq!(
        deny,
        &step(
            "rule[2].rule[1]",
            Decision::NotApplicable,
            Some("its condition is false")
        )
    );
    assert_eq!(
        parent,
        &step("rule[2]", Decision::Permit, Some("its nested rules decide"))
    );
    assert_eq!(broken.path, "rule[3]");
    assert_eq!(broken.decision, Decision::Indeterminate);
    assert!(
        broken
            .reason
            .as_deref()
            .is_some_and(|reason| reason.starts_with("its condition failed: ")),
        "{:?}",
        broken.reason
    );
    assert!(explanation.unresolved.is_empty());
}

#[tokio::test]
async fn an_explained_evaluation_names_the_attributes_without_a_value() {
    let policy = with_attributes(
        policy("p", vec![rule("permit", "%careTeams.exists()")]),
        &["careTeams"],
    );
    let request = read(AnyResourceType::Patient);
    let principal = Principal::default();
    let request_attributes = AttributeValues::default();
    let environment = Environment {
        request: &request,
        principal: &principal,
        request_attributes: &request_attributes,
    };
    let ((decision, _), explanation) = evaluate_explained(&environment, &policy).await;

    assert_eq!(decision, Decision::Indeterminate);
    assert_eq!(explanation.unresolved, ["careTeams"]);
    assert_eq!(
        explanation.rules[0].reason.as_deref(),
        Some("its target failed: the attribute 'careTeams' has no value")
    );
}
