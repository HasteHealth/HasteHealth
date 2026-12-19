//! R5's `ImplementationGuide` recording an installed package. R5 lists the
//! record's resources optionally, and says whether one is an example in
//! `isExample`, where R4 has `example[x]`.

use haste_fhir_model::{
    r5::generated::resources::{
        self as r5, ImplementationGuideDefinition, ImplementationGuideDefinitionResource,
    },
    types::{FHIRBoolean, Reference},
};

/// The record's `definition`, listing `resources`.
fn definition(
    resource: Vec<ImplementationGuideDefinitionResource>,
) -> ImplementationGuideDefinition {
    ImplementationGuideDefinition {
        resource: Some(resource),
        ..Default::default()
    }
}

/// One resource the record lists.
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
