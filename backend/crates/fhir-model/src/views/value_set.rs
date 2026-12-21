use crate::Resource;
use crate::r4::generated::resources as r4;
use crate::r5::generated::resources as r5;
use crate::shared::generated::types::{
    Coding, Extension, FHIRCode, FHIRDateTime, FHIRString, FHIRUri,
};

/// What is read of a `ValueSet`, of any release: the rules that say which
/// codes it holds. It also builds the release's `ValueSet` with an expansion
/// an engine computed.
///
/// Each release's `ValueSet` is one, and [`Resource::as_value_set`] answers
/// with it.
pub trait ValueSetView: Send + Sync {
    fn url(&self) -> Option<&str>;

    /// The rules of `compose`, or `None` when the value set has none.
    fn compose(&self) -> Option<ComposeView<'_>>;

    /// A copy of this value set, its expansion the concepts `contains`, made
    /// at `timestamp`: the release's resource.
    fn expanded(&self, contains: Vec<ExpansionConcept>, timestamp: FHIRDateTime) -> Resource;
}

/// The codes a value set includes, less the ones it excludes.
#[derive(Debug)]
pub struct ComposeView<'a> {
    pub include: Vec<ComposeRuleView<'a>>,
    pub exclude: Vec<ComposeRuleView<'a>>,
}

/// One `include` or `exclude` of a value set.
#[derive(Debug)]
pub struct ComposeRuleView<'a> {
    pub system: Option<&'a FHIRUri>,
    /// The value sets it takes codes from, by canonical.
    pub value_sets: Vec<&'a str>,
    /// Whether it selects codes of its system by a filter.
    pub has_filter: bool,
    /// The concepts it lists, or `None` when it lists none: every code of its
    /// system then.
    pub concepts: Option<Vec<ComposeConceptView<'a>>>,
}

/// A concept an `include` or `exclude` lists.
#[derive(Debug)]
pub struct ComposeConceptView<'a> {
    pub code: &'a FHIRCode,
    pub display: Option<&'a FHIRString>,
}

/// One concept of an expansion, with the concepts nested in it, as an engine
/// computes it for any release. [`ValueSetView::expanded`] makes it the
/// release's `ValueSet.expansion.contains`.
///
/// It is written as JSON the way each release writes those elements, so an
/// engine can measure a concept before the release's resource is built.
#[derive(Clone, Debug, Default, haste_fhir_serialization_json::derive::FHIRSerdeSerialize)]
#[fhir_serialize_type = "complex"]
pub struct ExpansionConcept {
    #[primitive]
    pub system: Option<Box<FHIRUri>>,
    #[primitive]
    pub version: Option<Box<FHIRString>>,
    #[primitive]
    pub code: Option<Box<FHIRCode>>,
    #[primitive]
    pub display: Option<Box<FHIRString>>,
    pub designation: Option<Vec<ConceptDesignation>>,
    pub contains: Option<Vec<ExpansionConcept>>,
}

impl ExpansionConcept {
    /// Writes the concept as JSON at the end of `json`, with the concepts
    /// nested in it.
    ///
    /// # Errors
    ///
    /// Returns an error if a value inside refuses to be written.
    #[inline(never)]
    pub fn write_json(&self, json: &mut Vec<u8>) -> Result<(), serde_json::Error> {
        serde_json::to_writer(json, self)
    }
}

/// A designation of a concept: another way of saying it, in a language or for
/// a use.
#[derive(Clone, Debug, haste_fhir_serialization_json::derive::FHIRSerdeSerialize)]
#[fhir_serialize_type = "complex"]
pub struct ConceptDesignation {
    pub id: Option<String>,
    pub extension: Option<Vec<Extension>>,
    #[rename_field = "modifierExtension"]
    pub modifier_extension: Option<Vec<Extension>>,
    #[primitive]
    pub language: Option<Box<FHIRCode>>,
    #[rename_field = "use"]
    pub use_: Option<Box<Coding>>,
    #[primitive]
    pub value: Box<FHIRString>,
}

impl Resource {
    /// This resource read as a `ValueSet`, or `None` if it is another type.
    #[must_use]
    pub fn as_value_set(&self) -> Option<&dyn ValueSetView> {
        match self {
            Resource::R4(r4::Resource::ValueSet(value_set)) => Some(value_set),
            Resource::R5(r5::Resource::ValueSet(value_set)) => Some(value_set),
            Resource::R4(_) | Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `ValueSet`, written once: each release names the elements
/// alike.
macro_rules! value_set_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            fn rule(rule: &$r::ValueSetComposeInclude) -> ComposeRuleView<'_> {
                ComposeRuleView {
                    system: rule.system.as_deref(),
                    value_sets: rule
                        .valueSet
                        .iter()
                        .flatten()
                        .filter_map(|url| url.value.as_deref())
                        .collect(),
                    has_filter: rule.filter.is_some(),
                    concepts: rule.concept.as_ref().map(|concepts| {
                        concepts
                            .iter()
                            .map(|concept| ComposeConceptView {
                                code: &concept.code,
                                display: concept.display.as_deref(),
                            })
                            .collect()
                    }),
                }
            }

            /// An expansion's concept as the release holds it. The concept is moved, not
            /// copied.
            // R5's designation has `additionalUse`, which an expansion leaves
            // out; R4's has nothing more to fill.
            #[allow(clippy::needless_update)]
            fn release_contains(concept: ExpansionConcept) -> $r::ValueSetExpansionContains {
                $r::ValueSetExpansionContains {
                    system: concept.system,
                    version: concept.version,
                    code: concept.code,
                    display: concept.display,
                    designation: concept.designation.map(|designations| {
                        designations
                            .into_iter()
                            .map(|designation| $r::ValueSetComposeIncludeConceptDesignation {
                                id: designation.id,
                                extension: designation.extension,
                                modifierExtension: designation.modifier_extension,
                                language: designation.language,
                                use_: designation.use_,
                                value: designation.value,
                                ..Default::default()
                            })
                            .collect()
                    }),
                    contains: concept
                        .contains
                        .map(|contains| contains.into_iter().map(release_contains).collect()),
                    ..Default::default()
                }
            }

            impl ValueSetView for $r::ValueSet {
                fn url(&self) -> Option<&str> {
                    self.url.as_ref()?.value.as_deref()
                }

                fn compose(&self) -> Option<ComposeView<'_>> {
                    self.compose.as_ref().map(|compose| ComposeView {
                        include: compose.include.iter().map(rule).collect(),
                        exclude: compose.exclude.iter().flatten().map(rule).collect(),
                    })
                }

                fn expanded(
                    &self,
                    contains: Vec<ExpansionConcept>,
                    timestamp: FHIRDateTime,
                ) -> Resource {
                    let mut value_set = self.clone();
                    value_set.expansion = Some($r::ValueSetExpansion {
                        contains: Some(contains.into_iter().map(release_contains).collect()),
                        timestamp: Box::new(timestamp),
                        ..Default::default()
                    });

                    Resource::$R($r::Resource::ValueSet(value_set))
                }
            }
        };
    };
}

value_set_views!(R4, r4);
value_set_views!(R5, r5);
