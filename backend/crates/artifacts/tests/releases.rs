//! The definitions each release is built with.

use haste_artifacts::search_parameters;
use haste_fhir_model::FHIRRelease;

/// R4's search parameters are Haste Health's own then HL7's, read out of the
/// same embedded files `resources` holds; the subscription backport's five
/// are not searched.
#[test]
fn r4s_search_parameters_are_haste_healths_then_hl7s() {
    let parameters = search_parameters(FHIRRelease::R4);

    // Haste Health's 27, in `search_parameter/` and its folders, then HL7's.
    assert_eq!(parameters.len(), 27 + 1375);
    let url = |index: usize| parameters[index].url.value.as_deref().unwrap_or_default();
    assert!((27..parameters.len()).all(|index| !url(index).starts_with("https://haste.health/")));
    assert!(
        (0..27)
            .filter(|&index| url(index).starts_with("https://haste.health/"))
            .count()
            >= 25
    );
    assert!(parameters.iter().all(|parameter| {
        !parameter
            .url
            .value
            .as_deref()
            .unwrap_or_default()
            .contains("subscriptions-backport")
    }));
}

#[cfg(feature = "r5")]
mod r5 {
    use haste_artifacts::{compartment, resources, search_parameters};
    use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};

    /// R5 is built with HL7's R5 definitions and Haste Health's own, all read
    /// as R5's resources and through the views every release has.
    #[test]
    fn r5_has_hl7s_definitions_and_haste_healths() {
        let resources = resources(FHIRRelease::R5);
        assert!(
            resources
                .iter()
                .all(|resource| resource.release() == FHIRRelease::R5)
        );

        let definitions: Vec<_> = resources
            .iter()
            .filter_map(Resource::as_structure_definition)
            .collect();
        // R5's alone, and Haste Health's.
        assert!(
            definitions
                .iter()
                .any(|sd| sd.type_() == Some("ActorDefinition"))
        );
        assert!(definitions.iter().any(|sd| sd.type_() == Some("Project")));

        let patient = definitions
            .iter()
            .find(|sd| sd.url() == Some("http://hl7.org/fhir/StructureDefinition/Patient"))
            .unwrap();
        let snapshot = patient.snapshot().unwrap();
        assert!(
            snapshot
                .iter()
                .any(|element| element.path() == Some("Patient.link.other"))
        );

        assert!(
            resources
                .iter()
                .filter_map(Resource::as_value_set)
                .any(|value_set| value_set.url()
                    == Some("http://hl7.org/fhir/ValueSet/administrative-gender"))
        );
        assert!(
            resources
                .iter()
                .filter_map(Resource::as_code_system)
                .any(|code_system| code_system.url()
                    == Some("http://hl7.org/fhir/administrative-gender"))
        );
    }

    #[test]
    fn r5_has_its_compartments_and_search_parameters() {
        let patient = compartment(FHIRRelease::R5, AnyResourceType::Patient).unwrap();
        assert!(patient.parameters(AnyResourceType::Observation).is_some());

        assert_eq!(search_parameters(FHIRRelease::R5).len(), 27 + 1239);
    }
}
