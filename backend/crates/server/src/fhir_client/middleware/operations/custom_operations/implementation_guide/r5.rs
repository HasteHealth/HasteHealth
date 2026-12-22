//! R5's `ImplementationGuide` recording an installed package.

use haste_fhir_model::{
    r5::generated::resources::{
        self as r5, ImplementationGuideDefinition, ImplementationGuideDefinitionResource,
    },
    types::{FHIRBoolean, Reference},
};

/// The record's `definition`, listing `resources`.
fn definition(
    resources: Vec<ImplementationGuideDefinitionResource>,
) -> ImplementationGuideDefinition {
    ImplementationGuideDefinition {
        resource: Some(resources),
        ..Default::default()
    }
}

/// One resource the record lists. R5 says whether it is an example in
/// `isExample`.
fn definition_resource(
    reference: Box<Reference>,
    example: bool,
) -> ImplementationGuideDefinitionResource {
    ImplementationGuideDefinitionResource {
        reference,
        isExample: Some(Box::new(FHIRBoolean {
            value: Some(example),
            ..Default::default()
        })),
        ..Default::default()
    }
}

super::release_package_record!(r5, R5);
