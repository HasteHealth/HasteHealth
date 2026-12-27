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

/// A row whose resource could not be decoded: its type is one no release
/// has by that name, or its body is not a resource of that type in the
/// release the row was stored as. What identifies the row is read from its
/// own columns, so a reader can still say which row it is and go on past it.
#[derive(Clone, Debug)]
pub struct UndecodedRow {
    pub id: ResourceId,
    /// As the row names it.
    pub resource_type: String,
    pub version_id: String,
    pub project: ProjectId,
    pub tenant: TenantId,
    pub sequence: i64,
    pub fhir_method: FHIRMethod,
    /// Why the resource could not be decoded. For a body, it is where the
    /// parser stopped: the line and column of the body as Postgres writes
    /// it as text (`resource::text`), the column counted in bytes. The value
    /// it could not read ends there, or starts at the next byte when it is
    /// a list or an object. It never says what was read, so it holds no
    /// part of the resource.
    pub error: String,
}

/// A row of the sequence. Each is decoded on its own, so that one that does
/// not decode does not fail the read of the rows around it.
pub type SequenceRow = Result<ResourcePollingValue, UndecodedRow>;

/// The most one read of the sequence returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadLimit {
    pub rows: u64,
    /// Of the rows' resources as the repository stores them, which
    /// compresses the larger ones. A row is read while the rows before it
    /// are below this, so a read may pass it by its last row, and returns a
    /// first row of any size.
    pub bytes: u64,
}

impl ReadLimit {
    /// A read of up to `rows` rows, whatever their size.
    #[must_use]
    pub const fn rows(rows: u64) -> Self {
        ReadLimit {
            rows,
            bytes: u64::MAX,
        }
    }
}

/// Rows of the sequence returned by one read.
#[derive(Clone, Default)]
pub struct SequenceChunk {
    pub rows: Vec<SequenceRow>,
    /// The size of the rows' resources as the repository stores them: what
    /// [`ReadLimit::bytes`] bounds.
    pub bytes: u64,
}

/// The sequence of `row`, decoded or not.
#[must_use]
pub fn sequence_of(row: &SequenceRow) -> i64 {
    match row {
        Ok(row) => row.sequence,
        Err(row) => row.sequence,
    }
}

/// How many slots a project's rows fall into, numbered from 0. A resource's
/// slot is fixed by its type and id (`resource_slot` in the database), so
/// every version of a resource is in one slot, and a project's slots can be
/// read at the same time with each resource's versions still in order.
pub const SLOTS: i16 = 16;

pub trait ResourceSequential {
    /// The highest `resources.sequence` a consumer may read up to without
    /// skipping a row that is still being written: every row at or below it
    /// that will ever commit is visible to any snapshot taken after this call
    /// returns.
    fn max_safe_sequence(&self) -> impl Future<Output = Result<i64, OperationOutcomeError>> + Send;

    /// The project's first rows with `sequence_id < sequence <= safe_sequence`,
    /// as many as `most` allows, in sequence order, the ones that do not
    /// decode in their places: of the whole project, or of one of its
    /// [slots](SLOTS) if `slot` names one. `safe_sequence` must come from a
    /// [`max_safe_sequence`](Self::max_safe_sequence) call that returned
    /// before this query's snapshot was taken.
    fn get_sequence(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        slot: Option<i16>,
        sequence_id: u64,
        safe_sequence: i64,
        most: ReadLimit,
    ) -> impl Future<Output = Result<SequenceChunk, OperationOutcomeError>> + Send;

    /// The project's resources of `resource_type` as they stood at
    /// `sequence`: of each one, the latest version at or below it, unless
    /// that version deleted it. In sequence order. `sequence` is at or below
    /// a watermark, as [`get_sequence`](Self::get_sequence)'s upper bound is.
    ///
    /// Every version the project has of the type is visited to find the
    /// latest of each resource, so the read grows with the type's history in
    /// the project, not with the resources that still stand. Only the latest
    /// versions are returned, the ones that do not decode in their places.
    fn latest_versions_of_type_as_of(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        sequence: i64,
    ) -> impl Future<Output = Result<Vec<SequenceRow>, OperationOutcomeError>> + Send;

    /// Every write to the project's resources of `resource_type` with
    /// `after < sequence <= up_to`, deletes among them, in sequence order,
    /// the ones that do not decode in their places. `up_to` is at or below
    /// a watermark, as [`get_sequence`](Self::get_sequence)'s upper bound is.
    fn writes_of_type(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        after: i64,
        up_to: i64,
    ) -> impl Future<Output = Result<Vec<SequenceRow>, OperationOutcomeError>> + Send;
}
