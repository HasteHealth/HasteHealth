use crate::request_reflection::{Channel, RequestReflection};
use haste_fhir_client::{FHIRClient, request::FHIRRequest};
use haste_fhir_model::FHIRRelease;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use std::sync::Arc;

#[derive(Debug)]
pub struct PolicyEnvironment {
    pub tenant: TenantId,
    pub project: ProjectId,
    /// The project's FHIR release: a policy's resource types are read as its types.
    pub release: FHIRRelease,
    pub request: Arc<RequestReflection>,
}

impl PolicyEnvironment {
    /// `release` is the project's FHIR release. `channel` is how `request` reached
    /// the server, `%request.channel`.
    #[must_use]
    pub fn new(
        tenant: TenantId,
        project: ProjectId,
        release: FHIRRelease,
        request: FHIRRequest,
        channel: Channel,
    ) -> Self {
        Self {
            tenant,
            project,
            release,
            request: Arc::new(RequestReflection::new(request, channel)),
        }
    }
}

/// What evaluating a request needs: the request, and a client to look attributes up
/// through, with the context it sends.
pub struct PolicyContext<CTX, Client: FHIRClient<CTX, OperationOutcomeError>> {
    pub client: Arc<Client>,
    pub client_context: CTX,
    pub environment: PolicyEnvironment,
}

impl<CTX, Client: FHIRClient<CTX, OperationOutcomeError>> PolicyContext<CTX, Client> {
    pub fn new(client: Arc<Client>, client_context: CTX, environment: PolicyEnvironment) -> Self {
        Self {
            client,
            client_context,
            environment,
        }
    }
}
