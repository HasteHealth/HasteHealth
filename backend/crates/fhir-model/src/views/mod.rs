//! What an engine reads of a resource every release defines, without naming
//! the release.
//!
//! A release's resources are its own types: R4's `SearchParameter` is not
//! R5's. An engine that reads a few named elements of one reads them through
//! a view here, so the engine is written once and names no release.
//!
//! A view is one of two kinds. Where the elements are read again and again,
//! as a search reads its parameters, it is a struct built once from the
//! release's resource. Where they are read once and what is built from them
//! is kept, as a profile is compiled, it is a trait the release's resource
//! implements, read in place.

/// A list one release requires (`1..*`) and another may leave out (`0..*`),
/// read as a slice either way, so a view written once reads both.
pub(crate) trait Items<T> {
    fn items(&self) -> &[T];
}

impl<T> Items<T> for Vec<T> {
    #[inline]
    fn items(&self) -> &[T] {
        self
    }
}

impl<T> Items<T> for Option<Vec<T>> {
    #[inline]
    fn items(&self) -> &[T] {
        self.as_deref().unwrap_or_default()
    }
}

mod capability_statement;
mod code_system;
mod compartment_definition;
mod implementation_guide;
mod operation_definition;
mod search_parameter;
mod structure_definition;
mod value_set;
mod view_definition;

pub use capability_statement::{CapabilityResourceView, CapabilityStatementView};
pub use code_system::{CodeSystemConceptView, CodeSystemView};
pub use compartment_definition::CompartmentDefinitionView;
pub use implementation_guide::ImplementationGuideView;
pub use operation_definition::{OperationDefinitionView, OperationParameterView};
pub use search_parameter::SearchParameterView;
pub use structure_definition::{
    DiscriminatorView, ElementBindingView, ElementDefinitionView, ElementSlicingView,
    ElementTypeView, FixedValue, PatternValue, StructureDefinitionView,
};
pub use value_set::{
    ComposeConceptView, ComposeRuleView, ComposeView, ConceptDesignation, ExpansionConcept,
    ValueSetView,
};
pub use view_definition::{GroupView, ViewDefinitionView};
