use std::{
    pin::Pin,
    sync::{Arc, OnceLock},
};

use haste_fhir_client::request::InvocationRequest;
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, Parameters, ParametersParameter, Resource,
    terminology::IssueType, views::OperationDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};

#[cfg(feature = "derive")]
pub mod derive;

const RELEASES: usize = FHIRRelease::ALL.len();

/// The `OperationDefinition` a generated operation module carries, read as
/// the release that asks for it, once.
pub struct Definition {
    json: &'static str,
    release: Option<FHIRRelease>,
    read: [OnceLock<Option<Resource>>; RELEASES],
}

impl Definition {
    /// The definition `json`, generated for `release`, or, with `None`, one
    /// every release defines alike.
    #[must_use]
    pub const fn new(json: &'static str, release: Option<FHIRRelease>) -> Self {
        Definition {
            json,
            release,
            read: [const { OnceLock::new() }; RELEASES],
        }
    }

    /// The definition as a resource of `release`. `None` if it is not defined
    /// for that release, or the release has no model.
    #[must_use]
    pub fn resource(&self, release: FHIRRelease) -> Option<&Resource> {
        if self.release.is_some_and(|own| own != release) {
            return None;
        }
        self.read[release as usize]
            .get_or_init(|| {
                release
                    .parse(AnyResourceType::OperationDefinition, self.json.as_bytes())
                    .ok()
            })
            .as_ref()
    }

    /// The definition read through its view, as [`Definition::resource`]
    /// answers.
    #[must_use]
    pub fn view(&self, release: FHIRRelease) -> Option<&dyn OperationDefinitionView> {
        self.resource(release)?.as_operation_definition()
    }
}

/// What an operation answers with: the one resource it returns, or its
/// output parameters.
// Built and taken apart once per response: a move costs less than a box.
#[allow(clippy::large_enum_variant)]
pub enum OperationOutput {
    Resource(Resource),
    Parameters(Parameters),
}

impl OperationOutput {
    /// The response's resource, of `release`.
    ///
    /// # Errors
    ///
    /// Not supported if `release` cannot hold the output parameters.
    pub fn into_resource(self, release: FHIRRelease) -> Result<Resource, OperationOutcomeError> {
        match self {
            OperationOutput::Resource(resource) => Ok(resource),
            OperationOutput::Parameters(parameters) => {
                release.parameters(parameters).ok_or_else(|| {
                    OperationOutcomeError::error(
                        IssueType::not_supported(),
                        format!(
                            "Operation output cannot be returned as FHIR {}.",
                            release.name()
                        ),
                    )
                })
            }
        }
    }
}

/// Whether `definition`, of any release, defines the operation `request`
/// invokes: its code, at a level it allows, on a resource type it's defined
/// on.
#[must_use]
pub fn defines(definition: &dyn OperationDefinitionView, request: &InvocationRequest) -> bool {
    let (operation, allowed, resource_type) = match request {
        InvocationRequest::System(request) => (&request.operation, definition.system(), None),
        InvocationRequest::Type(request) => (
            &request.operation,
            definition.type_(),
            Some(&request.resource_type),
        ),
        InvocationRequest::Instance(request) => (
            &request.operation,
            definition.instance(),
            Some(&request.resource_type),
        ),
    };

    definition.code() == Some(operation.name())
        && allowed
        && resource_type
            .is_none_or(|resource_type| definition.is_defined_on(resource_type.as_ref()))
}

/// Whether `a` and `b`, of any release, both define some invocation: the same
/// code at a level both allow, on a resource type both are defined on below
/// the system level.
#[must_use]
pub fn overlaps(a: &dyn OperationDefinitionView, b: &dyn OperationDefinitionView) -> bool {
    let same_code = a.code().is_some() && a.code() == b.code();
    let (a_types, b_types) = (a.resource_types(), b.resource_types());
    let shared_resource_type = a_types.is_empty()
        || b_types.is_empty()
        || a_types
            .iter()
            .any(|resource_type| b_types.contains(resource_type));

    same_code
        && ((a.system() && b.system())
            || (shared_resource_type
                && ((a.type_() && b.type_()) || (a.instance() && b.instance()))))
}

pub trait OperationInvocation<CTX: Send>: Send + Sync {
    /// Runs the operation for a project of `release`.
    fn execute<'a>(
        &self,
        ctx: CTX,
        tenant: TenantId,
        project: ProjectId,
        release: FHIRRelease,
        request: &'a InvocationRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Resource, OperationOutcomeError>> + Send + 'a>>;
    /// The `OperationDefinition` this operation implements.
    fn definition(&self) -> &'static Definition;
}

type Executor<CTX, I, O> = Box<
    dyn Fn(
            CTX,
            TenantId,
            ProjectId,
            &InvocationRequest,
            I,
        ) -> Pin<Box<dyn Future<Output = Result<O, OperationOutcomeError>> + Send>>
        + Send
        + Sync,
>;

pub struct OperationExecutor<
    CTX: Send,
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError> + Send,
    O: Into<OperationOutput> + Send,
> {
    _ctx: std::marker::PhantomData<CTX>,
    definition: &'static Definition,
    executor: Arc<Executor<CTX, I, O>>,
}

impl<
    CTX: Send,
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError> + Send,
    O: Into<OperationOutput> + Send,
> OperationExecutor<CTX, I, O>
{
    /// Runs the operation `definition` (a generated module's
    /// `OPERATION_DEFINITION`) defines, when it's invoked where the definition
    /// allows.
    #[must_use]
    pub fn new(definition: &'static Definition, executor: Executor<CTX, I, O>) -> Self {
        Self {
            _ctx: std::marker::PhantomData,
            executor: Arc::new(executor),
            definition,
        }
    }
}

impl<
    CTX: Send + Sync + 'static,
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError> + Send + 'static,
    O: Into<OperationOutput> + Send + 'static,
> OperationInvocation<CTX> for OperationExecutor<CTX, I, O>
{
    fn execute<'a>(
        &self,
        ctx: CTX,
        tenant: TenantId,
        project: ProjectId,
        release: FHIRRelease,
        request: &'a InvocationRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Resource, OperationOutcomeError>> + Send + 'a>> {
        let executor = self.executor.clone();
        Box::pin(async move {
            let parameters = match request {
                InvocationRequest::Instance(instance_request) => &instance_request.parameters,
                InvocationRequest::Type(type_request) => &type_request.parameters,
                InvocationRequest::System(system_request) => &system_request.parameters,
            };
            let input = I::try_from(parameters.parameter.clone().unwrap_or_default())?;

            let output = (executor)(ctx, tenant, project, request, input).await?;

            output.into().into_resource(release)
        })
    }

    fn definition(&self) -> &'static Definition {
        self.definition
    }
}
