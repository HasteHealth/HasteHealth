use crate::fhir_client::{
    ServerCTX,
    middleware::{Backend, operations::ServerOperationContext},
};
use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::generated::ViewDefinitionRun;
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::r4::generated::{
    resources::Resource,
    terminology::IssueType,
    types::{FHIRString, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, TenantId};
use haste_sql_on_fhir::ReadMany;
use std::sync::Arc;

/// How many of a run's scope resources are read at once.
const SCOPE_READS_AT_ONCE: usize = 16;

/// One of the resources that scope a run, read as the caller.
async fn read_as_caller<B: Backend>(
    ctx: Arc<ServerCTX<B>>,
    resource_type: AnyResourceType,
    id: String,
) -> Result<Option<Resource>, OperationOutcomeError> {
    ctx.client.read(ctx.clone(), resource_type, id).await
}

/// Reads the resources that scope a run (its `patient` and `group`s) through the caller's
/// client, as the view's own resources are read: each is a read the caller's scopes and
/// policies must allow, and one they refuse fails the run.
fn read_many<B: Backend>() -> ReadMany<Arc<ServerCTX<B>>> {
    Arc::new(
        |ctx: Arc<ServerCTX<B>>, keys: Vec<(AnyResourceType, String)>| {
            Box::pin(async move {
                let reads = keys
                    .into_iter()
                    .map(|(resource_type, id)| read_as_caller(ctx.clone(), resource_type, id));
                let found: Vec<Option<Resource>> = stream::iter(reads)
                    .buffered(SCOPE_READS_AT_ONCE)
                    .try_collect()
                    .await?;
                Ok(found.into_iter().flatten().collect())
            })
        },
    )
}

/// At instance level the view is the ViewDefinition in the URL
/// (`ViewDefinition/[id]/$viewdefinition-run`), so `viewReference` is set from
/// it and neither view parameter may be sent.
fn with_instance_view(
    input: ViewDefinitionRun::Input,
    instance_id: Option<String>,
) -> Result<ViewDefinitionRun::Input, OperationOutcomeError> {
    let Some(id) = instance_id else {
        return Ok(input);
    };

    if input.viewReference.is_some() || input.viewResource.is_some() {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "viewReference and viewResource are not allowed at instance level: the view is the \
             ViewDefinition in the URL."
                .to_string(),
        ));
    }

    Ok(ViewDefinitionRun::Input {
        viewReference: Some(Reference {
            reference: Some(Box::new(FHIRString {
                value: Some(format!("{}/{id}", AnyResourceType::ViewDefinition.as_ref())),
                ..Default::default()
            })),
            ..Default::default()
        }),
        ..input
    })
}

pub fn view_definition_run<B: Backend>()
-> OperationExecutor<ServerOperationContext<B>, ViewDefinitionRun::Input, ViewDefinitionRun::Output>
{
    OperationExecutor::new(
        &ViewDefinitionRun::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             request: &InvocationRequest,
             input: ViewDefinitionRun::Input| {
                let instance_id = match request {
                    InvocationRequest::Instance(instance) => Some(instance.id.clone()),
                    InvocationRequest::Type(_) | InvocationRequest::System(_) => None,
                };

                Box::pin(async move {
                    let input = with_instance_view(input, instance_id)?;
                    let read_many = read_many::<B>();

                    let output = haste_sql_on_fhir::view_definition_run(
                        context.ctx.clone(),
                        context.ctx.client.clone(),
                        context.ctx.fhir_version.release(),
                        &read_many,
                        &input,
                        context.state.config.sql_on_fhir.run_limits(),
                    )
                    .await?;

                    Ok(output)
                })
            },
        ),
    )
}
