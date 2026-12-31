//! JSON of the types that hold resources, read and written by code compiled
//! where the type is defined.
//!
//! `serde_json`'s functions are generic, and a generic function is compiled
//! by every crate that calls it. A resource can hold any other one
//! (`contained`, a [`Bundle`] entry, a [`Parameters`] part), so reading or
//! writing a type that holds a resource takes the readers or the writers of
//! every resource type of every release: a crate that calls
//! `serde_json::to_vec` on a [`Resource`] compiles all of them again, for
//! itself. [`Json`]'s functions are not generic. A crate that calls them
//! compiles none of that: it is compiled once, where
//! [`implement_json`](crate::implement_json) is written for the type.
//!
//! A type that holds no resource implements [`Json`] too when it is read
//! through a release
//! ([`FHIRRelease::parse_value_as`](crate::FHIRRelease::parse_value_as)): a
//! code whose value set grows with the release, or a crate's own record that
//! holds one of these types.

use crate::terminology::{BoundCode, FHIRVersion};
use crate::{Bundle, Parameters, Resource, types::Extension};
use serde_json::{Error, Value};

/// What [`implement_json`](crate::implement_json) reads bytes through.
pub use haste_fhir_serialization_json::json_text;

/// JSON read and written by code that is compiled once, next to the type.
pub trait Json: Sized {
    /// Reads JSON text.
    ///
    /// A resource inside is read as the release being read:
    /// [`FHIRRelease::parse_as`](crate::FHIRRelease::parse_as) reads as one.
    ///
    /// # Errors
    ///
    /// Returns an error if `json` is not valid JSON of the type.
    fn from_json(json: &[u8]) -> Result<Self, Error>;

    /// [`Json::from_json`] of JSON already parsed into a value.
    ///
    /// # Errors
    ///
    /// Returns an error if `value` is not valid JSON of the type.
    fn from_json_value(value: Value) -> Result<Self, Error>;

    /// The JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if a value inside refuses to be written.
    fn to_json(&self) -> Result<Vec<u8>, Error>;

    /// The JSON text as a string.
    ///
    /// # Errors
    ///
    /// Returns an error if a value inside refuses to be written.
    fn to_json_string(&self) -> Result<String, Error>;

    /// Writes the JSON text at the end of `json`: no buffer is built first.
    ///
    /// # Errors
    ///
    /// Returns an error if a value inside refuses to be written.
    fn write_json(&self, json: &mut Vec<u8>) -> Result<(), Error>;

    /// The JSON as a value.
    ///
    /// # Errors
    ///
    /// Returns an error if a value inside refuses to be written.
    fn to_json_value(&self) -> Result<Value, Error>;
}

/// Implements [`Json`] for types that are `serde::Serialize` and
/// `serde::de::DeserializeOwned`. Their readers and writers are compiled in
/// the crate that writes this, which needs `serde_json`.
///
/// The functions are never inlined into a caller: inlined into another crate,
/// they would be compiled there again.
#[macro_export]
macro_rules! implement_json {
    ($($type:ty),+ $(,)?) => {$(
        impl $crate::Json for $type {
            #[inline(never)]
            fn from_json(json: &[u8]) -> ::core::result::Result<Self, ::serde_json::Error> {
                ::serde_json::from_str($crate::json_text(json)?)
            }

            #[inline(never)]
            fn from_json_value(
                value: ::serde_json::Value,
            ) -> ::core::result::Result<Self, ::serde_json::Error> {
                ::serde_json::from_value(value)
            }

            #[inline(never)]
            fn to_json(
                &self,
            ) -> ::core::result::Result<::std::vec::Vec<u8>, ::serde_json::Error> {
                ::serde_json::to_vec(self)
            }

            #[inline(never)]
            fn to_json_string(
                &self,
            ) -> ::core::result::Result<::std::string::String, ::serde_json::Error> {
                ::serde_json::to_string(self)
            }

            #[inline(never)]
            fn write_json(
                &self,
                json: &mut ::std::vec::Vec<u8>,
            ) -> ::core::result::Result<(), ::serde_json::Error> {
                ::serde_json::to_writer(json, self)
            }

            #[inline(never)]
            fn to_json_value(
                &self,
            ) -> ::core::result::Result<::serde_json::Value, ::serde_json::Error> {
                ::serde_json::to_value(self)
            }
        }
    )+};
}

implement_json!(Resource, Bundle, Parameters, Extension);
// Holds no resource: read through a release, which decides the versions
// that are codes.
implement_json!(BoundCode<FHIRVersion>);
