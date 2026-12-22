//! Each FHIR release has its own `ResourceType`, with the release's types and
//! no others. `AnyResourceType` is the types of every release together, each
//! knowing which releases define it.

use haste_fhir_model::r4::generated::resources::{Resource, ResourceType};
use haste_fhir_model::shared::generated::FHIRRelease;
use haste_fhir_model::shared::generated::resources::AnyResourceType;
use haste_reflect::MetaValue;

#[test]
fn a_resource_type_knows_the_releases_that_define_it() {
    let defined = |resource_type: AnyResourceType| {
        (
            resource_type.defined_in(FHIRRelease::R4),
            resource_type.defined_in(FHIRRelease::R5),
        )
    };

    assert_eq!(defined(AnyResourceType::Patient), (true, true));
    // New in R5, and dropped by it.
    assert_eq!(defined(AnyResourceType::DeviceAssociation), (false, true));
    assert_eq!(defined(AnyResourceType::CatalogEntry), (true, false));
    // Haste Health's own resources are the same in every release.
    for ours in [
        AnyResourceType::Membership,
        AnyResourceType::Project,
        AnyResourceType::AccessPolicyV3,
        AnyResourceType::ViewDefinition,
    ] {
        assert_eq!(defined(ours), (true, true), "{ours:?}");
    }
}

#[test]
fn a_name_is_read_for_a_release_that_defines_the_type() {
    assert!(AnyResourceType::parse_any_release("DeviceAssociation").is_ok());
    assert!(AnyResourceType::parse(FHIRRelease::R5, "DeviceAssociation").is_ok());

    let error = AnyResourceType::parse(FHIRRelease::R4, "DeviceAssociation").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid resource type: DeviceAssociation"
    );
    // The same as a name that is no resource type.
    assert_eq!(
        AnyResourceType::parse(FHIRRelease::R4, "Nonsense")
            .unwrap_err()
            .to_string(),
        "Invalid resource type: Nonsense"
    );

    assert_eq!(
        AnyResourceType::parse(FHIRRelease::R4, "Patient").unwrap(),
        AnyResourceType::Patient
    );
}

/// What belongs to no one project reads the types of every release, and says
/// so: R5 added `DeviceAssociation` and dropped R4's `CatalogEntry`.
#[test]
fn a_name_is_read_for_any_release_by_saying_so() {
    assert_eq!(
        AnyResourceType::parse_any_release("DeviceAssociation").unwrap(),
        AnyResourceType::DeviceAssociation
    );
    assert_eq!(
        AnyResourceType::parse_any_release("CatalogEntry").unwrap(),
        AnyResourceType::CatalogEntry
    );
    assert_eq!(
        AnyResourceType::parse_any_release("Nonsense")
            .unwrap_err()
            .to_string(),
        "Invalid resource type: Nonsense"
    );
}

/// R4's own type reads R4's names and no other release's, so nothing that
/// holds one has to ask whether R4 defines it.
#[test]
fn r4s_resource_type_has_r4s_types_only() {
    assert_eq!(
        ResourceType::try_from("Patient").unwrap(),
        ResourceType::Patient
    );
    assert_eq!(
        ResourceType::try_from("DeviceAssociation")
            .unwrap_err()
            .to_string(),
        "Invalid resource type: DeviceAssociation"
    );

    // Each has a resource: reading one and an empty one always answer.
    for name in ResourceType::NAMES {
        let resource_type = ResourceType::try_from(*name).unwrap();
        assert_eq!(resource_type.default_resource().fhir_type(), *name);
    }
    let patient = ResourceType::Patient.deserialize(br#"{"resourceType":"Patient"}"#);
    assert!(matches!(patient, Ok(Resource::Patient(_))));
}

/// To every release's type always succeeds and keeps the name. Back is where a
/// type is asked whether R4 defines it.
#[test]
fn r4s_resource_type_converts_to_and_from_every_releases() {
    let r4 = AnyResourceType::of(FHIRRelease::R4);

    assert_eq!(r4.len(), ResourceType::NAMES.len());
    assert!(r4.is_sorted());

    for any in AnyResourceType::ALL {
        match ResourceType::try_from(*any) {
            Ok(resource_type) => {
                assert!(any.defined_in(FHIRRelease::R4), "{any:?}");
                assert_eq!(resource_type.as_ref(), any.as_ref());
                assert_eq!(AnyResourceType::from(resource_type), *any);
            }
            Err(error) => {
                assert!(!any.defined_in(FHIRRelease::R4), "{any:?}");
                assert_eq!(
                    error.to_string(),
                    format!("Invalid resource type: {}", any.as_ref())
                );
            }
        }
        assert_eq!(any.defined_in(FHIRRelease::R4), r4.contains(any), "{any:?}");
    }

    assert!(ResourceType::try_from(AnyResourceType::DeviceAssociation).is_err());
    assert_eq!(
        ResourceType::try_from(AnyResourceType::CatalogEntry).unwrap(),
        ResourceType::CatalogEntry
    );
}

/// A release's types are the ones that say it defines them.
#[test]
fn a_release_lists_the_types_it_defines() {
    for release in FHIRRelease::ALL {
        let defined: Vec<AnyResourceType> = AnyResourceType::ALL
            .iter()
            .copied()
            .filter(|resource_type| resource_type.defined_in(*release))
            .collect();

        assert_eq!(AnyResourceType::of(*release), defined, "{release:?}");
    }

    let r5 = AnyResourceType::of(FHIRRelease::R5);
    assert!(r5.contains(&AnyResourceType::DeviceAssociation));
    assert!(!r5.contains(&AnyResourceType::CatalogEntry));
}
