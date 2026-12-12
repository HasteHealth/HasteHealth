//! `ResourceType` is one type for every FHIR release: the resource types of
//! all of them, each knowing which releases define it.

use std::any::TypeId;

use haste_fhir_model::r4::generated::resources::{Resource, ResourceType as R4ResourceType};
use haste_fhir_model::shared::generated::Release;
use haste_fhir_model::shared::generated::resources::ResourceType;

#[test]
fn a_releases_resource_type_is_the_shared_one() {
    assert_eq!(TypeId::of::<R4ResourceType>(), TypeId::of::<ResourceType>());
    assert_eq!(ResourceType::NAMES.len(), ResourceType::ALL.len());
}

#[test]
fn a_resource_type_knows_the_releases_that_define_it() {
    let defined = |resource_type: ResourceType| {
        (
            resource_type.defined_in(Release::R4),
            resource_type.defined_in(Release::R5),
        )
    };

    assert_eq!(defined(ResourceType::Patient), (true, true));
    // New in R5, and dropped by it.
    assert_eq!(defined(ResourceType::DeviceAssociation), (false, true));
    assert_eq!(defined(ResourceType::CatalogEntry), (true, false));
    // Haste Health's own resources are the same in every release.
    for ours in [
        ResourceType::Membership,
        ResourceType::Project,
        ResourceType::AccessPolicyV3,
        ResourceType::ViewDefinition,
    ] {
        assert_eq!(defined(ours), (true, true), "{ours:?}");
    }
}

#[test]
fn a_name_is_read_for_a_release_that_defines_the_type() {
    assert!(ResourceType::try_from("DeviceAssociation").is_ok());
    assert!(ResourceType::parse(Release::R5, "DeviceAssociation").is_ok());

    let error = ResourceType::parse(Release::R4, "DeviceAssociation").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid resource type: DeviceAssociation"
    );
    // The same as a name that is no resource type.
    assert_eq!(
        ResourceType::parse(Release::R4, "Nonsense")
            .unwrap_err()
            .to_string(),
        "Invalid resource type: Nonsense"
    );

    assert_eq!(
        ResourceType::parse(Release::R4, "Patient").unwrap(),
        ResourceType::Patient
    );
}

/// R4's types are the ones R4 has a resource for, in the order they had
/// before the other releases' types joined them.
#[test]
fn r4s_resource_types_are_the_ones_r4_has_a_resource_for() {
    let r4: Vec<ResourceType> = ResourceType::of(Release::R4).collect();

    assert!(r4.is_sorted());
    for resource_type in ResourceType::ALL {
        assert_eq!(
            resource_type.default_resource().is_some(),
            r4.contains(resource_type),
            "{resource_type:?}"
        );
    }

    let patient = ResourceType::Patient.deserialize(r#"{"resourceType":"Patient"}"#);
    assert!(matches!(patient, Ok(Resource::Patient(_))));

    // R4 has no resource to read one of R5's types as.
    let error = ResourceType::DeviceAssociation
        .deserialize(r#"{"resourceType":"DeviceAssociation"}"#)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid type encountered: DeviceAssociation"
    );
}
