//! `Parameters` of any release: what an operation is invoked with and
//! answers.
//!
//! A parameter's value is of the open type, which is the type
//! `Extension.value[x]` is of: every release allows the same types in both,
//! so it is the shared [`ExtensionValueTypeChoice`], holding a release's own
//! types in that release's variant. Its resources are the any-release
//! [`Resource`](crate::Resource). Like a [`Bundle`](crate::Bundle) it has no
//! release of its own: it is read as the release of whatever reads it
//! ([`FHIRRelease::parse_as`](crate::FHIRRelease::parse_as)).
//!
//! A value is read out of a parameter, and put into one, as the type an
//! operation declares through [`ParameterValue`], whatever its release.
//!
//! `cargo codegen types` generates the rest from the definitions:
//! [`Parameters`] and [`ParametersParameter`], `ParameterValue` for each type
//! a value can be, each release's conversions to and from them,
//! [`FHIRRelease::parameters`](crate::FHIRRelease::parameters), and reading
//! a value by its type's name and copying it into one reached by reflection
//! ([`FHIRRelease::parse_value`](crate::FHIRRelease::parse_value),
//! [`ExtensionValueTypeChoice::assign_to`]).

use crate::shared::generated::types::ExtensionValueTypeChoice;

pub use crate::shared::generated::types::{Parameters, ParametersParameter};

/// A type a parameter's value (`value[x]`) can be, of any release: a type
/// every release shares, a release's own type, or the open type itself.
///
/// An operation's generated input and output read and write their values
/// through it, so what reads a parameter names no release.
pub trait ParameterValue: Sized {
    /// `value` as this type, or `None` if it holds another.
    fn from_value(value: ExtensionValueTypeChoice) -> Option<Self>;

    /// This as a parameter's value.
    fn into_value(self) -> ExtensionValueTypeChoice;
}

impl ParameterValue for ExtensionValueTypeChoice {
    #[inline]
    fn from_value(value: ExtensionValueTypeChoice) -> Option<Self> {
        Some(value)
    }

    #[inline]
    fn into_value(self) -> ExtensionValueTypeChoice {
        self
    }
}
