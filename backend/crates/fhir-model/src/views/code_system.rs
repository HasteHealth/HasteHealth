use super::ConceptDesignation;
use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
use crate::shared::generated::{
    terminology::{BoundCode, CodesystemContentMode},
    types::{FHIRCode, FHIRString},
};

/// What is read of a `CodeSystem`, of any release: its concepts, to expand a
/// value set that includes it.
///
/// Each release's `CodeSystem` is one, and [`Resource::as_code_system`]
/// answers with it.
pub trait CodeSystemView: Send + Sync {
    fn url(&self) -> Option<&str>;
    fn version(&self) -> Option<&str>;
    /// How much of the system's content the resource holds.
    fn content(&self) -> &BoundCode<CodesystemContentMode>;
    /// Its top-level concepts, in order.
    fn concepts(&self) -> Vec<&dyn CodeSystemConceptView>;
}

/// What is read of one concept of a `CodeSystem`, of any release.
pub trait CodeSystemConceptView: Send + Sync {
    fn code(&self) -> &FHIRCode;
    fn display(&self) -> Option<&FHIRString>;
    /// Copies of its designations, or `None` when it lists none.
    fn designations(&self) -> Option<Vec<ConceptDesignation>>;
    /// The concepts nested in it, in order, or `None` when it lists none.
    fn concepts(&self) -> Option<Vec<&dyn CodeSystemConceptView>>;
}

impl Resource {
    /// This resource read as a `CodeSystem`, or `None` if it is another type.
    #[must_use]
    pub fn as_code_system(&self) -> Option<&dyn CodeSystemView> {
        match self {
            Resource::R4(r4::Resource::CodeSystem(code_system)) => Some(code_system),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::CodeSystem(code_system)) => Some(code_system),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `CodeSystem`, written once: each release names the elements
/// alike.
macro_rules! code_system_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            fn release_concepts(
                concepts: &[$r::CodeSystemConcept],
            ) -> Vec<&dyn CodeSystemConceptView> {
                concepts
                    .iter()
                    .map(|concept| concept as &dyn CodeSystemConceptView)
                    .collect()
            }

            impl CodeSystemView for $r::CodeSystem {
                fn url(&self) -> Option<&str> {
                    self.url.as_ref()?.value.as_deref()
                }

                fn version(&self) -> Option<&str> {
                    self.version.as_ref()?.value.as_deref()
                }

                fn content(&self) -> &BoundCode<CodesystemContentMode> {
                    &self.content
                }

                fn concepts(&self) -> Vec<&dyn CodeSystemConceptView> {
                    release_concepts(self.concept.as_deref().unwrap_or_default())
                }
            }

            impl CodeSystemConceptView for $r::CodeSystemConcept {
                fn code(&self) -> &FHIRCode {
                    &self.code
                }

                fn display(&self) -> Option<&FHIRString> {
                    self.display.as_deref()
                }

                fn designations(&self) -> Option<Vec<ConceptDesignation>> {
                    self.designation.as_ref().map(|designations| {
                        designations
                            .iter()
                            .map(|designation| ConceptDesignation {
                                id: designation.id.clone(),
                                extension: designation.extension.clone(),
                                modifier_extension: designation.modifierExtension.clone(),
                                language: designation.language.clone(),
                                use_: designation.use_.clone(),
                                value: designation.value.clone(),
                            })
                            .collect()
                    })
                }

                fn concepts(&self) -> Option<Vec<&dyn CodeSystemConceptView>> {
                    self.concept.as_deref().map(release_concepts)
                }
            }
        };
    };
}

code_system_views!(R4, r4);
#[cfg(feature = "r5")]
code_system_views!(R5, r5);
