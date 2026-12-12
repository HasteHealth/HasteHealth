//! What the server embeds comes from two places: the FHIR release's own
//! directory, and `artifacts/haste`, where Haste Health's definitions live
//! because they belong to no release.

use haste_artifacts::{ARTIFACT_RESOURCES, R4_SEARCH_PARAMETERS};
use haste_fhir_model::r4::generated::resources::{Resource, ResourceType};

fn embedded(resource_type: ResourceType, id: &str) -> bool {
    ARTIFACT_RESOURCES.iter().any(|resource| {
        resource.resource_type() == resource_type && resource.id().as_deref() == Some(id)
    })
}

#[test]
fn haste_health_and_hl7_definitions_are_both_embedded() {
    for id in ["Membership", "AccessPolicyV3", "ViewDefinition", "Patient"] {
        assert!(
            embedded(ResourceType::StructureDefinition, id),
            "the {id} StructureDefinition"
        );
    }
    assert!(embedded(
        ResourceType::OperationDefinition,
        "haste-health-smart-launch"
    ));

    // The operations only the TypeScript packages use are left out.
    assert!(!embedded(
        ResourceType::OperationDefinition,
        "haste-health-deploy-operation"
    ));
}

#[test]
fn haste_health_search_parameters_come_before_hl7s() {
    let bases = |resource_type: &str| {
        R4_SEARCH_PARAMETERS.iter().position(|parameter| {
            parameter
                .base
                .iter()
                .any(|base| base.as_str() == Some(resource_type))
        })
    };

    let (ours, hl7s) = (
        bases("Membership").expect("a Membership parameter"),
        bases("Observation").expect("an Observation parameter"),
    );
    assert!(ours < hl7s);

    assert!(
        ARTIFACT_RESOURCES
            .iter()
            .any(|resource| matches!(resource, Resource::SearchParameter(_)))
    );
}
