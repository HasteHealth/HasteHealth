//! Reading a resource as a FHIR release.
//!
//! A resource is read as the release of the project it belongs to, so reading
//! starts from the release: [`FHIRRelease::parse`] answers with the release's own
//! resource. What names the type is an [`AnyResourceType`], the resource types
//! of every release, since the caller is code that serves every release: it
//! has the type from a URL or a stored row before it knows the release's own
//! `ResourceType`.
//!
//! `FHIRRelease` is a `Copy` enum and each function here is a `match` on it: a
//! call is a jump, with no dynamic dispatch, and a release added to the model
//! does not compile here until it is given an arm.

use haste_fhir_serialization_json::errors::DeserializeError;

use crate::r4::generated::resources as r4;
use crate::shared::generated::{FHIRRelease, resources::AnyResourceType};

/// A resource of any release.
///
/// R4 is the one release with a model, so this is R4's resource for now.
pub type Resource = r4::Resource;

impl FHIRRelease {
    /// Reads `json` as this release's resource of `resource_type`.
    ///
    /// The type comes from outside the JSON: the URL of a create or an
    /// update, or the column a stored resource is read with. The JSON is
    /// read straight into the type's struct, with no pass over it to find
    /// its `resourceType` first.
    ///
    /// # Errors
    ///
    /// Returns a `DeserializeError` if the release does not define the type,
    /// or `json` is not a valid resource of it.
    #[inline]
    pub fn parse(
        self,
        resource_type: AnyResourceType,
        json: &[u8],
    ) -> Result<Resource, DeserializeError> {
        match self {
            FHIRRelease::R4 => match r4::ResourceType::try_from(resource_type) {
                Ok(resource_type) => resource_type.deserialize(json),
                Err(_) => Err(not_defined(resource_type)),
            },
            FHIRRelease::R5 => Err(not_defined(resource_type)),
        }
    }

    /// This release's resource of `resource_type` with nothing set, as
    /// `Default` gives it, or `None` if the release does not define the type.
    ///
    /// It stands in for a resource in memory. Its required elements are empty
    /// too and are left out when it is written as JSON, so what it serializes
    /// to does not read back as the type.
    #[inline]
    #[must_use]
    pub fn empty(self, resource_type: AnyResourceType) -> Option<Resource> {
        match self {
            FHIRRelease::R4 => r4::ResourceType::try_from(resource_type)
                .ok()
                .map(r4::ResourceType::default_resource),
            FHIRRelease::R5 => None,
        }
    }
}

/// The release has no resource to read the type as: it does not define the
/// type, or it has no model.
#[cold]
fn not_defined(resource_type: AnyResourceType) -> DeserializeError {
    DeserializeError::InvalidType(resource_type.as_ref().to_string())
}
