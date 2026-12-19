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
    de::{DeserializeOwned, DeserializeSeed, Error},
};

use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
use crate::shared::generated::{FHIRRelease, resources::AnyResourceType};
use std::sync::OnceLock;

/// A value for each release, made the first time it is asked for: what is
/// built once from a release's definitions, such as its compartments.
pub struct PerRelease<T> {
    values: [OnceLock<T>; FHIRRelease::ALL.len()],
}

impl<T> PerRelease<T> {
    #[must_use]
    pub const fn new() -> Self {
        PerRelease {
            values: [const { OnceLock::new() }; FHIRRelease::ALL.len()],
        }
    }

    /// The value of `release`, made by `init` if it is not made yet.
    #[inline]
    pub fn get_or_init(&self, release: FHIRRelease, init: impl FnOnce() -> T) -> &T {
        self.values[release as usize].get_or_init(init)
    }
}

impl<T> Default for PerRelease<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// A resource of any release: the release it is of, and that release's
/// resource.
///
/// Requests, storage and search carry it. It serializes and reflects as the
/// resource it holds. The JSON does not say its release, so it is read
/// through a release: [`FHIRRelease::parse`], or inside what a release reads
/// (a [`Bundle`](crate::Bundle) entry), as the release being read. Read
/// anywhere else it is refused.
///
/// A variant for each release with a model: R4's always, R5's with the `r5`
/// feature. Code outside this module takes a release's resource out with
/// [`Resource::as_r4`] or [`Resource::into_r4`], or matches one of its types
/// (`Resource::R4(r4::Resource::Patient(patient))`), and so reads the same
/// whichever releases the model is built with.
#[derive(Clone, Debug, Reflect, FHIRSerdeSerialize)]
#[fhir_serialize_type = "enum-variant"]
pub enum Resource {
    R4(r4::Resource),
    #[cfg(feature = "r5")]
    R5(r5::Resource),
}

impl Resource {
    /// The release this resource is of.
    #[inline]
    #[must_use]
    pub fn release(&self) -> FHIRRelease {
        match self {
            Resource::R4(_) => FHIRRelease::R4,
            #[cfg(feature = "r5")]
            Resource::R5(_) => FHIRRelease::R5,
        }
    }

    /// The resource's type.
    #[inline]
    #[must_use]
    pub fn resource_type(&self) -> AnyResourceType {
        match self {
            Resource::R4(resource) => resource.resource_type().into(),
            #[cfg(feature = "r5")]
            Resource::R5(resource) => resource.resource_type().into(),
        }
    }

    /// Whether the resource is empty, which a resource never is: it has a
    /// type. Read by what holds a resource, as of any element.
    #[inline]
    #[must_use]
    pub fn empty(&self) -> bool {
        false
    }

    /// The resource's id.
    #[inline]
    #[must_use]
    pub fn id(&self) -> &Option<String> {
        match self {
            Resource::R4(resource) => resource.id(),
            #[cfg(feature = "r5")]
            Resource::R5(resource) => resource.id(),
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
            #[cfg(feature = "r5")]
            Resource::R5(resource) => resource.filter(fields).map(Resource::R5),
        }
    }

    /// The R4 resource this is, or `None` if it is of another release.
    #[inline]
    #[must_use]
    pub fn as_r4(&self) -> Option<&r4::Resource> {
        match self {
            Resource::R4(resource) => Some(resource),
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }

    /// The R4 resource this is, or `None` if it is of another release.
    #[inline]
    #[must_use]
    pub fn as_r4_mut(&mut self) -> Option<&mut r4::Resource> {
        match self {
            Resource::R4(resource) => Some(resource),
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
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
            #[cfg(feature = "r5")]
            resource @ Resource::R5(_) => Err(resource),
        }
    }

    /// The R5 resource this is, or `None` if it is of another release.
    #[cfg(feature = "r5")]
    #[inline]
    #[must_use]
    pub fn as_r5(&self) -> Option<&r5::Resource> {
        match self {
            Resource::R5(resource) => Some(resource),
            Resource::R4(_) => None,
        }
    }

    /// The R5 resource this is, or `None` if it is of another release.
    #[cfg(feature = "r5")]
    #[inline]
    #[must_use]
    pub fn as_r5_mut(&mut self) -> Option<&mut r5::Resource> {
        match self {
            Resource::R5(resource) => Some(resource),
            Resource::R4(_) => None,
        }
    }

    /// The R5 resource this is.
    ///
    /// # Errors
    ///
    /// Returns the resource as it is if it is of another release.
    #[cfg(feature = "r5")]
    // The error is the resource handed back, no larger than what `Ok` holds.
    #[allow(clippy::result_large_err)]
    #[inline]
    pub fn into_r5(self) -> Result<r5::Resource, Resource> {
        match self {
            Resource::R5(resource) => Ok(resource),
            resource @ Resource::R4(_) => Err(resource),
        }
    }
}

impl From<r4::Resource> for Resource {
    #[inline]
    fn from(resource: r4::Resource) -> Self {
        Resource::R4(resource)
    }
}

#[cfg(feature = "r5")]
impl From<r5::Resource> for Resource {
    #[inline]
    fn from(resource: r5::Resource) -> Self {
        Resource::R5(resource)
    }
}

impl FHIRRelease {
    /// The FHIR version the release is: `4.0.1` for R4.
    #[must_use]
    pub const fn version(self) -> &'static str {
        match self {
            FHIRRelease::R4 => "4.0.1",
            FHIRRelease::R5 => "5.0.0",
        }
    }

    /// Whether this build has the release's model. R5's is compiled only with
    /// the `r5` feature.
    #[must_use]
    pub const fn has_model(self) -> bool {
        match self {
            FHIRRelease::R4 => true,
            FHIRRelease::R5 => cfg!(feature = "r5"),
        }
    }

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
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => match r5::ResourceType::try_from(resource_type) {
                Ok(resource_type) => resource_type.deserialize(json).map(Resource::R5),
                Err(_) => Err(not_defined(resource_type)),
            },
            #[cfg(not(feature = "r5"))]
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
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => r5::ResourceType::try_from(resource_type)
                .ok()
                .map(|resource_type| Resource::R5(resource_type.default_resource())),
            #[cfg(not(feature = "r5"))]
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
            // A release's enum is tagged by `resourceType`: serde reads the
            // object, and its `resourceType` picks the variant.
            FHIRRelease::R4 => r4::Resource::deserialize(deserializer).map(Resource::R4),
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => r5::Resource::deserialize(deserializer).map(Resource::R5),
            #[cfg(not(feature = "r5"))]
            FHIRRelease::R5 => Err(D::Error::custom("this build has no R5 model")),
        }
    }
}

/// A resource read inside something a release reads, such as a
/// [`Bundle`](crate::Bundle) entry, is of that release. Read with no release
/// entered, it is refused: the JSON does not say which release it is of.
impl<'de> Deserialize<'de> for Resource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match FHIRRelease::current() {
            Some(release) => DeserializeSeed::deserialize(release, deserializer),
            None => Err(D::Error::custom(
                "a resource is read as a FHIR release, and none is being read",
            )),
        }
    }
}

impl FHIRRelease {
    /// Reads `json` as a `T` of this release: something that holds
    /// resources but has no release of its own, such as a
    /// [`Bundle`](crate::Bundle). Its resources, and the values an extension
    /// of it holds, are this release's.
    ///
    /// # Errors
    ///
    /// Returns an error if `json` is not a valid `T` of the release.
    pub fn parse_as<T: DeserializeOwned>(self, json: &[u8]) -> Result<T, serde_json::Error> {
        let _release = self.enter();
        serde_json::from_slice(json)
    }

    /// [`FHIRRelease::parse_as`] of JSON already parsed into a value.
    ///
    /// # Errors
    ///
    /// Returns an error if `value` is not a valid `T` of the release.
    pub fn parse_value_as<T: DeserializeOwned>(
        self,
        value: serde_json::Value,
    ) -> Result<T, serde_json::Error> {
        let _release = self.enter();
        serde_json::from_value(value)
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
