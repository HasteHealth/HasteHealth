use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Handler, Output, operation_definitions},
};
use haste_fhir_client::request::{
    FHIRInvokeInstanceResponse, FHIRInvokeSystemResponse, FHIRInvokeTypeResponse, FHIRRequest,
    FHIRResponse, InvocationRequest, InvokeResponse,
};
use haste_fhir_generated_ops::shared::HasteHealthRotateSecret;
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, Resource, shared::generated::resources::OperationOutcomeIssue,
    terminology::IssueType, views::OperationDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::{OperationInvocation, OperationOutput, defines};
use haste_operation_executor::{
    providers::deno_embedded::pool::DenoPool, traits::OperationExecutor,
};
use std::{ops::Deref, sync::Arc};

mod custom_operations;

/// What a built-in operation runs with: the caller's context and the state
/// of the pipeline that invoked it.
pub struct ServerOperationContext<B: Backend> {
    pub ctx: Arc<ServerCTX<B>>,
    pub state: ClientState<B>,
}

impl<B: Backend> ServerOperationContext<B> {
    /// The `OperationOutcome` of `issue`, of the project's release.
    pub fn outcome(&self, issue: Vec<OperationOutcomeIssue>) -> Resource {
        self.ctx.fhir_version.release().outcome(issue)
    }
}

type BuiltinOperation<B> = Box<dyn OperationInvocation<ServerOperationContext<B>>>;

/// Ends the operation lane: runs the server's built-in operations, and a
/// project's own OperationDefinitions through the Deno executor.
pub struct Operations<B: Backend> {
    builtins: Vec<BuiltinOperation<B>>,
    deno_pool: Arc<DenoPool>,
}

impl<B: Backend> Operations<B> {
    /// `deno_pool` should be a pool shared across all routes/clients derived
    /// from the same server rather than a freshly-constructed one -- see
    /// [`crate::fhir_client::ServerClientConfigBuilder::deno_pool`].
    pub fn new(deno_pool: Arc<DenoPool>) -> Self {
        let builtins: Vec<BuiltinOperation<B>> = vec![
            Box::new(custom_operations::view_definition_run()),
            Box::new(custom_operations::r4::valueset_expand_op()),
            Box::new(custom_operations::project_information_op()),
            Box::new(custom_operations::active_refresh_tokens_op()),
            Box::new(custom_operations::approved_scopes_op()),
            Box::new(custom_operations::delete_approved_scope_op()),
            Box::new(custom_operations::delete_refresh_token_op()),
            Box::new(custom_operations::endpoint_metadata_op()),
            Box::new(custom_operations::idp_registration_info_op()),
            Box::new(custom_operations::rotate_secret_op()),
            Box::new(custom_operations::evaluate_policy_op()),
            Box::new(custom_operations::validate_resource_op()),
            Box::new(custom_operations::r4::valueset_validate_code_op()),
            Box::new(custom_operations::hl7v2_parse_op()),
            Box::new(custom_operations::indexing_errors_op()),
            Box::new(custom_operations::tenant_customization_op()),
            Box::new(custom_operations::tenant_branding_op()),
            Box::new(custom_operations::r4::patient_everything()),
            Box::new(custom_operations::r5::patient_everything()),
            Box::new(custom_operations::r5::valueset_expand_op()),
            Box::new(custom_operations::r5::valueset_validate_code_op()),
            Box::new(custom_operations::smart_launch_op()),
            Box::new(custom_operations::implementation_guide_install_op()),
            Box::new(custom_operations::implementation_guide_uninstall_op()),
        ];

        Operations {
            builtins,
            deno_pool,
        }
    }

    /// The OperationDefinitions of the operations implemented here, which
    /// take precedence over a project's own.
    pub fn operation_definitions(&self) -> operation_definitions::Builtins {
        self.builtins
            .iter()
            .map(|operation| operation.definition())
            .collect()
    }

    /// The built-in operation whose definition, as `release` reads it,
    /// defines `request`: its code, at that level, on that resource type.
    fn find_operation(
        &self,
        release: FHIRRelease,
        request: &InvocationRequest,
    ) -> Option<&dyn OperationInvocation<ServerOperationContext<B>>> {
        self.builtins
            .iter()
            .find(|operation| {
                operation
                    .definition()
                    .view(release)
                    .is_some_and(|definition| defines(definition, request))
            })
            .map(|operation| operation.as_ref())
    }
}

/// The project's (custom, tenant-authored) `OperationDefinition` that defines
/// `request`, if there is one, of the project's release. The search lists
/// built-ins too, but none defines the request or the caller would have run it
/// instead.
async fn find_custom_operation<B: Backend>(
    ctx: &Arc<ServerCTX<B>>,
    request: &InvocationRequest,
) -> Result<Option<Box<dyn OperationDefinitionView>>, OperationOutcomeError> {
    let (code, level, _) = invocation(request);
    let bundle = ctx
        .client
        .search_type(
            ctx.clone(),
            AnyResourceType::OperationDefinition,
            vec![
                ("code".to_string(), vec![code.to_string()]),
                (level.to_string(), vec!["true".to_string()]),
            ]
            .into(),
        )
        .await?;

    Ok(bundle
        .entry
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| entry.resource)
        .find(|resource| {
            resource
                .as_operation_definition()
                .is_some_and(|definition| defines(definition, request))
        })
        .and_then(|resource| Resource::into_operation_definition(*resource).ok()))
}

/// The `OperationDefinition` an invocation names, of the project's release: a
/// built-in's, or the project's own.
enum Definition {
    Builtin(&'static dyn OperationDefinitionView),
    Project(Box<dyn OperationDefinitionView>),
}

impl Deref for Definition {
    type Target = dyn OperationDefinitionView;

    fn deref(&self) -> &Self::Target {
        match self {
            Definition::Builtin(definition) => *definition,
            Definition::Project(definition) => definition.as_ref(),
        }
    }
}

/// The OperationDefinition that defines `request`: a built-in's, or else the
/// project's own.
pub async fn operation_definition<B: Backend>(
    ctx: &Arc<ServerCTX<B>>,
    request: &InvocationRequest,
) -> Result<impl Deref<Target = dyn OperationDefinitionView>, OperationOutcomeError> {
    let release = ctx.fhir_version.release();
    if let Some(builtin) = ctx
        .client
        .builtin_operations()
        .iter()
        .filter_map(|builtin| builtin.view(release))
        .find(|builtin| defines(*builtin, request))
    {
        return Ok(Definition::Builtin(builtin));
    }
    find_custom_operation(ctx, request)
        .await?
        .map(Definition::Project)
        .ok_or_else(|| not_defined(request))
}

/// Whether the built-in operation with this code answers with a secret. Such
/// an operation runs only while its caller waits: a job keeps its output for
/// every later read of the job.
fn answers_a_secret(code: &str) -> bool {
    code == HasteHealthRotateSecret::CODE
}

/// The error for a built-in that answers with a secret, asked to run as a job.
fn not_as_a_job(request: &InvocationRequest) -> OperationOutcomeError {
    let (code, _, _) = invocation(request);
    OperationOutcomeError::error(
        IssueType::invalid(),
        format!(
            "Operation '{code}' answers with a secret, which a job would keep. Invoke it \
             without 'Prefer: respond-async'."
        ),
    )
}

/// The error for an invocation that neither a built-in nor the project defines.
fn not_defined(request: &InvocationRequest) -> OperationOutcomeError {
    let (code, _, invoked) = invocation(request);
    OperationOutcomeError::error(
        IssueType::not_found(),
        format!("No operation '{code}' is defined {invoked}."),
    )
}

/// What `request` invokes: the code, the OperationDefinition search parameter
/// for its level, and where, for an error message.
fn invocation(request: &InvocationRequest) -> (&str, &'static str, String) {
    match request {
        InvocationRequest::Instance(request) => (
            request.operation.name(),
            "instance",
            format!("on {} instances", request.resource_type.as_ref()),
        ),
        InvocationRequest::Type(request) => (
            request.operation.name(),
            "type",
            format!("on the {} type", request.resource_type.as_ref()),
        ),
        InvocationRequest::System(request) => (
            request.operation.name(),
            "system",
            "at the system level".to_string(),
        ),
    }
}

/// The response to `request`, at the level it was invoked at. The typed client
/// methods (`invoke_instance`, `invoke_type`) only accept their own level.
fn invoke_response(request: &InvocationRequest, resource: Resource) -> FHIRResponse {
    FHIRResponse::Invoke(match request {
        InvocationRequest::Instance(_) => {
            InvokeResponse::Instance(FHIRInvokeInstanceResponse { resource })
        }
        InvocationRequest::Type(_) => InvokeResponse::Type(FHIRInvokeTypeResponse { resource }),
        InvocationRequest::System(_) => {
            InvokeResponse::System(FHIRInvokeSystemResponse { resource })
        }
    })
}

impl<B: Backend> Handler<B> for Operations<B> {
    fn handle<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
    ) -> Output<'a> {
        Box::pin(async move {
            let FHIRRequest::Invocation(invoke_request) = &request else {
                return Err(OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "Operation not supported".to_string(),
                ));
            };

            let release = ctx.fhir_version.release();
            let builtin = self.find_operation(release, invoke_request);
            let custom = match builtin {
                Some(_) => None,
                None => Some(
                    find_custom_operation(&ctx, invoke_request)
                        .await?
                        .ok_or_else(|| not_defined(invoke_request))?,
                ),
            };

            // `Prefer: respond-async`: the operation exists and the request
            // has passed every check before this point, so queue it and
            // answer 202. The worker runs it through this same pipeline later.
            if ctx.prefer_async {
                if builtin.is_some() && answers_a_secret(invocation(invoke_request).0) {
                    return Err(not_as_a_job(invoke_request));
                }
                return crate::jobs::operation::submit(
                    state.repo.as_ref(),
                    state.config.as_ref(),
                    ctx.as_ref(),
                    invoke_request,
                )
                .await;
            }

            if let Some(operation) = builtin {
                let output = operation
                    .execute(
                        ServerOperationContext {
                            state: state.clone(),
                            ctx: ctx.clone(),
                        },
                        ctx.tenant.clone(),
                        ctx.project.clone(),
                        release,
                        invoke_request,
                    )
                    .await?;

                return Ok(invoke_response(invoke_request, output));
            }

            let operation_definition = custom.ok_or_else(|| not_defined(invoke_request))?;
            let output = self
                .deno_pool
                .execute_operation(
                    ctx.clone(),
                    release,
                    ctx.client.clone(),
                    operation_definition.as_ref(),
                    invoke_request,
                )
                .await?;

            let output = OperationOutput::Parameters(output).into_resource(release)?;
            Ok(invoke_response(invoke_request, output))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_generated_ops::shared::ProjectInformation;

    #[test]
    fn only_an_operation_that_answers_a_secret_is_kept_from_a_job() {
        assert!(answers_a_secret(HasteHealthRotateSecret::CODE));
        assert!(!answers_a_secret(ProjectInformation::CODE));
    }
}
