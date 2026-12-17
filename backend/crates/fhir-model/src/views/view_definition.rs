//! What a SQL on FHIR run reads of a `ViewDefinition`, and of a `Group` it is
//! scoped to.

use crate::Resource;
use crate::r4::generated::resources as r4;
use crate::shared::generated::{
    resources::{ViewDefinitionConstant, ViewDefinitionSelect, ViewDefinitionWhere},
    types::Reference,
};

/// What is read of a `ViewDefinition`, of any release. Its select, where and
/// constant elements are the same in every release; what differs is the
/// resource type it names, and what it may contain.
///
/// `ViewDefinition` is not a shared resource, so each release has its own
/// struct: SQL on FHIR's definition, kept as published, has `contained` (the
/// release's resources) and `resource` (a required binding to the release's
/// resource types). Dropping both would make it shared and this trait
/// unneeded, at the cost of conformance.
///
/// Each release's `ViewDefinition` is one, and
/// [`Resource::as_view_definition`] answers with it.
pub trait ViewDefinitionView: Send + Sync {
    /// The resource type it runs over.
    fn resource(&self) -> Option<&str>;
    fn select(&self) -> &[ViewDefinitionSelect];
    fn where_(&self) -> &[ViewDefinitionWhere];
    fn constant(&self) -> &[ViewDefinitionConstant];
}

/// What is read of a `Group`, of any release: who is in it.
pub trait GroupView: Send + Sync {
    /// The entity of each member, in order.
    fn member_entities(&self) -> Vec<&Reference>;
}

impl Resource {
    /// This resource read as a `ViewDefinition`, or `None` if it is another
    /// type.
    #[must_use]
    pub fn as_view_definition(&self) -> Option<&dyn ViewDefinitionView> {
        match self {
            Resource::R4(r4::Resource::ViewDefinition(definition)) => Some(definition),
            Resource::R4(_) => None,
        }
    }

    /// This resource read as a `Group`, or `None` if it is another type.
    #[must_use]
    pub fn as_group(&self) -> Option<&dyn GroupView> {
        match self {
            Resource::R4(r4::Resource::Group(group)) => Some(group),
            Resource::R4(_) => None,
        }
    }
}

impl ViewDefinitionView for r4::ViewDefinition {
    fn resource(&self) -> Option<&str> {
        self.resource.as_str()
    }

    fn select(&self) -> &[ViewDefinitionSelect] {
        &self.select
    }

    fn where_(&self) -> &[ViewDefinitionWhere] {
        self.where_.as_deref().unwrap_or_default()
    }

    fn constant(&self) -> &[ViewDefinitionConstant] {
        self.constant.as_deref().unwrap_or_default()
    }
}

impl GroupView for r4::Group {
    fn member_entities(&self) -> Vec<&Reference> {
        self.member
            .iter()
            .flatten()
            .map(|member| member.entity.as_ref())
            .collect()
    }
}
