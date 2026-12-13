/// FHIR Access
use crate::types::SupportedFHIRVersions;
use haste_fhir_client::request::HistoryRequest;
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::r4::generated::resources::Resource;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId, claims::UserTokenClaims};

#[derive(Clone)]
pub struct ResourceHistoryValue {
    pub resource: Resource,
    pub request_method: String,
}

#[derive(PartialEq, Eq)]
pub enum CachePolicy {
    NoCache,
    Cache,
}

pub trait FHIRRepository: Sized {
    fn create(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        user: &UserTokenClaims,
        fhir_version: &SupportedFHIRVersions,
        resource: Resource,
    ) -> impl Future<Output = Result<Resource, OperationOutcomeError>> + Send;

    fn update(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        user: &UserTokenClaims,
        fhir_version: &SupportedFHIRVersions,
        resource: Resource,
        id: &str,
    ) -> impl Future<Output = Result<Resource, OperationOutcomeError>> + Send;

    fn delete(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        user: &UserTokenClaims,
        fhir_version: &SupportedFHIRVersions,
        resource: Resource,
        id: &str,
    ) -> impl Future<Output = Result<Resource, OperationOutcomeError>> + Send;

    fn read_by_version_ids(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        version_id: &[&VersionId],
        cache_policy: CachePolicy,
    ) -> impl Future<Output = Result<Vec<Resource>, OperationOutcomeError>> + Send;
    /// The version `version_id` of the resource `resource_type/resource_id`:
    /// `None` when the resource has no such version, which includes a
    /// version id that belongs to another resource.
    fn read_version(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        resource_id: &ResourceId,
        version_id: &VersionId,
    ) -> impl Future<Output = Result<Option<Resource>, OperationOutcomeError>> + Send;
    fn read_latest(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        resource_id: &ResourceId,
    ) -> impl Future<Output = Result<Option<Resource>, OperationOutcomeError>> + Send;
    /// [`Self::read_latest`] for many keys in one round trip: the current
    /// version of each `(type, id)` that exists and is not deleted, in no
    /// particular order. A key that does not resolve is left out.
    fn read_latest_many(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        keys: &[(AnyResourceType, ResourceId)],
    ) -> impl Future<Output = Result<Vec<Resource>, OperationOutcomeError>> + Send;
    fn history(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        request: &HistoryRequest,
    ) -> impl Future<Output = Result<Vec<ResourceHistoryValue>, OperationOutcomeError>> + Send;
    fn transaction(
        &self,
        register: bool,
    ) -> impl Future<Output = Result<Self, OperationOutcomeError>> + Send;
    fn in_transaction(&self) -> bool;
    fn commit(self) -> impl Future<Output = Result<(), OperationOutcomeError>> + Send;
    fn rollback(self) -> impl Future<Output = Result<(), OperationOutcomeError>> + Send;
}
