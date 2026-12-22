//! The resources every release defines alike: Haste Health's own and
//! `Binary`.
//!
//! Each is one struct, the same in every release, which each release's
//! `Resource` holds in a variant of its name. Code that serves every release
//! takes one out of a [`Resource`] of any release
//! ([`Resource::as_version_agnostic`], `User::try_from(resource)`), and puts
//! one in as the release of the project it is for ([`FHIRRelease::resource`]).
//! `cargo codegen types` implements [`VersionAgnosticResource`] and
//! `TryFrom<Resource>` for each resource `shared-types.json` lists.

use crate::Resource;
use crate::shared::generated::FHIRRelease;

/// A resource every release defines alike, held by a [`Resource`] of any
/// release.
pub trait VersionAgnosticResource: Sized {
    /// The resource `resource` holds, if it is of this type.
    fn of(resource: &Resource) -> Option<&Self>;

    /// The resource `resource` holds, if it is of this type.
    fn of_mut(resource: &mut Resource) -> Option<&mut Self>;

    /// This resource as one of `release`. `None` if the release has no model.
    fn into_release(self, release: FHIRRelease) -> Option<Resource>;
}

impl Resource {
    /// The resource this holds as `T`, a resource every release defines
    /// alike, or `None` if it is of another type.
    #[inline]
    #[must_use]
    pub fn as_version_agnostic<T: VersionAgnosticResource>(&self) -> Option<&T> {
        T::of(self)
    }

    /// The resource this holds as `T`, a resource every release defines
    /// alike, or `None` if it is of another type.
    #[inline]
    #[must_use]
    pub fn as_version_agnostic_mut<T: VersionAgnosticResource>(&mut self) -> Option<&mut T> {
        T::of_mut(self)
    }
}

impl FHIRRelease {
    /// `resource`, which every release defines alike, as a resource of this
    /// release. `None` if the release has no model.
    #[inline]
    #[must_use]
    pub fn resource<T: VersionAgnosticResource>(self, resource: T) -> Option<Resource> {
        resource.into_release(self)
    }
}
