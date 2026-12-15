//! What a server's tools read of a `CapabilityStatement`: the resource types
//! it serves and their search parameters.

use crate::Resource;
use crate::r4::generated::resources as r4;
use crate::shared::generated::resources::CapabilityStatementRestResourceSearchParam;

/// A resource type a `CapabilityStatement` serves.
pub struct CapabilityResourceView<'a> {
    /// `rest.resource.type`.
    pub type_: Option<&'a str>,
    /// `rest.resource.searchParam`, `None` when the statement lists none.
    pub search_params: Option<&'a [CapabilityStatementRestResourceSearchParam]>,
}

/// A `CapabilityStatement` of any release.
pub trait CapabilityStatementView {
    /// Every resource type its `rest` entries serve, in order.
    fn resources(&self) -> Vec<CapabilityResourceView<'_>>;
}

impl Resource {
    /// This resource read as a `CapabilityStatement`, or `None` if it is
    /// another type.
    #[must_use]
    pub fn as_capability_statement(&self) -> Option<&dyn CapabilityStatementView> {
        match self {
            Resource::R4(r4::Resource::CapabilityStatement(statement)) => Some(statement),
            Resource::R4(_) => None,
        }
    }
}

impl CapabilityStatementView for r4::CapabilityStatement {
    fn resources(&self) -> Vec<CapabilityResourceView<'_>> {
        self.rest
            .iter()
            .flatten()
            .flat_map(|rest| rest.resource.iter().flatten())
            .map(|resource| CapabilityResourceView {
                type_: resource.type_.as_str(),
                search_params: resource.searchParam.as_deref(),
            })
            .collect()
    }
}
