//! What a translated V2 policy decides, and how its attributes and expressions read in
//! V3.

use super::translate;
use crate::{
    request_reflection::RequestReflection,
    v3::{AttributeValues, Decision, Environment, Principal, evaluate},
};
use haste_fhir_client::request::{
    FHIRCreateRequest, FHIRDeleteInstanceRequest, FHIRReadRequest, FHIRRequest,
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::shared::generated::resources::AccessPolicyV2RuleTargetExpression as Expression;
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_model::{
    r4::generated::resources::Observation,
    shared::generated::resources::{
        AccessPolicyV2, AccessPolicyV2Attribute, AccessPolicyV2AttributeOperation,
        AccessPolicyV2Rule, AccessPolicyV2RuleCondition, AccessPolicyV2RuleTarget, AccessPolicyV3,
        AccessPolicyV3Rule,
    },
    terminology::{
        AccessPolicyAttributeOperationTypes, AccessPolicyRuleEffect, AccessPolicyv2CombineBehavior,
        AccessPolicyv2Engine, Accesspolicyv3attributescope,
    },
    types::{FHIRCode, FHIRId, FHIRString},
};

fn written(language: &str, expression: &str) -> Expression {
    Expression {
        language: Box::new(FHIRCode::from(language.to_string())),
        expression: Some(Box::new(FHIRString::from(expression.to_string()))),
        ..Default::default()
    }
}

fn fhirpath(expression: &str) -> Expression {
    written("text/fhirpath", expression)
}

fn name(name: &str) -> Box<FHIRString> {
    Box::new(FHIRString::from(name.to_string()))
}

/// A rule without `combineBehavior`.
fn leaf(effect: &str, target: Option<&str>, condition: &str) -> AccessPolicyV2Rule {
    AccessPolicyV2Rule {
        name: name("leaf"),
        effect: Some(if effect == "deny" {
            AccessPolicyRuleEffect::deny()
        } else {
            AccessPolicyRuleEffect::permit()
        }),
        target: target.map(|target| AccessPolicyV2RuleTarget {
            expression: fhirpath(target),
        }),
        condition: Some(AccessPolicyV2RuleCondition {
            expression: fhirpath(condition),
        }),
        ..Default::default()
    }
}

fn combined(
    combine: &str,
    target: Option<&str>,
    rules: Vec<AccessPolicyV2Rule>,
) -> AccessPolicyV2Rule {
    AccessPolicyV2Rule {
        name: name(combine),
        combineBehavior: Some(if combine == "any" {
            AccessPolicyv2CombineBehavior::any()
        } else {
            AccessPolicyv2CombineBehavior::all_of()
        }),
        target: target.map(|target| AccessPolicyV2RuleTarget {
            expression: fhirpath(target),
        }),
        rule: Some(rules),
        ..Default::default()
    }
}

fn rule_engine(rules: Vec<AccessPolicyV2Rule>) -> AccessPolicyV2 {
    AccessPolicyV2 {
        id: Some("p".to_string()),
        name: name("policy"),
        engine: AccessPolicyv2Engine::rule_engine(),
        rule: Some(rules),
        ..Default::default()
    }
}

fn read(resource_type: AnyResourceType, id: &str) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Read(FHIRReadRequest {
        resource_type,
        id: id.to_string(),
    }))
}

fn create_observation() -> RequestReflection {
    RequestReflection::from(FHIRRequest::Create(FHIRCreateRequest {
        resource_type: AnyResourceType::Observation,
        resource: Resource::R4(r4::Resource::Observation(Observation::default())),
    }))
}

fn delete(resource_type: AnyResourceType) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Delete(
        haste_fhir_client::request::DeleteRequest::Instance(FHIRDeleteInstanceRequest {
            resource_type,
            id: "1".to_string(),
        }),
    ))
}

/// What `policy`, translated, decides for `request` from user-1.
async fn decide(policy: &AccessPolicyV2, request: &RequestReflection) -> Decision {
    let translated = translate(FHIRRelease::R4, policy).unwrap();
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
    evaluate(&environment, &translated).await.0
}

#[tokio::test]
async fn full_access_permits_every_request() {
    let policy = AccessPolicyV2 {
        id: Some("admin".to_string()),
        name: name("admin"),
        engine: AccessPolicyv2Engine::full_access(),
        ..Default::default()
    };
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &delete(AnyResourceType::Patient)).await,
        Decision::Permit
    );
    assert_eq!(
        translate(FHIRRelease::R4, &policy).unwrap().id.as_deref(),
        Some("AccessPolicyV2/admin")
    );
}

#[tokio::test]
async fn a_permit_rule_permits_where_its_target_and_condition_hold() {
    // As the admin app's Permissions view writes them.
    let policy = rule_engine(vec![leaf(
        "permit",
        Some(
            "%request.resource_type.exists($this = 'Patient') and %request.type in ('read' | 'search')",
        ),
        "true",
    )]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "1")).await,
        Decision::NotApplicable
    );

    // A false condition is not applicable rather than V2's deny.
    let reads = rule_engine(vec![leaf("permit", None, "%request.type = 'read'")]);
    assert_eq!(
        decide(&reads, &create_observation()).await,
        Decision::NotApplicable
    );
}

/// The behaviour change: V2 permitted where a deny rule's condition was false.
#[tokio::test]
async fn a_deny_rule_whose_condition_is_false_no_longer_permits() {
    let policy = rule_engine(vec![leaf("deny", None, "%request.type = 'delete'")]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::NotApplicable
    );
    assert_eq!(
        decide(&policy, &delete(AnyResourceType::Patient)).await,
        Decision::Deny
    );
}

#[tokio::test]
async fn a_deny_rule_ends_the_policy_as_in_v2() {
    let policy = rule_engine(vec![
        leaf("deny", None, "%request.type = 'delete'"),
        leaf("permit", None, "true"),
    ]);
    assert_eq!(
        decide(&policy, &delete(AnyResourceType::Patient)).await,
        Decision::Deny
    );
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
}

#[tokio::test]
async fn any_permits_when_one_rule_does() {
    let policy = rule_engine(vec![combined(
        "any",
        Some("%request.type = 'read'"),
        vec![
            leaf("permit", None, "%request.resource_type = 'Patient'"),
            leaf("permit", None, "%request.resource_type = 'Observation'"),
        ],
    )]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "1")).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Encounter, "1")).await,
        Decision::NotApplicable
    );
    // The parent's target gates it.
    assert_eq!(
        decide(&policy, &create_observation()).await,
        Decision::NotApplicable
    );
}

#[tokio::test]
async fn all_of_applies_where_every_target_holds_and_permits_when_every_rule_does() {
    let policy = rule_engine(vec![combined(
        "all-of",
        None,
        vec![
            leaf(
                "permit",
                Some("%request.resource_type = 'Observation'"),
                "true",
            ),
            leaf(
                "permit",
                Some("%request.type = 'read'"),
                "%request.id = '1'",
            ),
        ],
    )]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "1")).await,
        Decision::Permit
    );
    // Every target holds and one condition does not: V2's deny.
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "2")).await,
        Decision::Deny
    );
    // A target does not hold: V2 left it undetermined, which never ended a policy.
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::NotApplicable
    );
    assert_eq!(
        decide(&policy, &create_observation()).await,
        Decision::NotApplicable
    );
}

#[tokio::test]
async fn an_empty_all_of_permits_and_an_empty_any_denies_as_in_v2() {
    let all_of = rule_engine(vec![combined("all-of", None, vec![])]);
    assert_eq!(
        decide(&all_of, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
    let any = rule_engine(vec![combined("any", None, vec![])]);
    assert_eq!(
        decide(&any, &read(AnyResourceType::Patient, "1")).await,
        Decision::Deny
    );
}

#[tokio::test]
async fn user_id_is_the_principals_user() {
    let policy = rule_engine(vec![leaf("permit", None, "%user.id = 'user-1'")]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Permit
    );
}

fn attribute(
    id: &str,
    type_: &str,
    path: Option<Expression>,
    params: Option<Expression>,
) -> AccessPolicyV2Attribute {
    AccessPolicyV2Attribute {
        attributeId: Box::new(FHIRId::from(id.to_string())),
        operation: Some(AccessPolicyV2AttributeOperation {
            type_: match type_ {
                "read" => AccessPolicyAttributeOperationTypes::read(),
                "search-type" => AccessPolicyAttributeOperationTypes::search_type(),
                _ => AccessPolicyAttributeOperationTypes::search_system(),
            },
            path,
            params,
        }),
    }
}

/// Each attribute's id, scope, resource type and parameters.
fn attributes(policy: &AccessPolicyV3) -> Vec<(String, &'static str, Option<String>, String)> {
    policy
        .attribute
        .iter()
        .flatten()
        .map(|attribute| {
            let operation = attribute.operation.as_ref().unwrap();
            (
                attribute.attributeId.value.clone().unwrap_or_default(),
                if attribute.scope == Accesspolicyv3attributescope::request() {
                    "request"
                } else {
                    "principal"
                },
                operation
                    .resourceType
                    .as_ref()
                    .and_then(|code| code.value.clone()),
                operation
                    .parameters
                    .as_ref()
                    .and_then(|parameters| parameters.value.clone())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

fn gates(rule: &AccessPolicyV3Rule) -> (Option<&str>, Option<&str>) {
    (
        rule.target
            .as_ref()
            .and_then(|target| target.expression.value.as_deref()),
        rule.condition
            .as_ref()
            .and_then(|condition| condition.expression.value.as_deref()),
    )
}

#[test]
fn attributes_become_principal_or_request_scope_x_fhir_query() {
    let mut policy = rule_engine(vec![
        leaf(
            "permit",
            Some("%target.subject.reference = 'Patient/' + %user.id"),
            "%teams.entry.resource.exists()",
        ),
        leaf("permit", Some("%teams.entry.exists()"), "true"),
    ]);
    policy.attribute = Some(vec![
        // The documented example: the request's own instance.
        attribute(
            "target",
            "read",
            Some(fhirpath("%request.resource_type + '/' + %request.id")),
            None,
        ),
        // About the caller alone.
        attribute(
            "teams",
            "search-type",
            Some(fhirpath("'CareTeam'")),
            Some(fhirpath(
                "'participant=Practitioner/' + %user.id + '&status=active'",
            )),
        ),
        // Reads another attribute, so both are request scope.
        attribute(
            "subject",
            "read",
            Some(written(
                "application/x-fhir-query",
                "{{%owner.subject.reference}}",
            )),
            None,
        ),
        attribute(
            "owner",
            "search-system",
            None,
            Some(written("application/x-fhir-query", "_id={{%user.id}}")),
        ),
    ]);

    let translated = translate(FHIRRelease::R4, &policy).unwrap();
    assert_eq!(
        attributes(&translated),
        [
            (
                "target".to_string(),
                "request",
                None,
                "{{%request.resource_type + '/' + %request.id}}".to_string()
            ),
            (
                "teams".to_string(),
                "principal",
                Some("CareTeam".to_string()),
                "participant=Practitioner/{{%principal.user}}&status=active".to_string()
            ),
            (
                "subject".to_string(),
                "request",
                None,
                "{{%owner.subject.reference}}".to_string()
            ),
            (
                "owner".to_string(),
                "request",
                None,
                "_id={{%principal.user}}".to_string()
            ),
        ]
    );

    let rules = translated.rule.as_deref().unwrap();
    // A target reading a request-scope attribute moves into the condition.
    assert_eq!(
        gates(&rules[0]),
        (
            None,
            Some(
                "(%target.subject.reference = 'Patient/' + %principal.user) and (%teams.exists())"
            )
        )
    );
    // One reading a principal-scope attribute stays.
    assert_eq!(gates(&rules[1]), (Some("%teams.exists()"), Some("true")));
}

#[test]
fn what_v3_cannot_express_does_not_translate() {
    let refused =
        |policy: AccessPolicyV2| translate(FHIRRelease::R4, &policy).unwrap_err().to_string();

    let no_engine = AccessPolicyV2 {
        name: name("p"),
        ..Default::default()
    };
    assert!(refused(no_engine).contains("AccessPolicyV2.engine: the policy names no engine"));

    let mut no_condition = leaf("permit", None, "true");
    no_condition.condition = None;
    assert!(refused(rule_engine(vec![no_condition])).contains(
        "AccessPolicyV2.rule[0].condition: a rule without combineBehavior needs a condition"
    ));

    let mut any_with_condition = combined("any", None, vec![leaf("permit", None, "true")]);
    any_with_condition.condition = Some(AccessPolicyV2RuleCondition {
        expression: fhirpath("true"),
    });
    assert!(refused(rule_engine(vec![any_with_condition])).contains("cannot carry a condition"));

    let mut leaf_with_rules = leaf("permit", None, "true");
    leaf_with_rules.rule = Some(vec![]);
    assert!(refused(rule_engine(vec![leaf_with_rules])).contains("cannot hold rules"));

    let mut query_condition = leaf("permit", None, "true");
    query_condition.condition = Some(AccessPolicyV2RuleCondition {
        expression: written("application/x-fhir-query", "true"),
    });
    assert!(
        refused(rule_engine(vec![query_condition]))
            .contains("a rule's expression is text/fhirpath")
    );

    let mut computed_type = rule_engine(vec![]);
    computed_type.attribute = Some(vec![attribute(
        "same",
        "search-type",
        Some(fhirpath("%request.resource_type")),
        Some(fhirpath("'_id=' + %request.id")),
    )]);
    assert!(refused(computed_type).contains("must be written as it is, not computed"));

    // R5 added `DeviceAssociation`: a search of it translates for an R5 project only.
    let mut later_type = rule_engine(vec![]);
    later_type.attribute = Some(vec![attribute(
        "devices",
        "search-type",
        Some(fhirpath("'DeviceAssociation'")),
        Some(written("application/x-fhir-query", "status=active")),
    )]);
    assert!(translate(FHIRRelease::R5, &later_type).is_ok());
    assert!(refused(later_type).contains("'DeviceAssociation' is not a resource type"));

    let mut computed_query = rule_engine(vec![]);
    computed_query.attribute = Some(vec![attribute(
        "q",
        "search-system",
        None,
        Some(fhirpath("%request.parameters.first()")),
    )]);
    assert!(
        refused(computed_query)
            .contains("AccessPolicyV2.attribute[0].operation.params: invalid x-fhir-query")
    );
}
