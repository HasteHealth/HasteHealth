//! What a package install reads of an `ImplementationGuide`: the package it
//! records and the resources it lists.

use crate::Resource;
use crate::r4::generated::resources as r4;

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
            Resource::R4(_) => None,
        }
    }
}

impl ImplementationGuideView for r4::ImplementationGuide {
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
            .flat_map(|definition| &definition.resource)
            .filter_map(|resource| resource.reference.reference.as_ref()?.value.as_deref())
            .collect()
    }
}
