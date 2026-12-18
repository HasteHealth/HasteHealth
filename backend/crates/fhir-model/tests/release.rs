//! A resource is read through its release.

use haste_fhir_model::r4::generated::resources::Resource as R4Resource;
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_reflect::MetaValue;

#[test]
fn a_release_reads_a_resource_of_a_type_it_defines() {
    let patient = FHIRRelease::R4
        .parse(
            AnyResourceType::Patient,
            br#"{"resourceType":"Patient","id":"p1"}"#,
        )
        .unwrap();

    assert!(
        matches!(&patient, Resource::R4(R4Resource::Patient(patient)) if patient.id.as_deref() == Some("p1"))
    );
}

/// R4 has no resource to read one of R5's types as.
#[test]
fn a_release_refuses_a_type_it_does_not_define() {
    let error = FHIRRelease::R4
        .parse(
            AnyResourceType::DeviceAssociation,
            br#"{"resourceType":"DeviceAssociation"}"#,
        )
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "Invalid type encountered: DeviceAssociation"
    );
    assert!(
        FHIRRelease::R4
            .empty(AnyResourceType::DeviceAssociation)
            .is_none()
    );
}

/// The JSON is read as the type asked for, not the one it names.
#[test]
fn json_of_another_type_is_refused() {
    let error = FHIRRelease::R4
        .parse(
            AnyResourceType::Patient,
            br#"{"resourceType":"Observation","status":"final","code":{}}"#,
        )
        .unwrap_err();

    assert!(error.to_string().contains("Observation"), "{error}");
}

/// Reading through the release is reading with the release's own type: the
/// same resource, or the same error.
#[test]
fn a_release_reads_what_its_own_resource_type_reads() {
    use haste_fhir_model::r4::generated::resources::ResourceType;

    for json in [
        r#"{"resourceType":"Observation","status":"final","code":{"text":"x"}}"#,
        r#"{"resourceType":"Observation"}"#,
        "not json",
    ] {
        let through_release = FHIRRelease::R4.parse(AnyResourceType::Observation, json.as_bytes());
        let through_type = ResourceType::Observation.deserialize(json);

        assert_eq!(
            through_release
                .map(|r| serde_json::to_string(&r).unwrap())
                .map_err(|e| e.to_string()),
            through_type
                .map(|r| serde_json::to_string(&r).unwrap())
                .map_err(|e| e.to_string()),
        );
    }
}

#[test]
fn an_empty_resource_is_of_its_type_for_every_type_the_release_defines() {
    for resource_type in AnyResourceType::ALL {
        let empty: Option<Resource> = FHIRRelease::R4.empty(*resource_type);

        assert_eq!(
            empty.as_ref().map(MetaValue::fhir_type),
            resource_type
                .defined_in(FHIRRelease::R4)
                .then(|| resource_type.as_ref()),
            "{resource_type:?}"
        );
    }
}

/// Built without the `r5` feature, R5 has no model: nothing is read as it,
/// not even a type it defines.
#[cfg(not(feature = "r5"))]
#[test]
fn a_release_without_a_model_reads_nothing() {
    assert!(FHIRRelease::R5.empty(AnyResourceType::Patient).is_none());
    assert_eq!(
        FHIRRelease::R5
            .parse(AnyResourceType::Patient, br#"{"resourceType":"Patient"}"#)
            .unwrap_err()
            .to_string(),
        "Invalid type encountered: Patient"
    );
}

const PATIENT: &str = r#"{"resourceType":"Patient","id":"p1","active":true}"#;

/// JSON that names its own type is read as the release's resource of it.
#[test]
fn json_that_names_its_type_is_read_as_the_releases_resource() {
    let by_bytes = FHIRRelease::R4.parse_any_type(PATIENT.as_bytes()).unwrap();
    let by_value = FHIRRelease::R4
        .parse_any_type_value(serde_json::from_str(PATIENT).unwrap())
        .unwrap();

    for resource in [by_bytes, by_value] {
        assert_eq!(resource.release(), FHIRRelease::R4);
        assert_eq!(resource.resource_type(), AnyResourceType::Patient);
        assert_eq!(resource.id().as_deref(), Some("p1"));
        assert!(matches!(
            resource.as_r4(),
            Some(R4Resource::Patient(patient)) if patient.id.as_deref() == Some("p1")
        ));
    }
}

/// What follows the resource is not part of it, and a type the release lacks
/// has nothing to be read as.
#[test]
fn json_that_is_not_one_resource_of_the_release_is_refused() {
    for json in [
        r#"{"resourceType":"Patient"} {}"#,
        r#"{"resourceType":"DeviceAssociation"}"#,
        r#"{"id":"p1"}"#,
    ] {
        assert!(
            FHIRRelease::R4.parse_any_type(json.as_bytes()).is_err(),
            "{json}"
        );
    }
    #[cfg(not(feature = "r5"))]
    assert!(FHIRRelease::R5.parse_any_type(PATIENT.as_bytes()).is_err());
}

/// The any-release resource is written, and reflected, as the resource it
/// holds: nothing says it is wrapped.
#[test]
fn a_resource_serializes_and_reflects_as_the_resource_it_holds() {
    let own: R4Resource = serde_json::from_str(PATIENT).unwrap();
    let any = Resource::from(own.clone());

    assert_eq!(
        serde_json::to_string(&any).unwrap(),
        serde_json::to_string(&own).unwrap()
    );
    assert_eq!(any.fields(), own.fields());
    assert_eq!(any.fhir_type(), "Patient");
    assert!(
        any.as_any()
            .downcast_ref::<haste_fhir_model::r4::generated::resources::Patient>()
            .is_some()
    );
    assert!(any.get_field("active").is_some());
}

/// A release's resource comes back out unchanged.
#[test]
fn a_releases_resource_is_taken_back_out() {
    let own: R4Resource = serde_json::from_str(PATIENT).unwrap();
    let mut any = Resource::R4(own.clone());

    assert!(any.as_r4_mut().is_some());
    let back = any.into_r4().unwrap();
    assert_eq!(
        serde_json::to_string(&back).unwrap(),
        serde_json::to_string(&own).unwrap()
    );
}
