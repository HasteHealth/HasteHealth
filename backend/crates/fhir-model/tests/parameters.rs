//! `Parameters` of any release: R4's JSON, read only as a release.

use haste_fhir_model::{
    FHIRRelease, Parameters, Resource, r4::generated::resources as r4,
    types::ExtensionValueTypeChoice,
};
use haste_reflect::MetaValue;
use serde_json::{Value, json};

/// Parameters with a shared value whose primitive has an element, a value
/// only R4 can read (`Dosage` is R4's own), a resource, and parts.
fn parameters() -> Value {
    json!({
        "resourceType": "Parameters",
        "id": "p",
        "parameter": [
            {
                "name": "text",
                "valueString": "a",
                "_valueString": { "id": "s" }
            },
            {
                "name": "dose",
                "valueDosage": { "text": "one a day" }
            },
            {
                "name": "patient",
                "resource": { "resourceType": "Patient", "id": "pt" }
            },
            {
                "name": "match",
                "part": [
                    { "name": "code", "valueCode": "x" },
                    { "name": "dose", "valueDosage": { "text": "two a day" } }
                ]
            }
        ]
    })
}

#[test]
fn parameters_are_read_and_written_as_their_releases_json() {
    let json = parameters();

    let parameters: Parameters = FHIRRelease::R4.parse_value_as(json.clone()).unwrap();

    let parameter = parameters.parameter.as_ref().unwrap();
    assert!(matches!(
        parameter[1].value,
        Some(ExtensionValueTypeChoice::R4(_))
    ));
    assert_eq!(
        parameter[2].resource.as_ref().unwrap().release(),
        FHIRRelease::R4
    );
    assert_eq!(serde_json::to_value(&parameters).unwrap(), json);
    assert_eq!(FHIRRelease::current(), None);

    // The same bytes, as R4's own Parameters writes them.
    let r4: r4::Parameters = serde_json::from_value(json).unwrap();
    assert_eq!(
        serde_json::to_string(&parameters).unwrap(),
        serde_json::to_string(&r4).unwrap()
    );
}

/// Parameters have no release of their own: holding a resource or a value
/// of a release's own type, they are read only as a release.
#[test]
fn parameters_are_read_only_as_a_release() {
    let json = serde_json::to_vec(&parameters()).unwrap();

    assert!(serde_json::from_slice::<Parameters>(&json).is_err());
    // A build without R5's model reads nothing as R5.
    #[cfg(not(feature = "r5"))]
    assert!(FHIRRelease::R5.parse_as::<Parameters>(&json).is_err());

    // A value of R4's own type, on its own, is refused too.
    let dose =
        br#"{"resourceType":"Parameters","parameter":[{"name":"d","valueDosage":{"text":"a"}}]}"#;
    assert!(serde_json::from_slice::<Parameters>(dose).is_err());
    assert!(FHIRRelease::R4.parse_as::<Parameters>(dose).is_ok());

    // Shared values need no release.
    let shared = br#"{"resourceType":"Parameters","parameter":[{"name":"s","valueString":"a"}]}"#;
    assert!(serde_json::from_slice::<Parameters>(shared).is_ok());

    // Nor do they read as another type.
    let patient = br#"{"resourceType":"Patient"}"#;
    assert!(FHIRRelease::R4.parse_as::<Parameters>(patient).is_err());
}

/// R4's Parameters and these convert without a change.
#[test]
fn parameters_convert_to_and_from_their_releases() {
    let json = parameters();
    let r4: r4::Parameters = serde_json::from_value(json.clone()).unwrap();

    let parameters = Parameters::from(r4);
    assert_eq!(serde_json::to_value(&parameters).unwrap(), json);

    let as_r4 = r4::Parameters::of_any_release(parameters.clone()).unwrap();
    assert_eq!(serde_json::to_value(&as_r4).unwrap(), json);

    let resource = FHIRRelease::R4.parameters(parameters.clone()).unwrap();
    assert!(matches!(
        resource,
        Resource::R4(r4::Resource::Parameters(_))
    ));
    assert_eq!(serde_json::to_value(&resource).unwrap(), json);
    assert!(FHIRRelease::R5.parameters(parameters).is_none());

    let parameters = Parameters::try_from(resource).unwrap();
    assert_eq!(serde_json::to_value(&parameters).unwrap(), json);

    let patient = FHIRRelease::R4
        .parse_any_type(br#"{"resourceType":"Patient","id":"pt"}"#)
        .unwrap();
    assert!(
        Parameters::try_from(patient).is_err_and(|patient| patient.id().as_deref() == Some("pt"))
    );
}

/// Each parameter reflects as R4's does: what operation validation reads of
/// a value's or a resource's type is unchanged.
#[test]
fn parameters_reflect_as_their_releases() {
    let json = parameters();
    let parameters: Parameters = FHIRRelease::R4.parse_value_as(json.clone()).unwrap();
    let r4: r4::Parameters = serde_json::from_value(json).unwrap();

    assert_eq!(parameters.fhir_type(), "Parameters");

    fn types(parameter: &dyn MetaValue) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        let mut index = 0;
        while let Some(parameter) = parameter.get_index(index) {
            let of = |field: &str| {
                parameter
                    .get_field(field)
                    .map(|value| value.fhir_type().to_string())
                    .unwrap_or_default()
            };
            found.push((of("name"), of("value"), of("resource")));
            if let Some(parts) = parameter.get_field("part") {
                found.extend(types(parts));
            }
            index += 1;
        }
        found
    }

    let neutral = types(parameters.get_field("parameter").unwrap());
    assert_eq!(neutral, types(r4.get_field("parameter").unwrap()));
    assert_eq!(
        neutral
            .iter()
            .map(|(_, value, resource)| format!("{value}{resource}"))
            .collect::<Vec<_>>(),
        ["string", "Dosage", "Patient", "", "code", "Dosage"]
    );
}
