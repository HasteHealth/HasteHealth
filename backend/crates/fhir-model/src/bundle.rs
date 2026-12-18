// Field names are FHIR's element names, as in the generated model.
#![allow(non_snake_case)]
//! A `Bundle` of any release: what a search, a history, a batch and a
//! transaction carry.
//!
//! A Bundle's own elements are the same in every release but its signature,
//! R5's `issues` and R5's link relation (a code), and its entries hold
//! resources of the release of the project it is for. So it is one struct,
//! written as the JSON every release writes, holding the any-release
//! [`Resource`] and [`BundleSignature`]. Like a shared resource it has no
//! release of its own: it is read as the release of whatever reads it
//! ([`FHIRRelease::parse_as`]). `issues` is read only as R5, and a link
//! relation is any string until it is made a release's Bundle.
//!
//! A Bundle stored as a resource is its release's own (`r4::Resource::Bundle`);
//! [`Bundle::from`] and [`FHIRRelease::bundle`] turn one into the other. What
//! a release cannot hold is refused, not dropped.

use haste_fhir_serialization_json::derive::{FHIRSerdeDeserialize, FHIRSerdeSerialize};
use haste_reflect::{MetaValue, derive::Reflect};
use serde::{Deserialize, Deserializer, de::Error};

use crate::Resource;
use crate::r4::generated::{resources as r4, types as r4_types};
#[cfg(feature = "r5")]
use crate::r5::generated::{resources as r5, terminology::IanaLinkRelations, types as r5_types};
use crate::shared::generated::{
    FHIRRelease,
    resources::{BundleEntryRequest, BundleEntrySearch, OperationOutcomeIssue},
    terminology::{BoundCode, BundleType},
    types::{
        Element, Extension, FHIRCode, FHIRInstant, FHIRString, FHIRUnsignedInt, FHIRUri,
        Identifier, Meta,
    },
};

/// A `Bundle` of any release.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "Bundle"]
#[fhir_serialize_type = "resource"]
pub struct Bundle {
    pub id: Option<String>,
    pub meta: Option<Box<Meta>>,
    #[primitive]
    pub implicitRules: Option<Box<FHIRUri>>,
    #[primitive]
    pub language: Option<Box<FHIRCode>>,
    #[rename_field = "identifier"]
    pub identifier_: Option<Box<Identifier>>,
    #[rename_field = "type"]
    #[primitive]
    pub type_: BoundCode<BundleType>,
    #[primitive]
    pub timestamp: Option<Box<FHIRInstant>>,
    #[primitive]
    pub total: Option<Box<FHIRUnsignedInt>>,
    pub link: Option<Vec<BundleLink>>,
    pub entry: Option<Vec<BundleEntry>>,
    pub signature: Option<BundleSignature>,
    /// R5's: an `OperationOutcome` of how the Bundle was processed. R4's
    /// Bundle has no such element, so it is read only as R5.
    #[fhir_release(FHIRRelease::R5)]
    pub issues: Option<Box<Resource>>,
}

/// The signature of a [`Bundle`]: its release's own `Signature`, since the
/// data type differs between releases (R5 makes `type`, `when` and `who`
/// optional). Like a resource, it is read as the release being read.
#[derive(Clone, Debug, Reflect, FHIRSerdeSerialize)]
#[fhir_serialize_type = "enum-variant"]
pub enum BundleSignature {
    R4(Box<r4_types::Signature>),
    #[cfg(feature = "r5")]
    R5(Box<r5_types::Signature>),
}

impl BundleSignature {
    /// Whether the signature has no element: read, it is then dropped, as
    /// R4's Bundle drops one.
    #[must_use]
    pub fn empty(&self) -> bool {
        match self {
            BundleSignature::R4(signature) => signature.empty(),
            #[cfg(feature = "r5")]
            BundleSignature::R5(signature) => signature.empty(),
        }
    }
}

impl<'de> Deserialize<'de> for BundleSignature {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match FHIRRelease::current() {
            Some(FHIRRelease::R4) => r4_types::Signature::deserialize(deserializer)
                .map(|s| BundleSignature::R4(Box::new(s))),
            #[cfg(feature = "r5")]
            Some(FHIRRelease::R5) => r5_types::Signature::deserialize(deserializer)
                .map(|s| BundleSignature::R5(Box::new(s))),
            #[cfg(not(feature = "r5"))]
            Some(FHIRRelease::R5) => Err(D::Error::custom("this build has no R5 model")),
            None => Err(D::Error::custom(
                "a signature is read as a FHIR release, and none is being read",
            )),
        }
    }
}

/// A link of a [`Bundle`] or of one of its entries.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "BackboneElement"]
#[fhir_serialize_type = "complex"]
pub struct BundleLink {
    pub id: Option<String>,
    pub extension: Option<Vec<Extension>>,
    pub modifierExtension: Option<Vec<Extension>>,
    #[primitive]
    pub relation: Box<FHIRString>,
    #[primitive]
    pub url: Box<FHIRUri>,
}

/// An entry of a [`Bundle`]: a resource of any release, and how it was
/// searched, asked for or answered.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "BackboneElement"]
#[fhir_serialize_type = "complex"]
pub struct BundleEntry {
    pub id: Option<String>,
    pub extension: Option<Vec<Extension>>,
    pub modifierExtension: Option<Vec<Extension>>,
    pub link: Option<Vec<BundleLink>>,
    #[primitive]
    pub fullUrl: Option<Box<FHIRUri>>,
    pub resource: Option<Box<Resource>>,
    pub search: Option<BundleEntrySearch>,
    pub request: Option<BundleEntryRequest>,
    pub response: Option<BundleEntryResponse>,
}

/// How a batch or transaction answered one of its entries.
#[derive(Clone, Reflect, Debug, Default, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "BackboneElement"]
#[fhir_serialize_type = "complex"]
pub struct BundleEntryResponse {
    pub id: Option<String>,
    pub extension: Option<Vec<Extension>>,
    pub modifierExtension: Option<Vec<Extension>>,
    #[primitive]
    pub status: Box<FHIRString>,
    #[primitive]
    pub location: Option<Box<FHIRUri>>,
    #[primitive]
    pub etag: Option<Box<FHIRString>>,
    #[primitive]
    pub lastModified: Option<Box<FHIRInstant>>,
    pub outcome: Option<Box<Resource>>,
}

impl From<r4::BundleLink> for BundleLink {
    fn from(link: r4::BundleLink) -> Self {
        BundleLink {
            id: link.id,
            extension: link.extension,
            modifierExtension: link.modifierExtension,
            relation: link.relation,
            url: link.url,
        }
    }
}

impl From<BundleLink> for r4::BundleLink {
    fn from(link: BundleLink) -> Self {
        r4::BundleLink {
            id: link.id,
            extension: link.extension,
            modifierExtension: link.modifierExtension,
            relation: link.relation,
            url: link.url,
        }
    }
}

fn links<To: From<From_>, From_>(links: Option<Vec<From_>>) -> Option<Vec<To>> {
    links.map(|links| links.into_iter().map(To::from).collect())
}

/// An R4 resource held in an R4 Bundle, as any release's.
fn any(resource: Option<Box<r4::Resource>>) -> Option<Box<Resource>> {
    resource.map(|resource| Box::new(Resource::R4(*resource)))
}

/// A resource of any release, held in an R4 Bundle: `Err` if it is not R4's.
fn r4_only(resource: Option<Box<Resource>>) -> Result<Option<Box<r4::Resource>>, ()> {
    resource
        .map(|resource| resource.into_r4().map(Box::new).map_err(drop))
        .transpose()
}

impl From<r4::Bundle> for Bundle {
    /// R4's Bundle, its resources moved, not copied.
    fn from(bundle: r4::Bundle) -> Self {
        Bundle {
            id: bundle.id,
            meta: bundle.meta,
            implicitRules: bundle.implicitRules,
            language: bundle.language,
            identifier_: bundle.identifier_,
            type_: bundle.type_,
            timestamp: bundle.timestamp,
            total: bundle.total,
            link: links(bundle.link),
            entry: bundle.entry.map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| BundleEntry {
                        id: entry.id,
                        extension: entry.extension,
                        modifierExtension: entry.modifierExtension,
                        link: links(entry.link),
                        fullUrl: entry.fullUrl,
                        resource: any(entry.resource),
                        search: entry.search,
                        request: entry.request,
                        response: entry.response.map(|response| BundleEntryResponse {
                            id: response.id,
                            extension: response.extension,
                            modifierExtension: response.modifierExtension,
                            status: response.status,
                            location: response.location,
                            etag: response.etag,
                            lastModified: response.lastModified,
                            outcome: any(response.outcome),
                        }),
                    })
                    .collect()
            }),
            signature: bundle.signature.map(BundleSignature::R4),
            issues: None,
        }
    }
}

/// `bundle` as R4's, or `None` if a resource or the signature it holds is of
/// another release, or it has R5's `issues`.
fn into_r4(bundle: Bundle) -> Option<r4::Bundle> {
    if bundle.issues.is_some() {
        return None;
    }
    let signature = match bundle.signature {
        Some(BundleSignature::R4(signature)) => Some(signature),
        #[cfg(feature = "r5")]
        Some(BundleSignature::R5(_)) => return None,
        None => None,
    };
    let entry = bundle
        .entry
        .map(|entries| {
            entries
                .into_iter()
                .map(|entry| {
                    Ok(r4::BundleEntry {
                        id: entry.id,
                        extension: entry.extension,
                        modifierExtension: entry.modifierExtension,
                        link: links(entry.link),
                        fullUrl: entry.fullUrl,
                        resource: r4_only(entry.resource)?,
                        search: entry.search,
                        request: entry.request,
                        response: entry
                            .response
                            .map(|response| {
                                Ok::<_, ()>(r4::BundleEntryResponse {
                                    id: response.id,
                                    extension: response.extension,
                                    modifierExtension: response.modifierExtension,
                                    status: response.status,
                                    location: response.location,
                                    etag: response.etag,
                                    lastModified: response.lastModified,
                                    outcome: r4_only(response.outcome)?,
                                })
                            })
                            .transpose()?,
                    })
                })
                .collect::<Result<Vec<_>, ()>>()
        })
        .transpose()
        .ok()?;

    Some(r4::Bundle {
        id: bundle.id,
        meta: bundle.meta,
        implicitRules: bundle.implicitRules,
        language: bundle.language,
        identifier_: bundle.identifier_,
        type_: bundle.type_,
        timestamp: bundle.timestamp,
        total: bundle.total,
        link: links(bundle.link),
        entry,
        signature,
    })
}

#[cfg(feature = "r5")]
impl From<r5::BundleLink> for BundleLink {
    fn from(link: r5::BundleLink) -> Self {
        BundleLink {
            id: link.id,
            extension: link.extension,
            modifierExtension: link.modifierExtension,
            relation: Box::new(relation_of_r5(link.relation)),
            url: link.url,
        }
    }
}

/// R5's link relation, a code, as the string any release's link holds.
#[cfg(feature = "r5")]
fn relation_of_r5(mut relation: BoundCode<IanaLinkRelations>) -> FHIRString {
    let Element { id, extension } = std::mem::take(relation.element_mut());
    FHIRString {
        id,
        extension,
        value: relation.as_str().map(str::to_string),
    }
}

/// `link` as R5's, or `None` if its relation is not one of R5's codes.
#[cfg(feature = "r5")]
fn link_to_r5(link: BundleLink) -> Option<r5::BundleLink> {
    let FHIRString {
        id,
        extension,
        value,
    } = *link.relation;
    let mut relation = match value {
        Some(value) => BoundCode::new(&value)?,
        None => BoundCode::null(),
    };
    if id.is_some() || extension.is_some() {
        *relation.element_mut() = Element { id, extension };
    }

    Some(r5::BundleLink {
        id: link.id,
        extension: link.extension,
        modifierExtension: link.modifierExtension,
        relation,
        url: link.url,
    })
}

/// Links as R5's, or `Err` if one of them cannot be.
#[cfg(feature = "r5")]
fn links_to_r5(links: Option<Vec<BundleLink>>) -> Result<Option<Vec<r5::BundleLink>>, ()> {
    links
        .map(|links| {
            links
                .into_iter()
                .map(link_to_r5)
                .collect::<Option<Vec<_>>>()
                .ok_or(())
        })
        .transpose()
}

/// An R5 resource held in an R5 Bundle, as any release's.
#[cfg(feature = "r5")]
fn any_of_r5(resource: Option<Box<r5::Resource>>) -> Option<Box<Resource>> {
    resource.map(|resource| Box::new(Resource::R5(*resource)))
}

/// A resource of any release, held in an R5 Bundle: `Err` if it is not R5's.
#[cfg(feature = "r5")]
fn r5_only(resource: Option<Box<Resource>>) -> Result<Option<Box<r5::Resource>>, ()> {
    resource
        .map(|resource| resource.into_r5().map(Box::new).map_err(drop))
        .transpose()
}

#[cfg(feature = "r5")]
impl From<r5::Bundle> for Bundle {
    /// R5's Bundle, its resources moved, not copied.
    fn from(bundle: r5::Bundle) -> Self {
        Bundle {
            id: bundle.id,
            meta: bundle.meta,
            implicitRules: bundle.implicitRules,
            language: bundle.language,
            identifier_: bundle.identifier_,
            type_: bundle.type_,
            timestamp: bundle.timestamp,
            total: bundle.total,
            link: links(bundle.link),
            entry: bundle.entry.map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| BundleEntry {
                        id: entry.id,
                        extension: entry.extension,
                        modifierExtension: entry.modifierExtension,
                        link: links(entry.link),
                        fullUrl: entry.fullUrl,
                        resource: any_of_r5(entry.resource),
                        search: entry.search,
                        request: entry.request,
                        response: entry.response.map(|response| BundleEntryResponse {
                            id: response.id,
                            extension: response.extension,
                            modifierExtension: response.modifierExtension,
                            status: response.status,
                            location: response.location,
                            etag: response.etag,
                            lastModified: response.lastModified,
                            outcome: any_of_r5(response.outcome),
                        }),
                    })
                    .collect()
            }),
            signature: bundle.signature.map(BundleSignature::R5),
            issues: any_of_r5(bundle.issues),
        }
    }
}

/// `bundle` as R5's, or `None` if a resource or the signature it holds is of
/// another release, or a link's relation is not one of R5's codes.
#[cfg(feature = "r5")]
fn into_r5(bundle: Bundle) -> Option<r5::Bundle> {
    let signature = match bundle.signature {
        Some(BundleSignature::R5(signature)) => Some(signature),
        Some(BundleSignature::R4(_)) => return None,
        None => None,
    };
    let entry = bundle
        .entry
        .map(|entries| {
            entries
                .into_iter()
                .map(|entry| {
                    Ok(r5::BundleEntry {
                        id: entry.id,
                        extension: entry.extension,
                        modifierExtension: entry.modifierExtension,
                        link: links_to_r5(entry.link)?,
                        fullUrl: entry.fullUrl,
                        resource: r5_only(entry.resource)?,
                        search: entry.search,
                        request: entry.request,
                        response: entry
                            .response
                            .map(|response| {
                                Ok::<_, ()>(r5::BundleEntryResponse {
                                    id: response.id,
                                    extension: response.extension,
                                    modifierExtension: response.modifierExtension,
                                    status: response.status,
                                    location: response.location,
                                    etag: response.etag,
                                    lastModified: response.lastModified,
                                    outcome: r5_only(response.outcome)?,
                                })
                            })
                            .transpose()?,
                    })
                })
                .collect::<Result<Vec<_>, ()>>()
        })
        .transpose()
        .ok()?;

    Some(r5::Bundle {
        id: bundle.id,
        meta: bundle.meta,
        implicitRules: bundle.implicitRules,
        language: bundle.language,
        identifier_: bundle.identifier_,
        type_: bundle.type_,
        timestamp: bundle.timestamp,
        total: bundle.total,
        link: links_to_r5(bundle.link).ok()?,
        entry,
        signature,
        issues: r5_only(bundle.issues).ok()?,
    })
}

impl TryFrom<Resource> for Bundle {
    type Error = Resource;

    /// A release's Bundle resource as a Bundle of any release. Any other
    /// resource is handed back.
    fn try_from(resource: Resource) -> Result<Self, Resource> {
        match resource {
            Resource::R4(r4::Resource::Bundle(bundle)) => Ok(Bundle::from(bundle)),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::Bundle(bundle)) => Ok(Bundle::from(bundle)),
            resource @ Resource::R4(_) => Err(resource),
            #[cfg(feature = "r5")]
            resource @ Resource::R5(_) => Err(resource),
        }
    }
}

impl Resource {
    /// The issues of this resource, if it is an `OperationOutcome`, of any
    /// release.
    #[must_use]
    pub fn outcome_issues(&self) -> Option<&[OperationOutcomeIssue]> {
        match self {
            Resource::R4(r4::Resource::OperationOutcome(outcome)) => Some(&outcome.issue),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::OperationOutcome(outcome)) => Some(&outcome.issue),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

impl FHIRRelease {
    /// This release's `OperationOutcome` of `issue`: what an entry of a
    /// [`Bundle`] holds when its request failed. `None` if the release has no
    /// model.
    #[must_use]
    pub fn outcome(self, issue: Vec<OperationOutcomeIssue>) -> Option<Resource> {
        match self {
            FHIRRelease::R4 => Some(Resource::R4(r4::Resource::OperationOutcome(
                r4::OperationOutcome {
                    issue,
                    ..Default::default()
                },
            ))),
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => Some(Resource::R5(r5::Resource::OperationOutcome(
                r5::OperationOutcome {
                    issue,
                    ..Default::default()
                },
            ))),
            #[cfg(not(feature = "r5"))]
            FHIRRelease::R5 => None,
        }
    }

    /// `bundle` as this release's Bundle resource, its resources moved, not
    /// copied. `None` if the release has no model, or a resource or the
    /// signature `bundle` holds is of another release.
    #[must_use]
    pub fn bundle(self, bundle: Bundle) -> Option<Resource> {
        match self {
            FHIRRelease::R4 => {
                into_r4(bundle).map(|bundle| Resource::R4(r4::Resource::Bundle(bundle)))
            }
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => {
                into_r5(bundle).map(|bundle| Resource::R5(r5::Resource::Bundle(bundle)))
            }
            #[cfg(not(feature = "r5"))]
            FHIRRelease::R5 => None,
        }
    }
}
