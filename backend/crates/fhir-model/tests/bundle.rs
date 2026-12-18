//! A `Bundle` of any release: R4's JSON, read only as a release.

use haste_fhir_model::{
    Bundle, FHIRRelease, Resource, r4::generated::resources as r4, terminology::BundleType,
};
use serde_json::{Value, json};

/// A searchset of an R4 Patient whose extension holds a value only R4 can
/// read (`Dosage` is R4's own), a transaction answer with an outcome, and a
/// signature, whose data type differs between releases.
fn searchset() -> Value {
    json!({
        "resourceType": "Bundle",
        "id": "b",
        "type": "searchset",
        "total": 1,
        "link": [{ "relation": "self", "url": "http://example.org/Patient?name=a" }],
        "entry": [
            {
                "fullUrl": "http://example.org/Patient/p",
                "resource": {
                    "resourceType": "Patient",
                    "id": "p",
                    "extension": [{
                        "url": "http://example.org/dose",
                        "valueDosage": { "text": "one a day" }
                    }]
                },
                "search": { "mode": "match" }
            },
            {
                "response": {
                    "status": "400 Bad Request",
                    "outcome": {
                        "resourceType": "OperationOutcome",
                        "issue": [{ "severity": "error", "code": "invalid" }]
                    }
                }
            }
        ],
        "signature": {
            "type": [{
                "system": "urn:iso-astm:E1762-95:2013",
                "code": "1.2.840.10065.1.12.1.1"
            }],
            "when": "2026-01-01T00:00:00+00:00",
            "who": { "reference": "Practitioner/1" }
        }
    })
}

#[test]
fn a_bundle_is_read_and_written_as_its_releases_json() {
    let json = searchset();

    let bundle: Bundle = FHIRRelease::R4.parse_value_as(json.clone()).unwrap();

    assert_eq!(bundle.type_, BundleType::searchset());
    let entries = bundle.entry.as_ref().unwrap();
    assert_eq!(
        entries[0].resource.as_ref().unwrap().release(),
        FHIRRelease::R4
    );
    assert_eq!(
        entries[1]
            .response
            .as_ref()
            .and_then(|response| response.outcome.as_ref())
            .map(|outcome| outcome.release()),
        Some(FHIRRelease::R4)
    );
    assert!(matches!(
        bundle.signature,
        Some(haste_fhir_model::BundleSignature::R4(_))
    ));
    assert_eq!(serde_json::to_value(&bundle).unwrap(), json);
    assert_eq!(FHIRRelease::current(), None);

    // The same bytes, as R4's own Bundle writes them.
    let r4: r4::Bundle = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        serde_json::to_string(&bundle).unwrap(),
        serde_json::to_string(&r4).unwrap()
    );
}

/// A Bundle has no release of its own: read on its own it is refused, since
/// the resources it holds could be of any release.
#[test]
fn a_bundle_is_read_only_as_a_release() {
    let json = serde_json::to_vec(&searchset()).unwrap();

    let error = serde_json::from_slice::<Bundle>(&json).unwrap_err();
    assert!(error.to_string().contains("none is being read"), "{error}");

    // A release without a model reads none: R5, built without its feature.
    #[cfg(not(feature = "r5"))]
    assert!(FHIRRelease::R5.parse_as::<Bundle>(&json).is_err());

    // A Bundle that holds no resource and no signature needs no release.
    let empty = br#"{"resourceType":"Bundle","type":"batch-response"}"#;
    let bundle = serde_json::from_slice::<Bundle>(empty).unwrap();
    assert_eq!(bundle.type_, BundleType::batch_response());

    // Nor does it read as another type.
    let patient = br#"{"resourceType":"Patient"}"#;
    assert!(FHIRRelease::R4.parse_as::<Bundle>(patient).is_err());
}

/// A Bundle stored as a resource is its release's own: the two convert
/// without a change.
#[test]
fn a_bundle_converts_to_and_from_its_releases_resource() {
    let json = searchset();
    let resource = FHIRRelease::R4.parse_any_type_value(json.clone()).unwrap();

    let bundle = Bundle::try_from(resource).unwrap();
    assert_eq!(serde_json::to_value(&bundle).unwrap(), json);

    let resource = FHIRRelease::R4.bundle(bundle).unwrap();
    assert!(matches!(resource, Resource::R4(r4::Resource::Bundle(_))));
    assert_eq!(serde_json::to_value(&resource).unwrap(), json);

    // A release without a model has no Bundle to hold it.
    let bundle: Bundle = FHIRRelease::R4.parse_value_as(json).unwrap();
    assert!(FHIRRelease::R5.bundle(bundle).is_none());

    // Another resource is handed back.
    let patient = FHIRRelease::R4
        .parse_any_type(br#"{"resourceType":"Patient","id":"p"}"#)
        .unwrap();
    assert!(Bundle::try_from(patient).is_err_and(|patient| patient.id().as_deref() == Some("p")));
}

/// A Bundle reflects as R4's: what FHIRPath and the access policies read of
/// one is unchanged.
#[test]
fn a_bundle_reflects_as_a_bundle() {
    use haste_reflect::MetaValue;

    let bundle: Bundle = FHIRRelease::R4.parse_value_as(searchset()).unwrap();

    assert_eq!(bundle.fhir_type(), "Bundle");
    let entry = bundle.get_field("entry").unwrap().get_index(0).unwrap();
    let resource = entry.get_field("resource").unwrap();
    assert_eq!(resource.fhir_type(), "Patient");
    assert_eq!(bundle.get_field("type").unwrap().fhir_type(), "code");
    assert_eq!(
        bundle.get_field("signature").unwrap().fhir_type(),
        "Signature"
    );
}
