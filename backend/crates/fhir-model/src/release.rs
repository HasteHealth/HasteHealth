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

use haste_fhir_serialization_json::{derive::FHIRSerdeSerialize, errors::DeserializeError};
use haste_reflect::{MetaValue, derive::Reflect};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, Error},
};

use crate::r4::generated::resources as r4;
use crate::shared::generated::{FHIRRelease, resources::AnyResourceType};

/// A resource of any release: the release it is of, and that release's
/// resource.
///
/// Requests, storage and search carry it. It serializes and reflects as the
/// resource it holds. It is not read from JSON on its own, since the JSON
/// does not say its release: [`FHIRRelease::parse`] reads it.
///
/// R4 is the one release with a model, so it is the one variant for now.
/// Code outside this module takes a release's resource out with
/// [`Resource::as_r4`] or [`Resource::into_r4`], or matches one of its types
/// (`Resource::R4(r4::Resource::Patient(patient))`), and so reads the same
/// whichever releases the model is built with.
#[derive(Clone, Debug, Reflect, FHIRSerdeSerialize)]
#[fhir_serialize_type = "enum-variant"]
pub enum Resource {
    R4(r4::Resource),
}

impl Resource {
    /// The release this resource is of.
    #[inline]
    #[must_use]
    pub fn release(&self) -> FHIRRelease {
        match self {
            Resource::R4(_) => FHIRRelease::R4,
        }
    }

    /// The resource's type.
    #[inline]
    #[must_use]
    pub fn resource_type(&self) -> AnyResourceType {
        match self {
            Resource::R4(resource) => resource.resource_type().into(),
        }
    }

    /// The resource's id.
    #[inline]
    #[must_use]
    pub fn id(&self) -> &Option<String> {
        match self {
            Resource::R4(resource) => resource.id(),
        }
    }

    /// Keeps `id`, `meta`, the mandatory elements and the elements named in
    /// `fields`.
    ///
    /// # Errors
    ///
    /// Returns [`r4::FilterFieldsError::UnknownField`] if `fields` names an
    /// element this resource does not have.
    #[inline]
    pub fn filter(self, fields: &[&str]) -> Result<Resource, r4::FilterFieldsError> {
        match self {
            Resource::R4(resource) => resource.filter(fields).map(Resource::R4),
        }
    }

    /// The R4 resource this is, or `None` if it is of another release.
    #[inline]
    #[must_use]
    pub fn as_r4(&self) -> Option<&r4::Resource> {
        match self {
            Resource::R4(resource) => Some(resource),
        }
    }

    /// The R4 resource this is, or `None` if it is of another release.
    #[inline]
    #[must_use]
    pub fn as_r4_mut(&mut self) -> Option<&mut r4::Resource> {
        match self {
            Resource::R4(resource) => Some(resource),
        }
    }

    /// The R4 resource this is.
    ///
    /// # Errors
    ///
    /// Returns the resource as it is if it is of another release.
    // The error is the resource handed back, no larger than what `Ok` holds.
    #[allow(clippy::result_large_err)]
    #[inline]
    pub fn into_r4(self) -> Result<r4::Resource, Resource> {
        match self {
            Resource::R4(resource) => Ok(resource),
        }
    }
}

impl From<r4::Resource> for Resource {
    #[inline]
    fn from(resource: r4::Resource) -> Self {
        Resource::R4(resource)
    }
}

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
                Ok(resource_type) => resource_type.deserialize(json).map(Resource::R4),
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
                .map(|resource_type| Resource::R4(resource_type.default_resource())),
            FHIRRelease::R5 => None,
        }
    }
}

/// Reads a resource of this release from JSON that names its own type: the
/// `resourceType` says which of the release's types to read.
///
/// For JSON whose type is not known beforehand, such as a file or the body
/// of a response. Where the type is known, [`FHIRRelease::parse`] is faster:
/// it does not look for `resourceType` first.
impl<'de> DeserializeSeed<'de> for FHIRRelease {
    type Value = Resource;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Resource, D::Error> {
        match self {
            // R4's enum is tagged by `resourceType`: serde reads the object,
            // and its `resourceType` picks the variant.
            FHIRRelease::R4 => r4::Resource::deserialize(deserializer).map(Resource::R4),
            FHIRRelease::R5 => Err(D::Error::custom("the model has no R5 resources")),
        }
    }
}

impl FHIRRelease {
    /// Reads `json`, the bytes of JSON text, as whichever of this release's
    /// resource types its `resourceType` names. Where the type is known,
    /// [`FHIRRelease::parse`] is faster.
    ///
    /// # Errors
    ///
    /// Returns an error if `json` is not a valid resource of the release.
    pub fn parse_any_type(self, json: &[u8]) -> Result<Resource, serde_json::Error> {
        // `serde_json::from_slice` with the release as the seed: it has no
        // seeded form, and `Resource` has no `Deserialize`.
        let mut deserializer = serde_json::Deserializer::from_slice(json);
        let resource = DeserializeSeed::deserialize(self, &mut deserializer)?;
        deserializer.end()?;
        Ok(resource)
    }

    /// [`FHIRRelease::parse_any_type`] of JSON already parsed into a value.
    ///
    /// # Errors
    ///
    /// Returns an error if `value` is not a valid resource of the release.
    pub fn parse_any_type_value(
        self,
        value: serde_json::Value,
    ) -> Result<Resource, serde_json::Error> {
        DeserializeSeed::deserialize(self, value)
    }
}

/// The release has no resource to read the type as: it does not define the
/// type, or it has no model.
#[cold]
fn not_defined(resource_type: AnyResourceType) -> DeserializeError {
    DeserializeError::InvalidType(resource_type.as_ref().to_string())
}
