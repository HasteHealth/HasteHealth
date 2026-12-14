//! A view is what an engine reads of a resource, built from any release's.

use haste_fhir_model::{FHIRRelease, terminology::SearchParamType, views::SearchParameterView};
use serde_json::{Value, json};

fn search_parameter(code: &str) -> Value {
    json!({
        "resourceType": "SearchParameter",
        "id": format!("Observation-{code}"),
        "url": format!("http://example.org/SearchParameter/Observation-{code}"),
        "name": code,
        "status": "active",
        "description": format!("The {code} of an observation"),
        "code": code,
        "base": ["Observation", "DiagnosticReport"],
        "type": "reference",
        "expression": format!("Observation.{code} | DiagnosticReport.{code}"),
        "target": ["Patient", "Group"]
    })
}

fn views(resource: Value) -> Vec<SearchParameterView> {
    SearchParameterView::all_in(FHIRRelease::R4.parse_any_type_value(resource).unwrap())
}

#[test]
fn a_search_parameter_is_viewed_with_what_a_search_reads() {
    let [view] = views(search_parameter("subject")).try_into().unwrap();

    assert_eq!(view.id.as_deref(), Some("Observation-subject"));
    assert_eq!(
        view.url.value.as_deref(),
        Some("http://example.org/SearchParameter/Observation-subject")
    );
    assert_eq!(view.name.value.as_deref(), Some("subject"));
    assert_eq!(view.code.value.as_deref(), Some("subject"));
    assert_eq!(
        view.description.value.as_deref(),
        Some("The subject of an observation")
    );
    assert_eq!(view.base, ["Observation", "DiagnosticReport"]);
    assert_eq!(view.type_, SearchParamType::reference());
    assert_eq!(
        view.expression.and_then(|expression| expression.value),
        Some("Observation.subject | DiagnosticReport.subject".to_string())
    );
    assert_eq!(view.target, ["Patient", "Group"]);
}

#[test]
fn a_parameter_that_declares_no_target_has_none() {
    let mut parameter = search_parameter("code");
    parameter.as_object_mut().unwrap().remove("target");

    let [view] = views(parameter).try_into().unwrap();

    assert!(view.target.is_empty());
}

/// A file of definitions is a Bundle: its search parameters are viewed, in
/// order, and what else it holds is passed over.
#[test]
fn the_search_parameters_of_a_bundle_are_viewed() {
    let bundle = json!({
        "resourceType": "Bundle",
        "type": "collection",
        "entry": [
            { "resource": search_parameter("subject") },
            { "resource": { "resourceType": "Patient", "id": "p" } },
            { "resource": search_parameter("code") },
            { "fullUrl": "urn:uuid:5b0a5b3c-6b3c-4a54-8f0b-9f6c3f0f8a11" }
        ]
    });

    let codes: Vec<_> = views(bundle)
        .into_iter()
        .map(|view| view.code.value.unwrap())
        .collect();

    assert_eq!(codes, ["subject", "code"]);
}

#[test]
fn any_other_resource_holds_no_search_parameter() {
    assert!(views(json!({ "resourceType": "Patient", "id": "p" })).is_empty());
}
