//! The FHIR data model.
//!
//! The modules at the root are the same in every FHIR version: the data
//! types every version defines the same way ([`shared`]), the date and time
//! primitives ([`datetime`]), downcasts of reflected values ([`conversion`])
//! and, behind features, the Postgres encodings (`sqlx`) and the proptest
//! strategies (`strategies`). [`r4`] holds the rest of the generated R4 model,
//! and re-exports the shared types. `r5` holds R5's, compiled with the `r5`
//! feature: a release after the oldest is built only when asked for.
//!
//! Code that serves every version reads a resource through its [`FHIRRelease`]:
//! [`FHIRRelease::parse`] reads JSON as the release's resource of an
//! [`AnyResourceType`]. It names [`Resource`] by its path here and the issue
//! codes as [`terminology::IssueType`], which name no version: a resource of
//! any release, and the issue codes of every release. A shared data type is
//! under [`types`], and what it reads of a resource every release defines,
//! such as a `SearchParameter`, is a view under [`views`]. A resource every
//! release defines alike (Haste Health's own, and `Binary`) is one struct, a
//! [`VersionAgnosticResource`]: [`Resource::as_version_agnostic`] reads one
//! out of a resource of any release, and [`FHIRRelease::resource`] puts one
//! in.

mod bundle;
pub mod conversion;
pub mod datetime;
mod parameters;
pub mod r4;
#[cfg(feature = "r5")]
pub mod r5;
mod release;
pub mod shared;
mod version_agnostic_resource;
pub mod views;

pub use bundle::{Bundle, BundleEntry, BundleEntryResponse, BundleLink, BundleSignature};
pub use parameters::{ParameterValue, Parameters, ParametersParameter};
pub use release::{PerRelease, Resource};
pub use shared::generated::FHIRRelease;
pub use shared::generated::resources::{AnyResourceType, ResourceTypeError};
/// `BoundCode`, `ValueSetDef` and the value sets every release shares. A
/// release's own value sets are under its module (`r4::generated::terminology`).
pub use shared::generated::terminology;
/// The data types every release shares: the primitives, and complex types
/// such as `Coding`, `Reference` and `Meta`. A release's own data types are
/// under its module (`r4::generated::types`).
pub use shared::generated::types;
pub use version_agnostic_resource::VersionAgnosticResource;
#[cfg(feature = "sqlx")]
pub mod sqlx;
#[cfg(feature = "testing")]
pub mod strategies;
