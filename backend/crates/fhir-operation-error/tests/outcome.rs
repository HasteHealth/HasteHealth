//! An error's outcome names no FHIR release: it is its issues, which every
//! release defines the same way, and it is written and reflected as the
//! `OperationOutcome` of whichever release answers.

use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::shared::generated::{
    resources::OperationOutcomeIssue, terminology::IssueSeverity, types::FHIRString,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_operation_error::{
    OperationOutcomeError, Outcome, derive::OperationOutcomeError as Derive,
};
use haste_reflect::MetaValue;

fn issue(code: &str, diagnostics: &str) -> OperationOutcomeIssue {
    OperationOutcomeIssue {
        severity: IssueSeverity::error(),
        code: serde_json::from_value(serde_json::json!(code)).unwrap(),
        diagnostics: Some(Box::new(FHIRString {
            value: Some(diagnostics.to_string()),
            ..Default::default()
        })),
        expression: Some(vec![FHIRString {
            value: Some("Patient.name".to_string()),
            ..Default::default()
        }]),
        ..Default::default()
    }
}

fn issues() -> Vec<OperationOutcomeIssue> {
    vec![
        issue("required", "A name is required."),
        issue("value", "The birth date is in the future."),
    ]
}

#[test]
fn an_outcome_is_written_as_a_releases_operation_outcome() {
    let error = OperationOutcomeError::unprocessable(issues());
    let written = serde_json::to_string(error.outcome()).unwrap();

    let r4 = r4::OperationOutcome {
        issue: issues(),
        ..Default::default()
    };
    assert_eq!(written, serde_json::to_string(&r4).unwrap());
    assert!(written.starts_with(r#"{"resourceType":"OperationOutcome","issue":[{"#));

    // And it reads back as the release's resource.
    let read = FHIRRelease::R4
        .parse(AnyResourceType::OperationOutcome, written.as_bytes())
        .unwrap();
    let Resource::R4(r4::Resource::OperationOutcome(read)) = read else {
        panic!("an OperationOutcome is read");
    };
    assert_eq!(read.issue.len(), 2);
    assert_eq!(read.issue[1].code, IssueType::value());
}

/// An issue's extensions go with it. A value its release defines its own way
/// is written as that release writes it, wherever the extension is: on the
/// issue, as a modifier, or on a primitive. Read back in that release, it is
/// that release's value again.
#[test]
fn an_outcome_keeps_the_extensions_of_its_issues() {
    const DOSAGE: &str = r#"{"url":"http://example.org/dose","valueDosage":{"text":"one a day"}}"#;
    let json = format!(
        r#"{{"extension":[{DOSAGE}],"modifierExtension":[{DOSAGE}],"severity":"error","code":"invalid","diagnostics":"d","_diagnostics":{{"extension":[{DOSAGE}]}}}}"#
    );
    let issue: OperationOutcomeIssue = {
        let _r4 = FHIRRelease::R4.enter();
        serde_json::from_str(&json).unwrap()
    };

    let error = OperationOutcomeError::new(None, vec![issue.clone()]);
    let written = serde_json::to_string(error.outcome()).unwrap();

    let r4 = r4::OperationOutcome {
        issue: vec![issue],
        ..Default::default()
    };
    assert_eq!(written, serde_json::to_string(&r4).unwrap());
    assert_eq!(
        written,
        format!(r#"{{"resourceType":"OperationOutcome","issue":[{json}]}}"#)
    );

    let read = FHIRRelease::R4
        .parse(AnyResourceType::OperationOutcome, written.as_bytes())
        .unwrap();
    assert_eq!(serde_json::to_string(&read).unwrap(), written);
}

#[test]
fn an_outcome_is_reflected_as_an_operation_outcome() {
    let error = OperationOutcomeError::new(None, issues());
    let outcome: &dyn MetaValue = error.outcome();

    assert_eq!(outcome.fhir_type(), "OperationOutcome");
    assert_eq!(outcome.fields(), ["issue"]);

    let codes: Vec<&str> = outcome
        .get_field("issue")
        .unwrap()
        .flatten()
        .into_iter()
        .filter_map(|issue| issue.get_field("code")?.get_field("value"))
        .filter_map(|code| code.as_any().downcast_ref::<String>())
        .map(String::as_str)
        .collect();
    assert_eq!(codes, ["required", "value"]);
}

#[test]
fn an_error_is_built_from_an_outcome_or_from_its_issues() {
    let from_issues = OperationOutcomeError::new(None, issues());
    let from_outcome = OperationOutcomeError::new(None, from_issues.outcome().clone());

    assert_eq!(from_outcome.outcome().issue.len(), 2);
    assert_eq!(from_outcome.http_status(), 400);
    assert_eq!(
        OperationOutcomeError::unprocessable(Outcome { issue: issues() }).http_status(),
        422
    );
}

#[derive(Debug, Derive)]
enum ImportError {
    #[error(code = "not-found", diagnostic = "No file at '{arg0}'.")]
    Missing(String),
    #[fatal(code = "exception", diagnostic = "The import failed.")]
    #[information(code = "informational", diagnostic = "{arg0} rows were kept.")]
    Failed(usize),
}

#[test]
fn a_derived_error_answers_with_its_issues() {
    let missing = OperationOutcomeError::from(ImportError::Missing("a.json".to_string()));
    let [issue] = missing.outcome().issue.as_slice() else {
        panic!("one issue");
    };
    assert_eq!(issue.severity, IssueSeverity::error());
    assert_eq!(issue.code, IssueType::not_found());
    assert_eq!(
        issue.diagnostics.as_ref().unwrap().value.as_deref(),
        Some("No file at 'a.json'.")
    );
    assert_eq!(missing.http_status(), 404);

    let failed = OperationOutcomeError::from(ImportError::Failed(3));
    assert_eq!(failed.outcome().issue.len(), 2);
    assert_eq!(
        failed.outcome().issue[1].severity,
        IssueSeverity::information()
    );
    assert_eq!(failed.http_status(), 500);
}

#[test]
fn an_outcome_written_is_read_back_as_a_release() {
    let written = serde_json::to_value(Outcome::from(issues())).unwrap();

    let read: Outcome = FHIRRelease::R4.parse_value_as(written.clone()).unwrap();

    assert_eq!(serde_json::to_value(&read).unwrap(), written);
    assert_eq!(read.issue.len(), issues().len());
}
