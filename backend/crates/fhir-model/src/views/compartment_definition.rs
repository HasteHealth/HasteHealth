//! What is read of a `CompartmentDefinition`: which resource types are in a
//! compartment, and the search parameters that place one there.

use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;

/// What is read of a `CompartmentDefinition`, of any release.
///
/// Each release's `CompartmentDefinition` is one, and
/// [`Resource::as_compartment_definition`] answers with it.
pub trait CompartmentDefinitionView: Send + Sync {
    /// The compartment's type: `Patient`, `Encounter`, `RelatedPerson`,
    /// `Practitioner` or `Device`.
    fn code(&self) -> Option<&str>;
    /// Each resource type it lists, in order, with the codes of the search
    /// parameters that place a resource of that type in the compartment. A
    /// type listed with none is not in it.
    fn members(&self) -> Vec<(&str, Vec<&str>)>;
}

impl Resource {
    /// This resource read as a `CompartmentDefinition`, or `None` if it is
    /// another type.
    #[must_use]
    pub fn as_compartment_definition(&self) -> Option<&dyn CompartmentDefinitionView> {
        match self {
            Resource::R4(r4::Resource::CompartmentDefinition(definition)) => Some(definition),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::CompartmentDefinition(definition)) => Some(definition),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `CompartmentDefinition`, written once: each release names the elements
/// alike.
macro_rules! compartment_definition_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            impl CompartmentDefinitionView for $r::CompartmentDefinition {
                fn code(&self) -> Option<&str> {
                    self.code.as_str()
                }

                fn members(&self) -> Vec<(&str, Vec<&str>)> {
                    self.resource
                        .iter()
                        .flatten()
                        .filter_map(|member| {
                            Some((
                                member.code.as_str()?,
                                member
                                    .param
                                    .iter()
                                    .flatten()
                                    .filter_map(|parameter| parameter.value.as_deref())
                                    .collect(),
                            ))
                        })
                        .collect()
                }
            }
        };
    };
}

compartment_definition_views!(R4, r4);
#[cfg(feature = "r5")]
compartment_definition_views!(R5, r5);
