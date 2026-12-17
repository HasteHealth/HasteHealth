use haste_reflect::MetaValue;

use crate::Resource;
use crate::r4::generated::{resources as r4, types as r4_types};
#[cfg(feature = "r5")]
use crate::r5::generated::{resources as r5, types as r5_types};
use crate::shared::generated::terminology::{
    BindingStrength, BoundCode, DiscriminatorType, StructureDefinitionKind, TypeDerivationRule,
};

/// What is read of a `StructureDefinition`, of any release: enough to
/// validate against it, and to build a schema of the type it defines.
///
/// Each release's `StructureDefinition` is one, and
/// [`Resource::as_structure_definition`] answers with it. Its methods read the
/// resource in place. Those that return a list build it, so a caller that
/// walks the elements asks for them once.
pub trait StructureDefinitionView: Send + Sync {
    fn id(&self) -> Option<&str>;
    fn url(&self) -> Option<&str>;
    fn name(&self) -> Option<&str>;
    /// The type it defines or constrains: `Patient`, `HumanName`.
    fn type_(&self) -> Option<&str>;
    fn kind(&self) -> &BoundCode<StructureDefinitionKind>;
    fn is_abstract(&self) -> Option<bool>;
    fn derivation(&self) -> Option<&BoundCode<TypeDerivationRule>>;
    fn base_definition(&self) -> Option<&str>;
    /// The elements of the snapshot, in order, or `None` when it has no
    /// snapshot.
    fn snapshot(&self) -> Option<Vec<&dyn ElementDefinitionView>>;
}

/// What is read of an `ElementDefinition`, of any release.
pub trait ElementDefinitionView: Send + Sync {
    fn id(&self) -> Option<&str>;
    fn path(&self) -> Option<&str>;
    fn slice_name(&self) -> Option<&str>;
    fn min(&self) -> Option<u64>;
    fn max(&self) -> Option<&str>;
    fn content_reference(&self) -> Option<&str>;
    /// The types the element can be, or `None` when it lists none at all.
    fn types(&self) -> Option<Vec<ElementTypeView<'_>>>;
    /// A copy of the `fixed[x]` value.
    fn fixed(&self) -> Option<FixedValue>;
    /// A copy of the `pattern[x]` value.
    fn pattern(&self) -> Option<PatternValue>;
    fn binding(&self) -> Option<ElementBindingView<'_>>;
    /// How the element is sliced, or `None` when it is not.
    fn slicing(&self) -> Option<ElementSlicingView<'_>>;
}

/// A copy of an element's `fixed[x]` value, of whichever release the element
/// is. The value is of that release's own types, so it is read, and compared
/// with another, by reflection.
///
/// It holds the release's value in place: what was compiled from a profile
/// keeps it, and reads it once for every value checked against it.
#[derive(Clone, Debug)]
pub enum FixedValue {
    R4(r4_types::ElementDefinitionFixedTypeChoice),
    #[cfg(feature = "r5")]
    R5(r5_types::ElementDefinitionFixedTypeChoice),
}

impl FixedValue {
    /// The value, reflected as the value it is: a `uri`, a `CodeableConcept`.
    #[inline]
    #[must_use]
    pub fn value(&self) -> &dyn MetaValue {
        match self {
            FixedValue::R4(value) => value,
            #[cfg(feature = "r5")]
            FixedValue::R5(value) => value,
        }
    }
}

/// A copy of an element's `pattern[x]` value, held and read as a
/// [`FixedValue`] is.
#[derive(Clone, Debug)]
pub enum PatternValue {
    R4(r4_types::ElementDefinitionPatternTypeChoice),
    #[cfg(feature = "r5")]
    R5(r5_types::ElementDefinitionPatternTypeChoice),
}

impl PatternValue {
    /// The value, reflected as the value it is.
    #[inline]
    #[must_use]
    pub fn value(&self) -> &dyn MetaValue {
        match self {
            PatternValue::R4(value) => value,
            #[cfg(feature = "r5")]
            PatternValue::R5(value) => value,
        }
    }
}

/// One of the types an element can be.
#[derive(Debug)]
pub struct ElementTypeView<'a> {
    pub code: Option<&'a str>,
    /// The profiles a value of the type must conform to, by canonical.
    pub profiles: Vec<&'a str>,
}

#[derive(Debug)]
pub struct ElementBindingView<'a> {
    pub strength: &'a BoundCode<BindingStrength>,
    pub value_set: Option<&'a str>,
}

#[derive(Debug)]
pub struct ElementSlicingView<'a> {
    /// `None` when the slicing lists no discriminators at all.
    pub discriminators: Option<Vec<DiscriminatorView<'a>>>,
}

#[derive(Debug)]
pub struct DiscriminatorView<'a> {
    pub type_: &'a BoundCode<DiscriminatorType>,
    pub path: Option<&'a str>,
}

impl Resource {
    /// This resource read as a `StructureDefinition`, or `None` if it is
    /// another type.
    #[must_use]
    pub fn as_structure_definition(&self) -> Option<&dyn StructureDefinitionView> {
        match self {
            Resource::R4(r4::Resource::StructureDefinition(definition)) => Some(definition),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::StructureDefinition(definition)) => Some(definition),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `StructureDefinition` and `ElementDefinition`,
/// written once: each release names their elements alike.
macro_rules! structure_definition_views {
    ($release:ident, $resources:ident, $types:ident) => {
        impl StructureDefinitionView for $resources::StructureDefinition {
            fn id(&self) -> Option<&str> {
                self.id.as_deref()
            }

            fn url(&self) -> Option<&str> {
                self.url.value.as_deref()
            }

            fn name(&self) -> Option<&str> {
                self.name.value.as_deref()
            }

            fn type_(&self) -> Option<&str> {
                self.type_.value.as_deref()
            }

            fn kind(&self) -> &BoundCode<StructureDefinitionKind> {
                &self.kind
            }

            fn is_abstract(&self) -> Option<bool> {
                self.abstract_.value
            }

            fn derivation(&self) -> Option<&BoundCode<TypeDerivationRule>> {
                self.derivation.as_ref()
            }

            fn base_definition(&self) -> Option<&str> {
                self.baseDefinition.as_ref()?.value.as_deref()
            }

            fn snapshot(&self) -> Option<Vec<&dyn ElementDefinitionView>> {
                self.snapshot.as_ref().map(|snapshot| {
                    snapshot
                        .element
                        .iter()
                        .map(|element| element as &dyn ElementDefinitionView)
                        .collect()
                })
            }
        }

        impl ElementDefinitionView for $types::ElementDefinition {
            fn id(&self) -> Option<&str> {
                self.id.as_deref()
            }

            fn path(&self) -> Option<&str> {
                self.path.value.as_deref()
            }

            fn slice_name(&self) -> Option<&str> {
                self.sliceName.as_ref()?.value.as_deref()
            }

            fn min(&self) -> Option<u64> {
                self.min.as_ref()?.value
            }

            fn max(&self) -> Option<&str> {
                self.max.as_ref()?.value.as_deref()
            }

            fn content_reference(&self) -> Option<&str> {
                self.contentReference.as_ref()?.value.as_deref()
            }

            fn types(&self) -> Option<Vec<ElementTypeView<'_>>> {
                self.type_.as_ref().map(|types| {
                    types
                        .iter()
                        .map(|type_| ElementTypeView {
                            code: type_.code.value.as_deref(),
                            profiles: type_
                                .profile
                                .iter()
                                .flatten()
                                .filter_map(|canonical| canonical.value.as_deref())
                                .collect(),
                        })
                        .collect()
                })
            }

            fn fixed(&self) -> Option<FixedValue> {
                self.fixed.clone().map(FixedValue::$release)
            }

            fn pattern(&self) -> Option<PatternValue> {
                self.pattern.clone().map(PatternValue::$release)
            }

            fn binding(&self) -> Option<ElementBindingView<'_>> {
                self.binding.as_ref().map(|binding| ElementBindingView {
                    strength: &binding.strength,
                    value_set: binding
                        .valueSet
                        .as_ref()
                        .and_then(|value_set| value_set.value.as_deref()),
                })
            }

            fn slicing(&self) -> Option<ElementSlicingView<'_>> {
                self.slicing.as_ref().map(|slicing| ElementSlicingView {
                    discriminators: slicing.discriminator.as_ref().map(|discriminators| {
                        discriminators
                            .iter()
                            .map(|discriminator| DiscriminatorView {
                                type_: &discriminator.type_,
                                path: discriminator.path.value.as_deref(),
                            })
                            .collect()
                    }),
                })
            }
        }
    };
}

structure_definition_views!(R4, r4, r4_types);
#[cfg(feature = "r5")]
structure_definition_views!(R5, r5, r5_types);
