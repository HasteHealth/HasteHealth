use haste_fhir_model::sqlx::FHIRJson;
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId};

use crate::types::FHIRMethod;

#[derive(Clone)]
pub struct ResourcePollingValue {
    pub id: ResourceId,
    pub resource_type: AnyResourceType,
    pub version_id: String,
    pub project: ProjectId,
    pub tenant: TenantId,
    pub resource: FHIRJson<Resource>,
    pub sequence: i64,
    pub fhir_method: FHIRMethod,
}

pub trait ResourceSequential {
    /// The highest `resources.sequence` a consumer may read up to without
    /// skipping a row that is still being written: every row at or below it
    /// that will ever commit is visible to any snapshot taken after this call
    /// returns.
    fn max_safe_sequence(&self) -> impl Future<Output = Result<i64, OperationOutcomeError>> + Send;

    /// The project's rows with `sequence_id < sequence <= safe_sequence`, in
    /// sequence order. `safe_sequence` must come from a
    /// [`max_safe_sequence`](Self::max_safe_sequence) call that returned
    /// before this query's snapshot was taken.
    fn get_sequence(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        sequence_id: u64,
        safe_sequence: i64,
        count: Option<u64>,
    ) -> impl Future<Output = Result<Vec<ResourcePollingValue>, OperationOutcomeError>> + Send;

    /// The project's resources of `resource_type` as they stood at
    /// `sequence`: of each one, the latest version at or below it, unless
    /// that version deleted it. In sequence order. `sequence` is at or below
    /// a watermark, as [`get_sequence`](Self::get_sequence)'s upper bound is.
    ///
    /// Every version the project has of the type is visited to find the
    /// latest of each resource, so the read grows with the type's history in
    /// the project, not with the resources that still stand. Only the latest
    /// versions are returned.
    fn latest_versions_of_type_as_of(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        sequence: i64,
    ) -> impl Future<Output = Result<Vec<ResourcePollingValue>, OperationOutcomeError>> + Send;

    /// Every write to the project's resources of `resource_type` with
    /// `after < sequence <= up_to`, deletes among them, in sequence order.
    /// `up_to` is at or below a watermark, as
    /// [`get_sequence`](Self::get_sequence)'s upper bound is.
    fn writes_of_type(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        after: i64,
        up_to: i64,
    ) -> impl Future<Output = Result<Vec<ResourcePollingValue>, OperationOutcomeError>> + Send;
}
