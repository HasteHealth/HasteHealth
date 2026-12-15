// Field names are FHIR's element names, as in the generated model.
#![allow(non_snake_case)]
//! `Parameters` of any release: what an operation is invoked with and
//! answers.
//!
//! A parameter's value is of the open type, which is the type
//! `Extension.value[x]` is of: every release allows the same types in both,
//! so it is the shared [`ExtensionValueTypeChoice`], holding a release's own
//! types in that release's variant. Its resources are the any-release
//! [`Resource`]. Like a [`Bundle`](crate::Bundle) it has no release of its
//! own: it is read as the release of whatever reads it
//! ([`FHIRRelease::parse_as`]).
//!
//! A value is read out of a parameter, and put into one, as the type an
//! operation declares through [`ParameterValue`], whatever its release.

use haste_fhir_serialization_json::derive::{FHIRSerdeDeserialize, FHIRSerdeSerialize};
use haste_reflect::{MetaValue, derive::Reflect};
use std::any::Any;

use crate::Resource;
use crate::r4::generated::{resources as r4, types as r4_types};
use crate::shared::generated::{
    FHIRRelease,
    types::{
        Address, Age, CodeableConcept, Coding, ContactDetail, ContactPoint, Contributor, Count,
        Distance, Duration, Element, Extension, ExtensionValueTypeChoice, FHIRBase64Binary,
        FHIRBoolean, FHIRCanonical, FHIRCode, FHIRDate, FHIRDateTime, FHIRDecimal, FHIRId,
        FHIRInstant, FHIRInteger, FHIRMarkdown, FHIROid, FHIRPositiveInt, FHIRString, FHIRTime,
        FHIRUnsignedInt, FHIRUri, FHIRUrl, FHIRUuid, HumanName, Identifier, Meta, Money, Period,
        Quantity, Range, Ratio, Reference, Timing, UsageContext,
    },
};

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

/// The types every release shares, by the variant that holds them.
macro_rules! shared_parameter_values {
    ($($variant:ident: $type:ty),* $(,)?) => {
        $(
            impl ParameterValue for $type {
                #[inline]
                fn from_value(value: ExtensionValueTypeChoice) -> Option<Self> {
                    match value {
                        ExtensionValueTypeChoice::$variant(value) => Some(*value),
                        _ => None,
                    }
                }

                #[inline]
                fn into_value(self) -> ExtensionValueTypeChoice {
                    ExtensionValueTypeChoice::$variant(Box::new(self))
                }
            }
        )*
    };
}

shared_parameter_values!(
    Base64Binary: FHIRBase64Binary, Boolean: FHIRBoolean, Canonical: FHIRCanonical,
    Code: FHIRCode, Date: FHIRDate, DateTime: FHIRDateTime, Decimal: FHIRDecimal, Id: FHIRId,
    Instant: FHIRInstant, Integer: FHIRInteger, Markdown: FHIRMarkdown, Oid: FHIROid,
    PositiveInt: FHIRPositiveInt, String: FHIRString, Time: FHIRTime,
    UnsignedInt: FHIRUnsignedInt, Uri: FHIRUri, Url: FHIRUrl, Uuid: FHIRUuid, Address: Address,
    Age: Age, CodeableConcept: CodeableConcept, Coding: Coding, ContactPoint: ContactPoint,
    Count: Count, Distance: Distance, Duration: Duration, HumanName: HumanName,
    Identifier: Identifier, Money: Money, Period: Period, Quantity: Quantity, Range: Range,
    Ratio: Ratio, Reference: Reference, Timing: Timing, ContactDetail: ContactDetail,
    Contributor: Contributor, UsageContext: UsageContext, Meta: Meta,
);

/// R4's own types, held in its variant.
macro_rules! r4_parameter_values {
    ($($own:ident)*) => {
        $(
            impl ParameterValue for r4_types::$own {
                #[inline]
                fn from_value(value: ExtensionValueTypeChoice) -> Option<Self> {
                    match value {
                        ExtensionValueTypeChoice::R4(r4_types::ExtensionValue::$own(value)) => {
                            Some(*value)
                        }
                        _ => None,
                    }
                }

                #[inline]
                fn into_value(self) -> ExtensionValueTypeChoice {
                    ExtensionValueTypeChoice::R4(r4_types::ExtensionValue::$own(Box::new(self)))
                }
            }
        )*
    };
}

r4_parameter_values!(
    Annotation Attachment SampledData Signature DataRequirement Expression ParameterDefinition
    RelatedArtifact TriggerDefinition Dosage
);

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

/// `Parameters` of any release.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "Parameters"]
#[fhir_serialize_type = "resource"]
pub struct Parameters {
    pub id: Option<String>,
    pub meta: Option<Box<Meta>>,
    #[primitive]
    pub implicitRules: Option<Box<FHIRUri>>,
    #[primitive]
    pub language: Option<Box<FHIRCode>>,
    pub parameter: Option<Vec<ParametersParameter>>,
}

/// A parameter of [`Parameters`]: a value, a resource of any release, or
/// parts.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "BackboneElement"]
#[fhir_serialize_type = "complex"]
pub struct ParametersParameter {
    pub id: Option<String>,
    pub extension: Option<Vec<Extension>>,
    pub modifierExtension: Option<Vec<Extension>>,
    #[primitive]
    pub name: Box<FHIRString>,
    # [type_choice_variants (complex = ["valueAddress" , "valueAge" , "valueCodeableConcept" , "valueCoding" , "valueContactPoint" , "valueCount" , "valueDistance" , "valueDuration" , "valueHumanName" , "valueIdentifier" , "valueMoney" , "valuePeriod" , "valueQuantity" , "valueRange" , "valueRatio" , "valueReference" , "valueTiming" , "valueContactDetail" , "valueContributor" , "valueUsageContext" , "valueMeta" , "valueAnnotation" , "valueAttachment" , "valueSampledData" , "valueSignature" , "valueDataRequirement" , "valueExpression" , "valueParameterDefinition" , "valueRelatedArtifact" , "valueTriggerDefinition" , "valueDosage"] , primitive = ["valueBase64Binary" , "valueBoolean" , "valueCanonical" , "valueCode" , "valueDate" , "valueDateTime" , "valueDecimal" , "valueId" , "valueInstant" , "valueInteger" , "valueMarkdown" , "valueOid" , "valuePositiveInt" , "valueString" , "valueTime" , "valueUnsignedInt" , "valueUri" , "valueUrl" , "valueUuid"])]
    pub value: Option<ExtensionValueTypeChoice>,
    pub resource: Option<Box<Resource>>,
    pub part: Option<Vec<ParametersParameter>>,
}

/// The value conversions between a parameter of any release and R4's: the
/// variants every release shares, then R4's own.
macro_rules! r4_values {
    (shared: $($shared:ident)*; own: $($own:ident)*) => {
        fn value_into_r4(value: ExtensionValueTypeChoice) -> r4::ParametersParameterValueTypeChoice {
            match value {
                $(ExtensionValueTypeChoice::$shared(value) => {
                    r4::ParametersParameterValueTypeChoice::$shared(value)
                })*
                ExtensionValueTypeChoice::R4(value) => match value {
                    $(r4_types::ExtensionValue::$own(value) => {
                        r4::ParametersParameterValueTypeChoice::$own(value)
                    })*
                },
            }
        }

        fn value_of_r4(value: r4::ParametersParameterValueTypeChoice) -> ExtensionValueTypeChoice {
            match value {
                $(r4::ParametersParameterValueTypeChoice::$shared(value) => {
                    ExtensionValueTypeChoice::$shared(value)
                })*
                $(r4::ParametersParameterValueTypeChoice::$own(value) => {
                    ExtensionValueTypeChoice::R4(r4_types::ExtensionValue::$own(value))
                })*
            }
        }
    };
}

r4_values!(
    shared:
        Base64Binary Boolean Canonical Code Date DateTime Decimal Id Instant Integer
        Markdown Oid PositiveInt String Time UnsignedInt Uri Url Uuid Address Age
        CodeableConcept Coding ContactPoint Count Distance Duration HumanName Identifier
        Money Period Quantity Range Ratio Reference Timing ContactDetail Contributor
        UsageContext Meta;
    own:
        Annotation Attachment SampledData Signature DataRequirement Expression
        ParameterDefinition RelatedArtifact TriggerDefinition Dosage
);

impl From<r4::ParametersParameter> for ParametersParameter {
    /// R4's parameter, its values and resources moved, not copied.
    fn from(parameter: r4::ParametersParameter) -> Self {
        ParametersParameter {
            id: parameter.id,
            extension: parameter.extension,
            modifierExtension: parameter.modifierExtension,
            name: parameter.name,
            value: parameter.value.map(value_of_r4),
            resource: parameter
                .resource
                .map(|resource| Box::new(Resource::R4(*resource))),
            part: parameter
                .part
                .map(|parts| parts.into_iter().map(ParametersParameter::from).collect()),
        }
    }
}

impl From<r4::Parameters> for Parameters {
    /// R4's `Parameters`, its values and resources moved, not copied.
    fn from(parameters: r4::Parameters) -> Self {
        Parameters {
            id: parameters.id,
            meta: parameters.meta,
            implicitRules: parameters.implicitRules,
            language: parameters.language,
            parameter: parameters.parameter.map(|parameters| {
                parameters
                    .into_iter()
                    .map(ParametersParameter::from)
                    .collect()
            }),
        }
    }
}

/// A copy of `parameters` as R4's, allocated once. `None` if a resource
/// they hold is of another release.
fn copy_to_r4(parameters: &[ParametersParameter]) -> Option<Vec<r4::ParametersParameter>> {
    let mut copied = Vec::with_capacity(parameters.len());
    for parameter in parameters {
        copied.push(parameter.to_r4()?);
    }
    Some(copied)
}

impl ParametersParameter {
    /// A copy of this parameter as R4's, made in one pass. `None` if a
    /// resource it holds is of another release.
    fn to_r4(&self) -> Option<r4::ParametersParameter> {
        Some(r4::ParametersParameter {
            id: self.id.clone(),
            extension: self.extension.clone(),
            modifierExtension: self.modifierExtension.clone(),
            name: self.name.clone(),
            value: self.value.clone().map(value_into_r4),
            resource: match self.resource.as_deref() {
                Some(resource) => Some(Box::new(resource.as_r4()?.clone())),
                None => None,
            },
            part: match self.part.as_deref() {
                Some(parts) => Some(copy_to_r4(parts)?),
                None => None,
            },
        })
    }

    /// This parameter as R4's, its values and resources moved, not copied.
    /// `None` if a resource it holds is of another release.
    fn into_r4(self) -> Option<r4::ParametersParameter> {
        Some(r4::ParametersParameter {
            id: self.id,
            extension: self.extension,
            modifierExtension: self.modifierExtension,
            name: self.name,
            value: self.value.map(value_into_r4),
            resource: match self.resource {
                Some(resource) => Some(Box::new(resource.into_r4().ok()?)),
                None => None,
            },
            part: match self.part {
                Some(parts) => Some(
                    parts
                        .into_iter()
                        .map(ParametersParameter::into_r4)
                        .collect::<Option<Vec<_>>>()?,
                ),
                None => None,
            },
        })
    }
}

impl Parameters {
    /// A copy of the parameter list as R4's, made in one pass: what an
    /// operation's generated input reads. `None` if a resource it holds is of
    /// another release.
    #[must_use]
    pub fn parameter_to_r4(&self) -> Option<Vec<r4::ParametersParameter>> {
        copy_to_r4(self.parameter.as_deref().unwrap_or_default())
    }

    /// These `Parameters` as R4's, their values and resources moved, not
    /// copied. `None` if a resource they hold is of another release.
    fn into_r4(self) -> Option<r4::Parameters> {
        Some(r4::Parameters {
            id: self.id,
            meta: self.meta,
            implicitRules: self.implicitRules,
            language: self.language,
            parameter: match self.parameter {
                Some(parameters) => Some(
                    parameters
                        .into_iter()
                        .map(ParametersParameter::into_r4)
                        .collect::<Option<Vec<_>>>()?,
                ),
                None => None,
            },
        })
    }
}

impl TryFrom<Resource> for Parameters {
    type Error = Resource;

    /// A release's `Parameters` resource as `Parameters` of any release. Any
    /// other resource is handed back.
    fn try_from(resource: Resource) -> Result<Self, Resource> {
        match resource {
            Resource::R4(r4::Resource::Parameters(parameters)) => Ok(Parameters::from(parameters)),
            resource @ Resource::R4(_) => Err(resource),
        }
    }
}

impl FHIRRelease {
    /// `parameters` as this release's `Parameters` resource, their values
    /// and resources moved, not copied. `None` if the release has no model,
    /// or a resource `parameters` hold is of another release.
    #[must_use]
    pub fn parameters(self, parameters: Parameters) -> Option<Resource> {
        match self {
            FHIRRelease::R4 => parameters
                .into_r4()
                .map(|parameters| Resource::R4(r4::Resource::Parameters(parameters))),
            FHIRRelease::R5 => None,
        }
    }
}
