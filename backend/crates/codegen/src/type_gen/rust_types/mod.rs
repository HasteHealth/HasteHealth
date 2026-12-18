use proc_macro2::TokenStream;

use crate::definitions::{Definitions, ResourceTypes, without_unheld_abstract_types};

mod data_types;
pub mod shared;
mod terminology;

pub use shared::{Candidate, Shared};

pub struct GeneratedTypes {
    pub terminology: TokenStream,
    /// For [`GenerationTarget::SharedAcrossReleases`], only the types generated
    /// inside resources: no resource is shared.
    pub resources: TokenStream,
    pub types: TokenStream,
}

/// What one run of the generator is for: which part of a release's model it
/// writes.
#[derive(Clone, Copy)]
pub enum GenerationTarget<'a> {
    /// All of it. The release shares no types with another.
    WholeModel,
    /// What the release does not share. Its modules re-export the shared types.
    OwnToRelease(&'a Shared),
    /// The shared types alone, generated from the oldest release's definitions.
    SharedAcrossReleases(&'a Shared),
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
    generate_target(release, definitions, level, GenerationTarget::WholeModel)
}

/// Generates what `target` names of a release's model: see
/// [`GenerationTarget`]. For
/// [`GenerationTarget::SharedAcrossReleases`], `release` and `definitions` are the oldest release's.
///
/// # Errors
///
/// Returns an error if a definition cannot be read, or terminology or data
/// type generation fails.
pub fn generate_target(
    release: &str,
    definitions: &Definitions,
    level: Option<&'static str>,
    target: GenerationTarget,
) -> Result<GeneratedTypes, String> {
    let structure_definitions = without_unheld_abstract_types(definitions.of_type()?);
    let resource_types = ResourceTypes::new(&structure_definitions);

    let bound = terminology::bound_value_sets(definitions.of_type()?, definitions.of_type()?)?;
    let terminology_types = terminology::generate(release, &bound, target, &resource_types);

    let data_types = data_types::generate(
        release,
        &structure_definitions,
        level,
        &terminology_types.inlined_terminologies,
        &resource_types,
        target,
    )?;

    Ok(GeneratedTypes {
        terminology: terminology_types.tokens,
        resources: data_types.resources,
        types: data_types.types,
    })
}
