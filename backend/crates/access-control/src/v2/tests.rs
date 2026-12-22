//! What a translated V2 policy decides, and how its attributes and expressions read in
//! V3.

use super::translate;
use crate::{
    request_reflection::RequestReflection,
    v3::{AttributeValues, Decision, Environment, Principal, evaluate},
};
use haste_fhir_client::{
    request::{
        FHIRCreateRequest, FHIRDeleteInstanceRequest, FHIRReadRequest, FHIRRequest,
        FHIRSearchTypeRequest, SearchRequest,
    },
    url::ParsedParameters,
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

fn search(resource_type: AnyResourceType) -> RequestReflection {
    RequestReflection::from(FHIRRequest::Search(SearchRequest::Type(
        FHIRSearchTypeRequest {
            resource_type,
            parameters: ParsedParameters::new(vec![]),
        },
    )))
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

    // A false condition denies, as in V2.
    let reads = rule_engine(vec![leaf("permit", None, "%request.type = 'read'")]);
    assert_eq!(decide(&reads, &create_observation()).await, Decision::Deny);
}

/// A rule whose target holds must pass: several without targets must all pass.
#[tokio::test]
async fn a_permit_rule_whose_condition_is_false_ends_the_policy_as_in_v2() {
    let policy = rule_engine(vec![
        leaf("permit", None, "%request.resource_type = 'Observation'"),
        leaf("permit", None, "%request.type in ('read' | 'search')"),
    ]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "1")).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &search(AnyResourceType::Observation)).await,
        Decision::Permit
    );
    for refused in [
        read(AnyResourceType::Patient, "1"),
        search(AnyResourceType::Patient),
        create_observation(),
        delete(AnyResourceType::Observation),
    ] {
        assert_eq!(decide(&policy, &refused).await, Decision::Deny);
    }

    // A rule whose target does not hold is passed over.
    let policy = rule_engine(vec![
        leaf(
            "permit",
            Some("%request.resource_type = 'Observation'"),
            "%request.type = 'read'",
        ),
        leaf("permit", Some("%request.resource_type = 'Patient'"), "true"),
    ]);
    assert_eq!(
        decide(&policy, &delete(AnyResourceType::Patient)).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&policy, &delete(AnyResourceType::Observation)).await,
        Decision::Deny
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
    // Every rule denies: V2's deny, which ends the policy.
    let with_another = |policy: &AccessPolicyV2| {
        let mut policy = policy.clone();
        policy
            .rule
            .as_mut()
            .unwrap()
            .push(leaf("permit", None, "true"));
        policy
    };
    assert_eq!(
        decide(
            &with_another(&policy),
            &read(AnyResourceType::Encounter, "1")
        )
        .await,
        Decision::Deny
    );
    // The parent's target gates it: V2 left it undetermined, and another rule decides.
    assert_ne!(
        decide(&policy, &create_observation()).await,
        Decision::Permit
    );
    assert_eq!(
        decide(&with_another(&policy), &create_observation()).await,
        Decision::Permit
    );
}

#[tokio::test]
async fn any_is_undetermined_unless_every_rule_denies() {
    let policy = |second: AccessPolicyV2Rule| {
        rule_engine(vec![
            combined(
                "any",
                None,
                vec![
                    leaf(
                        "permit",
                        Some("%request.resource_type = 'Patient'"),
                        "%request.type = 'read'",
                    ),
                    second,
                ],
            ),
            leaf("permit", Some("%request.type = 'delete'"), "true"),
        ])
    };
    // One rule denies and the other's target does not hold: the last rule decides.
    let passed_over = leaf(
        "permit",
        Some("%request.resource_type = 'Observation'"),
        "true",
    );
    assert_eq!(
        decide(&policy(passed_over), &delete(AnyResourceType::Patient)).await,
        Decision::Permit
    );
    // Both deny, which ends the policy.
    let denying = leaf("permit", None, "%request.resource_type = 'Observation'");
    assert_eq!(
        decide(&policy(denying), &delete(AnyResourceType::Patient)).await,
        Decision::Deny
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
    let mut with_another = policy.clone();
    with_another
        .rule
        .as_mut()
        .unwrap()
        .push(leaf("permit", None, "true"));
    for request in [read(AnyResourceType::Patient, "1"), create_observation()] {
        assert_ne!(decide(&policy, &request).await, Decision::Permit);
        assert_eq!(decide(&with_another, &request).await, Decision::Permit);
    }
    assert_eq!(
        decide(&with_another, &read(AnyResourceType::Observation, "2")).await,
        Decision::Deny
    );

    // A rule that denies ends the policy though another's target does not hold.
    let policy = rule_engine(vec![
        combined(
            "all-of",
            None,
            vec![
                leaf("permit", Some("%request.type = 'delete'"), "true"),
                leaf("permit", None, "%request.resource_type = 'Observation'"),
            ],
        ),
        leaf("permit", None, "true"),
    ]);
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Patient, "1")).await,
        Decision::Deny
    );
    assert_eq!(
        decide(&policy, &read(AnyResourceType::Observation, "1")).await,
        Decision::Permit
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
    // A target reading a request-scope attribute is a condition, and the rule's own
    // condition is on the nested rule that permits.
    assert_eq!(
        gates(&rules[0]),
        (
            None,
            Some("%target.subject.reference = 'Patient/' + %principal.user")
        )
    );
    assert_eq!(
        gates(&rules[0].rule.as_deref().unwrap()[0]),
        (None, Some("%teams.exists()"))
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

/// A V2 rule whose expressions are fixed for [`decided_as_v2`]'s request, to compare the
/// translation with what V2's engine decided.
#[derive(Clone, Debug)]
enum Model {
    Leaf {
        permit: bool,
        target: Option<Answer>,
        condition: Answer,
    },
    Combined {
        any: bool,
        target: Option<Answer>,
        rules: Vec<Model>,
    },
}

/// What a target or condition answers for [`decided_as_v2`]'s request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// The literal `true`.
    True,
    Holds,
    Fails,
    /// It does not evaluate to a boolean: V2's engine failed the policy.
    Faulty,
}

impl Answer {
    fn expression(self) -> &'static str {
        match self {
            Answer::True => "true",
            Answer::Holds => "%request.id = '1'",
            Answer::Fails => "%request.id = '2'",
            Answer::Faulty => "%request.id",
        }
    }

    /// The answer, `reading`'s next bit standing for one that does not evaluate.
    fn read(self, reading: &mut u32) -> Self {
        if self != Answer::Faulty {
            return self;
        }
        let holds = *reading & 1 == 1;
        *reading >>= 1;
        if holds { Answer::Holds } else { Answer::Fails }
    }
}

/// A V2 rule's result, in the order V2's engine ranked them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Deny,
    Undetermined,
    Allow,
}

impl Model {
    /// The rule, for a read of `Patient/1`.
    fn rule(&self) -> AccessPolicyV2Rule {
        match self {
            Model::Leaf {
                permit,
                target,
                condition,
            } => leaf(
                if *permit { "permit" } else { "deny" },
                target.map(Answer::expression),
                condition.expression(),
            ),
            Model::Combined { any, target, rules } => combined(
                if *any { "any" } else { "all-of" },
                target.map(Answer::expression),
                rules.iter().map(Model::rule).collect(),
            ),
        }
    }

    /// How many of the rule's expressions do not evaluate.
    fn faults(&self) -> u32 {
        let faulty = |answer: Option<Answer>| u32::from(answer == Some(Answer::Faulty));
        match self {
            Model::Leaf {
                target, condition, ..
            } => faulty(*target) + faulty(Some(*condition)),
            Model::Combined { target, rules, .. } => {
                faulty(*target) + rules.iter().map(Model::faults).sum::<u32>()
            }
        }
    }

    /// The rule, each expression that does not evaluate answering as `reading`'s next
    /// bit has it.
    fn read(&self, reading: &mut u32) -> Model {
        match self {
            Model::Leaf {
                permit,
                target,
                condition,
            } => Model::Leaf {
                permit: *permit,
                target: target.map(|target| target.read(reading)),
                condition: condition.read(reading),
            },
            Model::Combined { any, target, rules } => Model::Combined {
                any: *any,
                target: target.map(|target| target.read(reading)),
                rules: rules.iter().map(|rule| rule.read(reading)).collect(),
            },
        }
    }

    /// What V2's engine made of the rule, whose expressions all evaluate. There a deny
    /// rule whose condition is false allowed; it is undetermined unless `deny_inverts`.
    fn level(&self, deny_inverts: bool) -> Level {
        match self {
            Model::Leaf {
                target: Some(Answer::Fails),
                ..
            }
            | Model::Combined {
                target: Some(Answer::Fails),
                ..
            } => Level::Undetermined,
            Model::Leaf {
                permit, condition, ..
            } => match (*permit, *condition != Answer::Fails) {
                (true, true) => Level::Allow,
                (true, false) | (false, true) => Level::Deny,
                (false, false) if deny_inverts => Level::Allow,
                (false, false) => Level::Undetermined,
            },
            Model::Combined {
                any: true, rules, ..
            } => rules
                .iter()
                .map(|rule| rule.level(deny_inverts))
                .fold(Level::Deny, Level::max),
            Model::Combined {
                any: false, rules, ..
            } => rules
                .iter()
                .map(|rule| rule.level(deny_inverts))
                .fold(Level::Allow, Level::min),
        }
    }
}

/// Whether V2's engine granted the request to a policy of `rules`, each expression that
/// does not evaluate answering as `reading` has it: none denied and one allowed.
fn granted(rules: &[Model], deny_inverts: bool, mut reading: u32) -> bool {
    let rules: Vec<Model> = rules.iter().map(|rule| rule.read(&mut reading)).collect();
    let levels = || rules.iter().map(|rule| rule.level(deny_inverts));
    levels().all(|level| level != Level::Deny) && levels().any(|level| level == Level::Allow)
}

/// Fails unless the translation of each of `policies` permits a read of `Patient/1`
/// exactly where V2's engine granted it, a deny rule whose condition is false being
/// undetermined, and so nowhere V2's engine itself refused. A policy with an expression
/// that does not evaluate, which V2's engine failed, may permit only what it granted
/// whatever that expression had answered. Returns how many permit.
async fn decided_as_v2(policies: impl IntoIterator<Item = Vec<Model>>) -> usize {
    let request = read(AnyResourceType::Patient, "1");
    let mut permitted = 0;
    for rules in policies {
        let policy = rule_engine(rules.iter().map(Model::rule).collect());
        let permits = decide(&policy, &request).await == Decision::Permit;
        let faults: u32 = rules.iter().map(Model::faults).sum();
        if faults == 0 {
            assert_eq!(permits, granted(&rules, false, 0), "{rules:?}");
        }
        for reading in 0..1 << faults {
            assert!(!permits || granted(&rules, false, reading), "{rules:?}");
            assert!(!permits || granted(&rules, true, reading), "{rules:?}");
        }
        permitted += usize::from(permits);
    }
    permitted
}

/// Every leaf rule that differs in what it decides or in how it translates.
fn leaves() -> Vec<Model> {
    let conditions = [Answer::True, Answer::Holds, Answer::Fails];
    let mut leaves = Vec::new();
    for permit in [true, false] {
        for target in [None, Some(Answer::Holds), Some(Answer::Fails)] {
            for condition in conditions {
                leaves.push(Model::Leaf {
                    permit,
                    target,
                    condition,
                });
            }
        }
    }
    leaves
}

/// Every `any` and `all-of` of at most two of `rules`, with each of `targets`.
fn combinations(rules: &[Model], targets: &[Option<Answer>]) -> Vec<Model> {
    let mut nested: Vec<Vec<Model>> = vec![vec![]];
    nested.extend(rules.iter().map(|rule| vec![rule.clone()]));
    for first in rules {
        nested.extend(
            rules
                .iter()
                .map(|second| vec![first.clone(), second.clone()]),
        );
    }
    let mut combined = Vec::new();
    for any in [true, false] {
        for target in targets {
            combined.extend(nested.iter().map(|rules| Model::Combined {
                any,
                target: *target,
                rules: rules.clone(),
            }));
        }
    }
    combined
}

#[tokio::test]
async fn every_small_policy_decides_as_v2_did() {
    let leaves = leaves();
    let all_targets = [None, Some(Answer::Holds), Some(Answer::Fails)];

    // Policies of up to three rules that hold none of their own.
    let mut flat: Vec<Vec<Model>> = vec![vec![]];
    for first in &leaves {
        flat.push(vec![first.clone()]);
        for second in &leaves {
            flat.push(vec![first.clone(), second.clone()]);
            for third in &leaves {
                flat.push(vec![first.clone(), second.clone(), third.clone()]);
            }
        }
    }
    assert!(decided_as_v2(flat).await > 100);

    // One rule holding up to two rules, which hold up to two leaves.
    let one_deep = combinations(&leaves, &all_targets);
    assert!(decided_as_v2(one_deep.iter().map(|rule| vec![rule.clone()])).await > 100);
    // The leaves that decide differently, and the rules of them without a target.
    let few: Vec<Model> = leaves
        .iter()
        .filter(|leaf| {
            matches!(
                leaf,
                Model::Leaf {
                    target: None | Some(Answer::Fails),
                    condition: Answer::Holds | Answer::Fails,
                    ..
                }
            )
        })
        .cloned()
        .collect();
    let mut few_deep = few.clone();
    few_deep.extend(combinations(&few, &[None]));
    let two_deep = combinations(&few_deep, &[None, Some(Answer::Fails)]);
    assert!(decided_as_v2(two_deep.iter().map(|rule| vec![rule.clone()])).await > 100);

    // Two rules, of which one at least holds rules.
    let mut pairs = Vec::new();
    for first in &few_deep {
        for second in &few_deep {
            if matches!(first, Model::Combined { .. }) || matches!(second, Model::Combined { .. }) {
                pairs.push(vec![first.clone(), second.clone()]);
            }
        }
    }
    assert!(decided_as_v2(pairs).await > 100);
}

/// Rules drawn at random from a fixed seed.
struct Random {
    state: u64,
    /// One expression in this many does not evaluate; none when 0.
    faulty: u64,
}

impl Random {
    /// A number below `bound` (xorshift).
    fn below(&mut self, bound: u64) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state % bound
    }

    fn answer(&mut self, answers: &[Answer]) -> Answer {
        if self.faulty != 0 && self.below(self.faulty) == 0 {
            return Answer::Faulty;
        }
        answers[usize::try_from(self.below(answers.len() as u64)).unwrap()]
    }

    fn target(&mut self) -> Option<Answer> {
        // A target that does not hold leaves most of a deep policy undetermined.
        match self.below(8) {
            0 => Some(self.answer(&[Answer::Fails])),
            1 | 2 => Some(self.answer(&[Answer::Holds])),
            _ => None,
        }
    }

    /// A rule nested at most `depth` deep.
    fn rule(&mut self, depth: u64) -> Model {
        if depth == 0 || self.below(3) == 0 {
            return Model::Leaf {
                permit: self.below(4) != 0,
                target: self.target(),
                condition: self.answer(&[Answer::True, Answer::Holds, Answer::Fails]),
            };
        }
        let rules = self.below(4);
        Model::Combined {
            any: self.below(2) == 0,
            target: self.target(),
            rules: (0..rules).map(|_| self.rule(depth - 1)).collect(),
        }
    }

    /// `count` policies of one to three rules nested at most four deep.
    fn policies(&mut self, count: usize) -> Vec<Vec<Model>> {
        (0..count)
            .map(|_| {
                let rules = 1 + self.below(3);
                (0..rules).map(|_| self.rule(4)).collect()
            })
            .collect()
    }
}

#[tokio::test]
async fn deep_policies_decide_as_v2_did() {
    let mut random = Random {
        state: 0x9E37_79B9_7F4A_7C15,
        faulty: 0,
    };
    let permitted = decided_as_v2(random.policies(20_000)).await;
    assert!(permitted > 1_000, "{permitted} permit");
}

/// V2's engine failed a policy one of whose expressions did not evaluate. Its translation
/// may still permit, but only what V2's engine granted whether that expression had been
/// true or false.
#[tokio::test]
async fn an_expression_that_does_not_evaluate_adds_no_grant() {
    let count = |rules: &Vec<Model>| rules.iter().map(Model::faults).sum::<u32>();
    let mut faulty = Vec::new();
    for permit in [true, false] {
        for (target, condition) in [
            (Some(Answer::Faulty), Answer::True),
            (Some(Answer::Faulty), Answer::Holds),
            (Some(Answer::Faulty), Answer::Fails),
            (None, Answer::Faulty),
            (Some(Answer::Holds), Answer::Faulty),
        ] {
            faulty.push(Model::Leaf {
                permit,
                target,
                condition,
            });
        }
    }
    let mut leaves = leaves();
    leaves.extend(faulty.iter().cloned());

    // Policies of up to three rules that hold none of their own, one of them failing:
    // every rule is evaluated, so none permits, as in V2.
    let mut flat: Vec<Vec<Model>> = Vec::new();
    for first in &faulty {
        flat.push(vec![first.clone()]);
        for second in &leaves {
            flat.push(vec![first.clone(), second.clone()]);
            flat.push(vec![second.clone(), first.clone()]);
            for third in &leaves {
                flat.push(vec![second.clone(), first.clone(), third.clone()]);
            }
        }
    }
    assert_eq!(decided_as_v2(flat).await, 0);

    // A rule holding up to two rules, alone and beside a rule that permits or denies.
    let mut few: Vec<Model> = leaves
        .iter()
        .filter(|leaf| {
            matches!(
                leaf,
                Model::Leaf {
                    target: None,
                    condition: Answer::Holds | Answer::Fails,
                    ..
                }
            )
        })
        .cloned()
        .collect();
    let beside = few.clone();
    few.extend(faulty.iter().cloned());
    let combined: Vec<Vec<Model>> = combinations(&few, &[None, Some(Answer::Faulty)])
        .into_iter()
        .map(|rule| vec![rule])
        .filter(|rules| count(rules) > 0)
        .collect();
    let mut one_deep = combined.clone();
    for rules in &combined {
        for rule in &beside {
            one_deep.push(vec![rules[0].clone(), rule.clone()]);
        }
    }
    assert!(decided_as_v2(one_deep).await > 100);

    let mut random = Random {
        state: 0xD1B5_4A32_D192_ED03,
        faulty: 6,
    };
    let mut deep = random.policies(20_000);
    deep.retain(|rules| (1..=8).contains(&count(rules)));
    assert!(deep.len() > 5_000, "{} policies", deep.len());
    let permitted = decided_as_v2(deep).await;
    assert!(permitted > 100, "{permitted} permit");
}
