//! The policy-set decision: deny-overrides across policies, a broken policy denying
//! only the requests its rule reaches, and obligations only on a permit.

use super::{Decision, Environment, Principal, evaluate_set};
use crate::request_reflection::RequestReflection;
use haste_fhir_client::request::{FHIRCreateRequest, FHIRReadRequest, FHIRRequest};
use haste_fhir_model::r4::generated::{
    resources::{
        AccessPolicyV3, AccessPolicyV3Rule, AccessPolicyV3RuleCondition,
        AccessPolicyV3RuleObligation, AccessPolicyV3RuleTarget, Observation, Resource,
        ResourceType,
    },
    terminology::{
        Accesspolicyv3combining, Accesspolicyv3obligation, Accesspolicyv3rulekind,
        Accesspolicyv3ruletype,
    },
    types::FHIRString,
};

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

fn read(resource_type: ResourceType) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Read(FHIRReadRequest {
        resource_type,
        id: "1".to_string(),
    }))
}

fn create_observation() -> RequestReflection {
    RequestReflection::from(FHIRRequest::Create(FHIRCreateRequest {
        resource_type: ResourceType::Observation,
        resource: Resource::Observation(Observation::default()),
    }))
}

/// The decision and the obligations' values.
async fn decide(
    request: &RequestReflection,
    policies: &[AccessPolicyV3],
) -> (Decision, Vec<String>) {
    let principal = Principal {
        user: "user-1".to_string(),
    };
    let environment = Environment {
        request,
        principal: &principal,
    };
    let (decision, obligations) = evaluate_set(&environment, policies).await;
    let values = obligations
        .iter()
        .filter_map(|obligation| obligation.value.as_ref()?.value.clone())
        .collect();
    (decision, values)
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
        &read(ResourceType::Observation),
        &[permissive(), guardrail()],
    )
    .await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn a_broken_policy_denies_the_requests_its_rule_reaches() {
    let (decision, _) = decide(&read(ResourceType::Observation), &[permissive(), broken()]).await;
    assert_eq!(decision, Decision::Indeterminate);
}

#[tokio::test]
async fn a_broken_policy_leaves_other_requests_to_the_other_policies() {
    let (decision, _) = decide(&read(ResourceType::Patient), &[broken(), permissive()]).await;
    assert_eq!(decision, Decision::Permit);
}

#[tokio::test]
async fn the_policies_after_a_broken_one_are_still_evaluated() {
    let (decision, _) = decide(&create_observation(), &[broken(), guardrail()]).await;
    assert_eq!(decision, Decision::Deny);
}

#[tokio::test]
async fn no_applicable_rule_is_not_applicable() {
    let request = read(ResourceType::Practitioner);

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

    let (decision, obligations) =
        decide(&read(ResourceType::Patient), &[capped, other, capped_more]).await;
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
