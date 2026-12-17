//! What a server's tools read of a `CapabilityStatement`: the resource types
//! it serves and their search parameters.

use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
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
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::CapabilityStatement(statement)) => Some(statement),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }
}

/// The views of a release's `CapabilityStatement`, written once: each release names the elements
/// alike.
macro_rules! capability_statement_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            impl CapabilityStatementView for $r::CapabilityStatement {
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
        };
    };
}

capability_statement_views!(R4, r4);
#[cfg(feature = "r5")]
capability_statement_views!(R5, r5);
