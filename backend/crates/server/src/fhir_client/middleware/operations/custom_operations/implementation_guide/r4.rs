//! R4's `ImplementationGuide` recording an installed package.

use haste_fhir_model::{
    r4::generated::resources::{
        self as r4, ImplementationGuideDefinition, ImplementationGuideDefinitionResource,
        ImplementationGuideDefinitionResourceExampleTypeChoice,
    },
    types::{FHIRBoolean, Reference},
};

/// The record's `definition`, listing `resources`.
fn definition(
    resources: Vec<ImplementationGuideDefinitionResource>,
) -> ImplementationGuideDefinition {
    ImplementationGuideDefinition {
        resource: resources,
        ..Default::default()
    }
}

/// One resource the record lists. R4 says whether it is an example in
/// `example[x]`.
fn definition_resource(
    reference: Box<Reference>,
    example: bool,
) -> ImplementationGuideDefinitionResource {
    ImplementationGuideDefinitionResource {
        reference,
        example: Some(
            ImplementationGuideDefinitionResourceExampleTypeChoice::Boolean(Box::new(
                FHIRBoolean {
                    value: Some(example),
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    }
}

super::release_package_record!(r4, R4);
