//! What the server reads of an `OperationDefinition`: where the operation is
//! invoked, and its parameters.

use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
use crate::shared::generated::{
    terminology::{BoundCode, OperationParameterUse},
    types::Extension,
};

/// What is read of an `OperationDefinition`, of any release: enough to find
/// the operation an invocation names, check what it is invoked with, and
/// describe it.
///
/// Each release's `OperationDefinition` is one, and
/// [`Resource::as_operation_definition`] answers with it. Its methods read the
/// resource in place. Those that return a list build it.
pub trait OperationDefinitionView: Send + Sync {
    fn id(&self) -> Option<&str>;
    fn url(&self) -> Option<&str>;
    fn name(&self) -> Option<&str>;
    fn title(&self) -> Option<&str>;
    /// The name it is invoked by, without the `$`.
    fn code(&self) -> Option<&str>;
    fn description(&self) -> Option<&str>;
    /// Whether it is invoked at the system level.
    fn system(&self) -> bool;
    /// Whether it is invoked on a resource type.
    fn type_(&self) -> bool;
    /// Whether it is invoked on a resource.
    fn instance(&self) -> bool;
    /// `affectsState`, `None` when the definition does not say.
    fn affects_state(&self) -> Option<bool>;
    /// The resource types it is defined on, in order. None means any.
    fn resource_types(&self) -> Vec<&str>;
    /// Whether it is defined on `resource_type`: it lists none, or lists it.
    fn is_defined_on(&self, resource_type: &str) -> bool;
    fn extension(&self) -> &[Extension];
    /// Its parameters, in and out, in order.
    fn parameters(&self) -> Vec<&dyn OperationParameterView>;
}

/// What is read of a parameter of an `OperationDefinition`, of any release.
pub trait OperationParameterView: Send + Sync {
    fn name(&self) -> Option<&str>;
    fn use_(&self) -> &BoundCode<OperationParameterUse>;
    fn min(&self) -> Option<i64>;
    /// `*`, or a number.
    fn max(&self) -> Option<&str>;
    fn documentation(&self) -> Option<&str>;
    /// The type of its value or resource, or `None` for one made of parts.
    fn type_(&self) -> Option<&str>;
    /// Its parts, in order.
    fn part(&self) -> Vec<&dyn OperationParameterView>;
}

impl Resource {
    /// This resource read as an `OperationDefinition`, or `None` if it is
    /// another type.
    #[must_use]
    pub fn as_operation_definition(&self) -> Option<&dyn OperationDefinitionView> {
        match self {
            Resource::R4(r4::Resource::OperationDefinition(definition)) => Some(definition),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::OperationDefinition(definition)) => Some(definition),
            Resource::R4(_) => None,
            #[cfg(feature = "r5")]
            Resource::R5(_) => None,
        }
    }

    /// This resource as the `OperationDefinition` of its release, owned.
    ///
    /// # Errors
    ///
    /// Returns the resource as it is if it is another type.
    // The error is the resource handed back, no larger than what `Ok` holds.
    #[allow(clippy::result_large_err)]
    pub fn into_operation_definition(self) -> Result<Box<dyn OperationDefinitionView>, Resource> {
        match self {
            Resource::R4(r4::Resource::OperationDefinition(definition)) => Ok(Box::new(definition)),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::OperationDefinition(definition)) => Ok(Box::new(definition)),
            resource @ Resource::R4(_) => Err(resource),
            #[cfg(feature = "r5")]
            resource @ Resource::R5(_) => Err(resource),
        }
    }
}

/// The views of a release's `OperationDefinition`, written once: each release names the elements
/// alike.
macro_rules! operation_definition_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            impl OperationDefinitionView for $r::OperationDefinition {
                fn id(&self) -> Option<&str> {
                    self.id.as_deref()
                }

                fn url(&self) -> Option<&str> {
                    self.url.as_ref().and_then(|url| url.value.as_deref())
                }

                fn name(&self) -> Option<&str> {
                    self.name.value.as_deref()
                }

                fn title(&self) -> Option<&str> {
                    self.title.as_ref().and_then(|title| title.value.as_deref())
                }

                fn code(&self) -> Option<&str> {
                    self.code.value.as_deref()
                }

                fn description(&self) -> Option<&str> {
                    self.description
                        .as_ref()
                        .and_then(|description| description.value.as_deref())
                }

                fn system(&self) -> bool {
                    self.system.value.unwrap_or(false)
                }

                fn type_(&self) -> bool {
                    self.type_.value.unwrap_or(false)
                }

                fn instance(&self) -> bool {
                    self.instance.value.unwrap_or(false)
                }

                fn affects_state(&self) -> Option<bool> {
                    self.affectsState.as_ref().and_then(|affects| affects.value)
                }

                fn resource_types(&self) -> Vec<&str> {
                    self.resource
                        .iter()
                        .flatten()
                        .filter_map(BoundCode::as_str)
                        .collect()
                }

                fn is_defined_on(&self, resource_type: &str) -> bool {
                    match self.resource.as_deref() {
                        None | Some([]) => true,
                        Some(types) => types
                            .iter()
                            .any(|listed| listed.as_str() == Some(resource_type)),
                    }
                }

                fn extension(&self) -> &[Extension] {
                    self.extension.as_deref().unwrap_or_default()
                }

                fn parameters(&self) -> Vec<&dyn OperationParameterView> {
                    self.parameter
                        .iter()
                        .flatten()
                        .map(|parameter| parameter as &dyn OperationParameterView)
                        .collect()
                }
            }

            impl OperationParameterView for $r::OperationDefinitionParameter {
                fn name(&self) -> Option<&str> {
                    self.name.value.as_deref()
                }

                fn use_(&self) -> &BoundCode<OperationParameterUse> {
                    &self.use_
                }

                fn min(&self) -> Option<i64> {
                    self.min.value
                }

                fn max(&self) -> Option<&str> {
                    self.max.value.as_deref()
                }

                fn documentation(&self) -> Option<&str> {
                    self.documentation
                        .as_ref()
                        .and_then(|documentation| documentation.value.as_deref())
                }

                fn type_(&self) -> Option<&str> {
                    self.type_.as_ref().and_then(BoundCode::as_str)
                }

                fn part(&self) -> Vec<&dyn OperationParameterView> {
                    self.part
                        .iter()
                        .flatten()
                        .map(|part| part as &dyn OperationParameterView)
                        .collect()
                }
            }
        };
    };
}

operation_definition_views!(R4, r4);
#[cfg(feature = "r5")]
operation_definition_views!(R5, r5);
