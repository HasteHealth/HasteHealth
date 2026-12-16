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
//! a value can be, each release's conversions to and from them, and
//! [`FHIRRelease::parameters`](crate::FHIRRelease::parameters).

use std::any::Any;

use crate::r4::generated::types as r4_types;
use crate::shared::generated::{
    FHIRRelease,
    types::{
        Address, Age, CodeableConcept, Coding, ContactDetail, ContactPoint, Contributor, Count,
        Distance, Duration, ExtensionValueTypeChoice, FHIRBase64Binary, FHIRBoolean, FHIRCanonical,
        FHIRCode, FHIRDate, FHIRDateTime, FHIRDecimal, FHIRId, FHIRInstant, FHIRInteger,
        FHIRMarkdown, FHIROid, FHIRPositiveInt, FHIRString, FHIRTime, FHIRUnsignedInt, FHIRUri,
        FHIRUrl, FHIRUuid, HumanName, Identifier, Meta, Money, Period, Quantity, Range, Ratio,
        Reference, Timing, UsageContext,
    },
};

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

/// Reading a value of the open type by its FHIR type's name, and copying one
/// into a value reached by reflection: the shared types by the name each has,
/// then each release's own.
macro_rules! open_values {
    (
        shared: $($name:literal $variant:ident: $type:ty),*;
        r4: $($own:ident)*
    ) => {
        impl FHIRRelease {
            /// The value `json` holds, read as this release's type named
            /// `type_name` (`dateTime`, `HumanName`, `Dosage`), as a value of
            /// the open type. `None` if `type_name` is not a type `value[x]`
            /// allows in this release that the model has.
            ///
            /// # Errors
            ///
            /// Why `json` is not a value of the type.
            pub fn parse_value(
                self,
                type_name: &str,
                json: &str,
            ) -> Option<Result<ExtensionValueTypeChoice, serde_json::Error>> {
                let _release = self.enter();
                match (self, type_name) {
                    $((_, $name) => Some(serde_json::from_str::<$type>(json).map(|value| {
                        ExtensionValueTypeChoice::$variant(Box::new(value))
                    })),)*
                    $((FHIRRelease::R4, stringify!($own)) => {
                        Some(serde_json::from_str::<r4_types::$own>(json).map(|value| {
                            ExtensionValueTypeChoice::R4(r4_types::ExtensionValue::$own(
                                Box::new(value),
                            ))
                        }))
                    })*
                    _ => None,
                }
            }
        }

        impl ExtensionValueTypeChoice {
            /// Copies this value into `slot`, a value of its type reached by
            /// reflection. Whether `slot` is of its type.
            pub fn assign_to(&self, slot: &mut dyn Any) -> bool {
                match self {
                    $(ExtensionValueTypeChoice::$variant(value) => slot
                        .downcast_mut::<$type>()
                        .map(|slot| slot.clone_from(value))
                        .is_some(),)*
                    ExtensionValueTypeChoice::R4(value) => match value {
                        $(r4_types::ExtensionValue::$own(value) => slot
                            .downcast_mut::<r4_types::$own>()
                            .map(|slot| slot.clone_from(value))
                            .is_some(),)*
                    },
                }
            }
        }
    };
}

open_values!(
    shared:
        "base64Binary" Base64Binary: FHIRBase64Binary, "boolean" Boolean: FHIRBoolean,
        "canonical" Canonical: FHIRCanonical, "code" Code: FHIRCode, "date" Date: FHIRDate,
        "dateTime" DateTime: FHIRDateTime, "decimal" Decimal: FHIRDecimal, "id" Id: FHIRId,
        "instant" Instant: FHIRInstant, "integer" Integer: FHIRInteger,
        "markdown" Markdown: FHIRMarkdown, "oid" Oid: FHIROid,
        "positiveInt" PositiveInt: FHIRPositiveInt, "string" String: FHIRString,
        "time" Time: FHIRTime, "unsignedInt" UnsignedInt: FHIRUnsignedInt, "uri" Uri: FHIRUri,
        "url" Url: FHIRUrl, "uuid" Uuid: FHIRUuid, "Address" Address: Address, "Age" Age: Age,
        "CodeableConcept" CodeableConcept: CodeableConcept, "Coding" Coding: Coding,
        "ContactPoint" ContactPoint: ContactPoint, "Count" Count: Count,
        "Distance" Distance: Distance, "Duration" Duration: Duration,
        "HumanName" HumanName: HumanName, "Identifier" Identifier: Identifier,
        "Money" Money: Money, "Period" Period: Period, "Quantity" Quantity: Quantity,
        "Range" Range: Range, "Ratio" Ratio: Ratio, "Reference" Reference: Reference,
        "Timing" Timing: Timing, "ContactDetail" ContactDetail: ContactDetail,
        "Contributor" Contributor: Contributor, "UsageContext" UsageContext: UsageContext,
        "Meta" Meta: Meta;
    r4:
        Annotation Attachment SampledData Signature DataRequirement Expression ParameterDefinition
        RelatedArtifact TriggerDefinition Dosage
);
