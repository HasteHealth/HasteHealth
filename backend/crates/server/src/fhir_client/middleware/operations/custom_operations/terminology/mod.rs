use crate::fhir_client::{ServerCTX, middleware::Backend};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_model::types::FHIRUri;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_terminology::ValueSetSource;
use std::sync::Arc;

/// A release's `valueset_expand_op` and `valueset_validate_code_op`, written
/// once: each release's generated `$expand` and `$validate-code` read the same
/// parameters. The outputs `$validate-code` adds in that release, which none
/// fills, are named in braces.
macro_rules! executors {
    ($expand:ident, $validate_code:ident { $($unfilled:ident),* }) => {
        /// `ValueSet/$expand`.
        pub fn valueset_expand_op<B: $crate::fhir_client::middleware::Backend>()
        -> haste_fhir_ops::OperationExecutor<
            $crate::fhir_client::middleware::operations::ServerOperationContext<B>,
            $expand::Input,
            $expand::Output,
        > {
            use haste_fhir_terminology::FHIRTerminology;
            haste_fhir_ops::OperationExecutor::new(
                &$expand::OPERATION_DEFINITION,
                Box::new(
                    |context: $crate::fhir_client::middleware::operations::ServerOperationContext<B>,
                     _tenant: haste_jwt::TenantId,
                     _project: haste_jwt::ProjectId,
                     request: &haste_fhir_client::request::InvocationRequest,
                     input: $expand::Input| {
                        // Resolved before the future so it does not borrow `request`.
                        let id = super::terminology::instance_id(request);
                        Box::pin(async move {
                            let value_set = super::terminology::value_set_of(
                                context.ctx.clone(),
                                id,
                                input.valueSet,
                                input.url,
                            )
                            .await?;
                            let return_ = context
                                .state
                                .terminology
                                .expand(
                                    $crate::fhir_client::resolver::ServerCTXResolver::new(
                                        context.ctx,
                                    ),
                                    value_set,
                                )
                                .await?;

                            Ok($expand::Output { return_ })
                        })
                    },
                ),
            )
        }

        /// `ValueSet/$validate-code`.
        pub fn valueset_validate_code_op<B: $crate::fhir_client::middleware::Backend>()
        -> haste_fhir_ops::OperationExecutor<
            $crate::fhir_client::middleware::operations::ServerOperationContext<B>,
            $validate_code::Input,
            $validate_code::Output,
        > {
            use haste_fhir_terminology::FHIRTerminology;
            haste_fhir_ops::OperationExecutor::new(
                &$validate_code::OPERATION_DEFINITION,
                Box::new(
                    |context: $crate::fhir_client::middleware::operations::ServerOperationContext<B>,
                     _tenant: haste_jwt::TenantId,
                     _project: haste_jwt::ProjectId,
                     request: &haste_fhir_client::request::InvocationRequest,
                     input: $validate_code::Input| {
                        // Resolved before the future so it does not borrow `request`.
                        let id = super::terminology::instance_id(request);
                        Box::pin(async move {
                            let value_set = super::terminology::value_set_of(
                                context.ctx.clone(),
                                id,
                                input.valueSet,
                                input.url,
                            )
                            .await?;
                            let resolver =
                                $crate::fhir_client::resolver::ServerCTXResolver::new(context.ctx);
                            let validation = context
                                .state
                                .terminology
                                .validate(resolver, value_set, input.code)
                                .await?;

                            Ok($validate_code::Output {
                                result: haste_fhir_model::types::FHIRBoolean {
                                    value: Some(validation.result),
                                    ..Default::default()
                                },
                                display: None,
                                message: Some(haste_fhir_model::types::FHIRString {
                                    value: Some(validation.message),
                                    ..Default::default()
                                }),
                                $($unfilled: None,)*
                            })
                        })
                    },
                ),
            )
        }
    };
}
pub(super) use executors;

/// The id of the ValueSet an instance-level invocation (`ValueSet/{id}/$op`)
/// targets. Type and system level invocations name the ValueSet in their
/// parameters instead.
pub(in crate::fhir_client::middleware::operations::custom_operations) fn instance_id(
    request: &InvocationRequest,
) -> Option<String> {
    match request {
        InvocationRequest::Instance(instance) => Some(instance.id.clone()),
        InvocationRequest::Type(_) | InvocationRequest::System(_) => None,
    }
}

/// Read the instance's ValueSet. A read falls back to the release's
/// definitions, so ones such as `administrative-gender` resolve here as they
/// do in a search.
async fn read_value_set<B: Backend>(
    ctx: Arc<ServerCTX<B>>,
    id: String,
) -> Result<Resource, OperationOutcomeError> {
    match ctx
        .client
        .read(ctx.clone(), AnyResourceType::ValueSet, id.clone())
        .await?
    {
        Some(resource) if resource.as_value_set().is_some() => Ok(resource),
        _ => Err(OperationOutcomeError::error(
            IssueType::not_found(),
            format!("ValueSet '{id}' not found."),
        )),
    }
}

/// The value set an invocation is about: the instance it is invoked on, else
/// the one its `valueSet` parameter gives, else the one its `url` names.
pub(in crate::fhir_client::middleware::operations::custom_operations) async fn value_set_of<
    B: Backend,
>(
    ctx: Arc<ServerCTX<B>>,
    request: Option<String>,
    given: Option<Resource>,
    url: Option<FHIRUri>,
) -> Result<Option<ValueSetSource>, OperationOutcomeError> {
    let given = match request {
        Some(id) => Some(read_value_set(ctx, id).await?),
        None => given,
    };

    Ok(ValueSetSource::of(given, url.and_then(|url| url.value)))
}
