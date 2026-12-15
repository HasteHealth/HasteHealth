use std::{pin::Pin, sync::Arc};

use haste_fhir_client::request::InvocationRequest;
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{
    Parameters, Resource,
    r4::generated::resources::{OperationDefinition, ParametersParameter},
    terminology::IssueType,
    views::OperationDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};

#[cfg(feature = "derive")]
pub mod derive;

pub enum Param<
    T: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<Vec<ParametersParameter>>,
> {
    Value(T),
    Parameters(Parameters),
}

impl<
    T: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<Vec<ParametersParameter>>,
> Param<T>
{
    pub fn as_parameters(self) -> Parameters {
        match self {
            Param::Value(v) => {
                let parameter: Vec<ParametersParameter> = v.into();
                Parameters {
                    parameter: Some(parameter.into_iter().map(Into::into).collect()),
                    ..Default::default()
                }
            }
            Param::Parameters(p) => p,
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
    fn execute<'a>(
        &self,
        ctx: CTX,
        tenant: TenantId,
        project: ProjectId,
        request: &'a InvocationRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Resource, OperationOutcomeError>> + Send + 'a>>;
    /// The `OperationDefinition` this operation implements.
    fn operation_definition(&self) -> &'static OperationDefinition;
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
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<Vec<ParametersParameter>>
        + Send,
    O: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError> + Into<r4::Resource> + Send,
> {
    _ctx: std::marker::PhantomData<CTX>,
    operation_definition: &'static OperationDefinition,
    executor: Arc<Executor<CTX, I, O>>,
}

impl<
    CTX: Send,
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<Vec<ParametersParameter>>
        + Send,
    O: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError> + Into<r4::Resource> + Send,
> OperationExecutor<CTX, I, O>
{
    /// Runs the operation `operation_definition` (a generated module's
    /// `OPERATION_DEFINITION`) defines, when it's invoked where the definition
    /// allows.
    #[must_use]
    pub fn new(
        operation_definition: &'static OperationDefinition,
        executor: Executor<CTX, I, O>,
    ) -> Self {
        Self {
            _ctx: std::marker::PhantomData,
            executor: Arc::new(executor),
            operation_definition,
        }
    }
}

impl<
    CTX: Send + Sync + 'static,
    I: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<Vec<ParametersParameter>>
        + Send
        + 'static,
    O: TryFrom<Vec<ParametersParameter>, Error = OperationOutcomeError>
        + Into<r4::Resource>
        + Send
        + 'static,
> OperationInvocation<CTX> for OperationExecutor<CTX, I, O>
{
    fn execute<'a>(
        &self,
        ctx: CTX,
        tenant: TenantId,
        project: ProjectId,
        request: &'a InvocationRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Resource, OperationOutcomeError>> + Send + 'a>> {
        let executor = self.executor.clone();
        Box::pin(async move {
            let parameters = match request {
                InvocationRequest::Instance(instance_request) => &instance_request.parameters,
                InvocationRequest::Type(type_request) => &type_request.parameters,
                InvocationRequest::System(system_request) => &system_request.parameters,
            };

            // An operation's input reads R4's parameters until operations
            // are generated for each release.
            let parameter = parameters.parameter_to_r4().ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::not_supported(),
                    "The operation reads parameters of FHIR R4 only.".to_string(),
                )
            })?;
            let input = I::try_from(parameter)?;

            let output = (executor)(ctx, tenant, project, request, input).await?;

            Ok(Resource::R4(output.into()))
        })
    }

    fn operation_definition(&self) -> &'static OperationDefinition {
        self.operation_definition
    }
}
