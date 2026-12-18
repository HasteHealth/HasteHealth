//! What a package install reads of an `ImplementationGuide`: the package it
//! records and the resources it lists.

use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
use crate::views::Items;

/// What is read of an `ImplementationGuide`, of any release.
///
/// Each release's `ImplementationGuide` is one, and
/// [`Resource::as_implementation_guide`] answers with it.
pub trait ImplementationGuideView: Send + Sync {
    /// The package's name: `hl7.fhir.us.core`.
    fn package_id(&self) -> Option<&str>;
    fn version(&self) -> Option<&str>;
    fn title(&self) -> Option<&str>;
    /// The reference of each resource `definition.resource` lists, as
    /// written: `StructureDefinition/us-core-patient`.
    fn resource_references(&self) -> Vec<&str>;
}

impl Resource {
    /// This resource read as an `ImplementationGuide`, or `None` if it is
    /// another type.
    #[must_use]
    pub fn as_implementation_guide(&self) -> Option<&dyn ImplementationGuideView> {
        match self {
            Resource::R4(r4::Resource::ImplementationGuide(guide)) => Some(guide),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::ImplementationGuide(guide)) => Some(guide),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `ImplementationGuide`, written once: each release names the elements
/// alike.
macro_rules! implementation_guide_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            impl ImplementationGuideView for $r::ImplementationGuide {
                fn package_id(&self) -> Option<&str> {
                    self.packageId.value.as_deref()
                }

                fn version(&self) -> Option<&str> {
                    self.version.as_ref()?.value.as_deref()
                }

                fn title(&self) -> Option<&str> {
                    self.title.as_ref()?.value.as_deref()
                }

                fn resource_references(&self) -> Vec<&str> {
                    self.definition
                        .iter()
                        // R5 lets a definition list no resource.
                        .flat_map(|definition| definition.resource.items())
                        .filter_map(|resource| {
                            resource.reference.reference.as_ref()?.value.as_deref()
                        })
                        .collect()
                }
            }
        };
    };
}

implementation_guide_views!(R4, r4);
#[cfg(feature = "r5")]
implementation_guide_views!(R5, r5);
