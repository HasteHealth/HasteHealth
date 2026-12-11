use proc_macro2::TokenStream;

use crate::definitions::{Definitions, ResourceTypes};

mod data_types;
mod terminology;

pub struct GeneratedTypes {
    pub terminology: TokenStream,
    pub resources: TokenStream,
    pub types: TokenStream,
}

/// Generates the Rust types for a release from its definitions: the
/// `StructureDefinition`, `ValueSet` and `CodeSystem` resources in
/// `definitions`.
///
/// `release` is the module of the model the types are generated into (`r4`).
/// `level` restricts the structs to one tier (`"primitive-type"`,
/// `"complex-type"` or `"resource"`); `None` generates every tier.
///
/// # Errors
///
/// Returns an error if a definition cannot be read, or terminology or data
/// type generation fails.
pub fn generate(
    release: &str,
    definitions: &Definitions,
    level: Option<&'static str>,
) -> Result<GeneratedTypes, String> {
    let structure_definitions = definitions.of_type()?;
    let resource_types = ResourceTypes::new(&structure_definitions);

    let terminology_types = terminology::generate(
        release,
        definitions.of_type()?,
        definitions.of_type()?,
        &resource_types,
    )?;

    let data_types = data_types::generate(
        &structure_definitions,
        level,
        &terminology_types.inlined_terminologies,
        &resource_types,
    )?;

    Ok(GeneratedTypes {
        terminology: terminology_types.tokens,
        resources: data_types.resources,
        types: data_types.types,
    })
}
