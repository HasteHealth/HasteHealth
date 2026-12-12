//! AccessPolicyV2 holds its expressions in an element of its own. FHIR's
//! `Expression` is not the same type in every FHIR version, and a Haste Health
//! resource is.

use haste_fhir_model::r4::generated::resources::{
    AccessPolicyV2, AccessPolicyV2RuleTargetExpression,
};

const POLICY: &str = r#"{"resourceType":"AccessPolicyV2","name":"own","engine":"rule-engine","attribute":[{"attributeId":"target","operation":{"type":"search-type","path":{"language":"text/fhirpath","expression":"'CareTeam'"},"params":{"language":"application/x-fhir-query","expression":"participant={{%user.id}}"}}}],"rule":[{"name":"reads","target":{"expression":{"description":"Reads only","name":"reads","language":"text/fhirpath","expression":"%request.type = 'read'","reference":"http://example.org/reads"}},"condition":{"expression":{"language":"text/fhirpath","expression":"%target.exists()"}}}]}"#;

/// A policy written when the element was FHIR's `Expression` reads as it did
/// and is written back the same.
#[test]
fn a_policy_reads_and_writes_as_it_did_with_fhirs_expression() {
    let policy: AccessPolicyV2 = serde_json::from_str(POLICY).unwrap();

    let rule = &policy.rule.as_ref().unwrap()[0];
    let target: &AccessPolicyV2RuleTargetExpression = &rule.target.as_ref().unwrap().expression;
    assert_eq!(target.language.value.as_deref(), Some("text/fhirpath"));
    assert_eq!(
        target.name.as_ref().and_then(|name| name.value.as_deref()),
        Some("reads")
    );

    // The four places an expression is written hold the one type.
    let operation = policy.attribute.as_ref().unwrap()[0]
        .operation
        .as_ref()
        .unwrap();
    let _: [Option<&AccessPolicyV2RuleTargetExpression>; 3] = [
        operation.path.as_ref(),
        operation.params.as_ref(),
        rule.condition
            .as_ref()
            .map(|condition| &condition.expression),
    ];

    assert_eq!(serde_json::to_string(&policy).unwrap(), POLICY);
}

/// The language is required, as it was.
#[test]
fn an_expression_needs_its_language() {
    let without = POLICY.replace(
        r#""language":"text/fhirpath","expression":"%target.exists()""#,
        r#""expression":"%target.exists()""#,
    );

    let error = serde_json::from_str::<AccessPolicyV2>(&without).unwrap_err();
    assert!(
        error.to_string().contains("missing field `language`"),
        "{error}"
    );
}

/// What it no longer has: the `id` and `extension` every FHIR data type
/// carries. No element of a Haste Health resource has them.
#[test]
fn an_expression_has_no_id_or_extension() {
    let with_id = POLICY.replace(
        r#"{"description":"Reads only""#,
        r#"{"id":"e1","description":"Reads only""#,
    );

    let error = serde_json::from_str::<AccessPolicyV2>(&with_id).unwrap_err();
    assert!(error.to_string().contains("unknown field `id`"), "{error}");
}
