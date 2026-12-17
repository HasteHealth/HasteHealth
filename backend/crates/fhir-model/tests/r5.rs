//! R5's model, built with the `r5` feature: R5's resources read and written
//! as R5, through the same any-release types as R4's.
#![cfg(feature = "r5")]

use haste_fhir_model::{
    AnyResourceType, Bundle, FHIRRelease, Resource, r5::generated::resources as r5,
};
use serde_json::{Value, json};

fn read(release: FHIRRelease, value: &Value) -> Result<Resource, String> {
    release
        .parse_any_type(&serde_json::to_vec(value).unwrap())
        .map_err(|error| error.to_string())
}

/// `ActorDefinition` is R5's alone: R5 reads and writes it, R4 has no such
/// type.
#[test]
fn a_resource_is_read_and_written_as_r5() {
    let actor = json!({
        "resourceType": "ActorDefinition",
        "id": "a",
        "status": "active",
        "type": "person"
    });

    let resource = read(FHIRRelease::R5, &actor).unwrap();
    assert_eq!(resource.release(), FHIRRelease::R5);
    assert_eq!(resource.resource_type(), AnyResourceType::ActorDefinition);
    assert!(resource.as_r5().is_some() && resource.as_r4().is_none());
    assert_eq!(serde_json::to_value(&resource).unwrap(), actor);
    assert!(read(FHIRRelease::R4, &actor).is_err());

    let typed = FHIRRelease::R5
        .parse(
            AnyResourceType::ActorDefinition,
            &serde_json::to_vec(&actor).unwrap(),
        )
        .unwrap();
    assert_eq!(serde_json::to_value(&typed).unwrap(), actor);
    assert!(
        FHIRRelease::R5
            .empty(AnyResourceType::ActorDefinition)
            .is_some()
    );
    assert!(
        FHIRRelease::R4
            .empty(AnyResourceType::ActorDefinition)
            .is_none()
    );
}

/// R5 writes an `integer64` as a JSON string, so a size past 2^53 keeps every
/// digit. A JSON number is refused.
#[test]
fn an_integer64_is_a_string_in_json() {
    let reference = json!({
        "resourceType": "DocumentReference",
        "status": "current",
        "content": [{ "attachment": { "size": "9007199254740993" } }]
    });

    let resource = read(FHIRRelease::R5, &reference).unwrap();
    let Some(r5::Resource::DocumentReference(document)) = resource.as_r5() else {
        panic!("not an R5 DocumentReference: {resource:?}");
    };
    assert_eq!(
        document.content[0]
            .attachment
            .size
            .as_ref()
            .and_then(|size| size.value),
        Some(9_007_199_254_740_993)
    );
    assert_eq!(serde_json::to_value(&resource).unwrap(), reference);

    let as_number = json!({
        "resourceType": "DocumentReference",
        "status": "current",
        "content": [{ "attachment": { "size": 42 } }]
    });
    assert!(read(FHIRRelease::R5, &as_number).is_err());
}

/// `valueInteger64` is a value only R5's extensions hold.
#[test]
fn an_extension_holds_r5_values_only_in_an_r5_resource() {
    let patient = json!({
        "resourceType": "Patient",
        "extension": [{ "url": "http://example.org/n", "valueInteger64": "12" }]
    });

    let resource = read(FHIRRelease::R5, &patient).unwrap();
    assert_eq!(serde_json::to_value(&resource).unwrap(), patient);
    assert!(read(FHIRRelease::R4, &patient).is_err());
}

fn bundle_with_issues() -> Value {
    json!({
        "resourceType": "Bundle",
        "type": "batch-response",
        "link": [{ "relation": "self", "url": "http://example.org/" }],
        "entry": [{
            "resource": { "resourceType": "Patient", "id": "p" },
            "response": { "status": "200" }
        }],
        "issues": {
            "resourceType": "OperationOutcome",
            "issue": [{ "severity": "information", "code": "informational" }]
        }
    })
}

/// `Bundle.issues` is R5's: read only as R5, kept through R5's Bundle, and
/// refused, not dropped, when the Bundle is made R4's.
#[test]
fn a_bundle_has_issues_only_as_r5() {
    let json = serde_json::to_vec(&bundle_with_issues()).unwrap();

    let bundle: Bundle = FHIRRelease::R5.parse_as(&json).unwrap();
    assert!(bundle.issues.is_some());
    assert_eq!(serde_json::to_value(&bundle).unwrap(), bundle_with_issues());
    assert!(FHIRRelease::R4.parse_as::<Bundle>(&json).is_err());

    let only_issues = Bundle {
        issues: bundle.issues.clone(),
        ..Bundle::default()
    };
    assert!(FHIRRelease::R4.bundle(only_issues).is_none());

    let resource = FHIRRelease::R5.bundle(bundle).unwrap();
    assert!(matches!(resource, Resource::R5(r5::Resource::Bundle(_))));
    assert_eq!(
        serde_json::to_value(&resource).unwrap(),
        bundle_with_issues()
    );
    assert!(Bundle::try_from(resource).unwrap().issues.is_some());
}

/// R5's link relation is a code of its own: a Bundle whose link has another
/// relation is not R5's.
#[test]
fn an_r5_link_relation_is_one_of_r5s_codes() {
    let json = serde_json::to_vec(&bundle_with_issues()).unwrap();
    let mut bundle: Bundle = FHIRRelease::R5.parse_as(&json).unwrap();
    bundle.link.as_mut().unwrap()[0].relation.value = Some("not-a-relation".to_string());

    assert!(FHIRRelease::R5.bundle(bundle).is_none());
}

/// A failed entry of an R5 batch holds R5's `OperationOutcome`.
#[test]
fn an_outcome_is_the_releases() {
    let outcome = FHIRRelease::R5.outcome(Vec::new()).unwrap();

    assert_eq!(outcome.release(), FHIRRelease::R5);
    assert_eq!(outcome.resource_type(), AnyResourceType::OperationOutcome);
    assert_eq!(outcome.outcome_issues().map(<[_]>::len), Some(0));
}
