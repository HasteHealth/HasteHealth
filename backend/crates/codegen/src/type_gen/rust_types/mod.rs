use proc_macro2::TokenStream;

use crate::definitions::{Definitions, ResourceTypes};

mod data_types;
pub mod shared;
mod terminology;

pub use shared::{Candidate, Shared};

pub struct GeneratedTypes {
    pub terminology: TokenStream,
    /// Empty for [`Part::Shared`]: no resource is shared.
    pub resources: TokenStream,
    pub types: TokenStream,
}

/// Which part of a release's model to generate.
#[derive(Clone, Copy)]
pub enum Part<'a> {
    /// All of it. The release shares no types with another.
    Everything,
    /// What the release does not share. Its modules re-export the shared types.
    Release(&'a Shared),
    /// The shared types alone, generated from the oldest release's definitions.
    Shared(&'a Shared),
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
    generate_part(release, definitions, level, Part::Everything)
}

/// Generates one part of a release's model: see [`Part`]. For
/// [`Part::Shared`], `release` and `definitions` are the oldest release's.
///
/// # Errors
///
/// Returns an error if a definition cannot be read, or terminology or data
/// type generation fails.
pub fn generate_part(
    release: &str,
    definitions: &Definitions,
    level: Option<&'static str>,
    part: Part,
) -> Result<GeneratedTypes, String> {
    let structure_definitions = definitions.of_type()?;
    let resource_types = ResourceTypes::new(&structure_definitions);

    let bound = terminology::bound_value_sets(definitions.of_type()?, definitions.of_type()?)?;
    let terminology_types = terminology::generate(release, &bound, part, &resource_types);

    let data_types = data_types::generate(
        release,
        &structure_definitions,
        level,
        &terminology_types.inlined_terminologies,
        &resource_types,
        part,
    )?;

    Ok(GeneratedTypes {
        terminology: terminology_types.tokens,
        resources: data_types.resources,
        types: data_types.types,
    })
}
