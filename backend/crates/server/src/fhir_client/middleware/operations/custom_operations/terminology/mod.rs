use crate::fhir_client::{ServerCTX, middleware::Backend};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_model::types::FHIRUri;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_terminology::ValueSetSource;
use std::sync::Arc;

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

/// Read the instance's ValueSet. A read falls back to the system tenant, so
/// shared artifacts such as `administrative-gender` resolve here as they do
/// in a search.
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
