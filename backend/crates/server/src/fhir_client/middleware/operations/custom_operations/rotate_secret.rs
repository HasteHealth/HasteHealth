use crate::{
    auth_n::client_secret,
    fhir_client::middleware::{Backend, operations::ServerOperationContext},
};
use haste_fhir_client::request::{FHIRInvokeInstanceRequest, InvocationRequest};
use haste_fhir_generated_ops::shared::HasteHealthRotateSecret;
use haste_fhir_model::{
    AnyResourceType,
    terminology::{BoundCode, IssueType},
    types::FHIRString,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::secret_elements;

fn refused(code: BoundCode<IssueType>, message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(code, message.to_string())
}

/// `ClientApplication/<id>/$rotate-secret`: gives the client a secret the
/// server generates, and returns it once.
///
/// The secret is set by an update of the client as the caller, so the caller
/// needs what any update of the client needs, and the secret is hashed and
/// taken out of the resource as on any write.
pub fn rotate_secret_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthRotateSecret::Input,
    HasteHealthRotateSecret::Output,
> {
    OperationExecutor::new(
        &HasteHealthRotateSecret::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             request: &InvocationRequest,
             _input: HasteHealthRotateSecret::Input| {
                let client_id = match request {
                    InvocationRequest::Instance(FHIRInvokeInstanceRequest {
                        resource_type: AnyResourceType::ClientApplication,
                        id,
                        ..
                    }) => Some(id.clone()),
                    _ => None,
                };

                Box::pin(async move {
                    let Some(client_id) = client_id else {
                        return Err(refused(
                            IssueType::invalid(),
                            "$rotate-secret is invoked on a ClientApplication.",
                        ));
                    };
                    let ctx = &context.ctx;

                    let mut client = ctx
                        .client
                        .read(
                            ctx.clone(),
                            AnyResourceType::ClientApplication,
                            client_id.clone(),
                        )
                        .await?
                        .ok_or_else(|| {
                            refused(IssueType::not_found(), "ClientApplication not found.")
                        })?;

                    let secret = client_secret::generate();
                    *secret_elements::secret_mut(&mut client).ok_or_else(|| {
                        refused(
                            IssueType::invalid(),
                            "The resource is not a ClientApplication.",
                        )
                    })? = Some(Box::new(FHIRString {
                        value: Some(secret.clone()),
                        ..Default::default()
                    }));

                    ctx.client
                        .update(
                            ctx.clone(),
                            AnyResourceType::ClientApplication,
                            client_id,
                            client,
                        )
                        .await?;

                    Ok(HasteHealthRotateSecret::Output {
                        secret: FHIRString {
                            value: Some(secret),
                            ..Default::default()
                        },
                    })
                })
            },
        ),
    )
}
