use haste_fhir_model::Bundle;
use haste_fhir_model::Parameters;
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use json_patch::Patch;

use crate::{
    request::{FHIRRequest, FHIRResponse},
    url::ParsedParameters,
};

#[cfg(feature = "axum")]
pub mod axum;
pub mod canonical_resolver;
#[cfg(feature = "http")]
pub mod http;
pub mod request;
pub mod url;

/// Redacts the value of a string when printed, for use in debug implementations of request types that may contain sensitive information.
fn redact<V>(_: &V, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    write!(f, "***")
}

pub trait FHIRClient<CTX, Error>: Send + Sync {
    fn request(
        &self,
        ctx: CTX,
        request: FHIRRequest,
    ) -> impl Future<Output = Result<FHIRResponse, Error>> + Send;

    /// The project's `CapabilityStatement`, of its release.
    fn capabilities(
        &self,
        ctx: CTX,
    ) -> impl Future<Output = Result<Resource, OperationOutcomeError>> + Send;

    fn search_system(
        &self,
        ctx: CTX,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;
    fn search_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;

    fn create(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        resource: Resource,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn update(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        resource: Resource,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn conditional_update(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
        resource: Resource,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn patch(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        patches: Patch,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn read(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
    ) -> impl Future<Output = Result<Option<Resource>, Error>> + Send;

    fn vread(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        version_id: String,
    ) -> impl Future<Output = Result<Option<Resource>, Error>> + Send;

    fn delete_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn delete_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn delete_system(
        &self,
        ctx: CTX,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn history_system(
        &self,
        ctx: CTX,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;

    fn history_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;

    fn history_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        parameters: ParsedParameters,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;

    fn invoke_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        operation: String,
        parameters: Parameters,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn invoke_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        operation: String,
        parameters: Parameters,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn invoke_system(
        &self,
        ctx: CTX,
        operation: String,
        parameters: Parameters,
    ) -> impl Future<Output = Result<Resource, Error>> + Send;

    fn transaction(
        &self,
        ctx: CTX,
        bundle: Bundle,
    ) -> impl Future<Output = Result<Bundle, Error>> + Send;

    fn batch(&self, ctx: CTX, bundle: Bundle)
    -> impl Future<Output = Result<Bundle, Error>> + Send;
}
