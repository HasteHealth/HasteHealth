//! One project's write log held in memory, for tests that need no database.
//! It counts its reads, and a test can hold one open or have one fail.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use haste_fhir_model::{AnyResourceType, Resource, sqlx::FHIRJson, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::{
    sequence::{
        ReadLimit, ResourcePollingValue, ResourceSequential, SequenceChunk, SequenceRow,
        UndecodedRow,
    },
    types::FHIRMethod,
};
use tokio::sync::oneshot;

use crate::IndexResource;

pub(super) fn tenant() -> TenantId {
    TenantId::new("tenant".to_string()).unwrap()
}

pub(super) fn project() -> ProjectId {
    ProjectId::new("project".to_string()).unwrap()
}

/// How often each of the log's reads ran.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Reads {
    pub(super) watermark: usize,
    /// Of the parameters as they stand.
    pub(super) standing: usize,
    /// Of the writes above a copy.
    pub(super) missed: usize,
}

/// A test's end of a read it holds open.
pub(super) struct HeldRead {
    /// Answers once the read has begun.
    pub(super) began: oneshot::Receiver<()>,
    /// The read answers once this is sent to, or dropped.
    pub(super) release: oneshot::Sender<()>,
}

/// The log's end of a read held open.
struct Hold {
    began: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}

/// One project's writes, in sequence order. The watermark is the last.
#[derive(Default)]
pub(super) struct Log {
    rows: Mutex<Vec<ResourcePollingValue>>,
    /// The sequences of the rows that are read as ones that do not decode.
    undecoded: Mutex<Vec<i64>>,
    watermark: AtomicUsize,
    standing: AtomicUsize,
    missed: AtomicUsize,
    hold: Mutex<Option<Hold>>,
    failing: AtomicBool,
}

impl Log {
    /// Writes a version of the `SearchParameter` `id` and returns its
    /// sequence.
    pub(super) fn write(&self, id: &str, fhir_method: FHIRMethod, resource: &Resource) -> i64 {
        self.write_of(AnyResourceType::SearchParameter, id, fhir_method, resource)
    }

    /// Writes a version of the `resource_type` `id` and returns its sequence.
    pub(super) fn write_of(
        &self,
        resource_type: AnyResourceType,
        id: &str,
        fhir_method: FHIRMethod,
        resource: &Resource,
    ) -> i64 {
        let mut rows = self.rows.lock().unwrap();
        let sequence = i64::try_from(rows.len()).unwrap() + 1;
        rows.push(ResourcePollingValue {
            id: ResourceId::new(id.to_string()),
            resource_type,
            version_id: sequence.to_string(),
            project: project(),
            tenant: tenant(),
            resource: FHIRJson(resource.clone()),
            sequence,
            fhir_method,
        });
        sequence
    }

    /// Writes a version of the `SearchParameter` `id` that does not decode,
    /// and returns its sequence.
    pub(super) fn write_undecoded(&self, id: &str, resource: &Resource) -> i64 {
        let sequence = self.write(id, FHIRMethod::Update, resource);
        self.undecoded.lock().unwrap().push(sequence);
        sequence
    }

    /// The rows above `after` that do not decode, as a worker reads them
    /// with a batch.
    pub(super) fn undecoded(&self, after: i64) -> Vec<UndecodedRow> {
        self.read_rows(|row| row.sequence > after)
            .into_iter()
            .filter_map(Result::err)
            .collect()
    }

    /// The last sequence written.
    pub(super) fn last(&self) -> i64 {
        i64::try_from(self.rows.lock().unwrap().len()).unwrap()
    }

    /// Every row above `after` that decodes, as a worker reads a batch.
    pub(super) fn batch(&self, after: i64) -> Vec<IndexResource> {
        self.read_rows(|row| row.sequence > after)
            .into_iter()
            .filter_map(Result::ok)
            .map(|row| IndexResource {
                id: row.id,
                version_id: VersionId::new(row.version_id),
                tenant: row.tenant,
                project: row.project,
                fhir_method: row.fhir_method,
                resource_type: row.resource_type,
                resource: row.resource.0,
                sequence: row.sequence,
            })
            .collect()
    }

    pub(super) fn reads(&self) -> Reads {
        Reads {
            watermark: self.watermark.load(Ordering::Relaxed),
            standing: self.standing.load(Ordering::Relaxed),
            missed: self.missed.load(Ordering::Relaxed),
        }
    }

    /// Holds the next read of the parameters open until the test lets it
    /// answer.
    pub(super) fn hold_next_read(&self) -> HeldRead {
        let (began, has_begun) = oneshot::channel();
        let (release, released) = oneshot::channel();
        *self.hold.lock().unwrap() = Some(Hold {
            began,
            release: released,
        });
        HeldRead {
            began: has_begun,
            release,
        }
    }

    /// Has the next read of the parameters fail.
    pub(super) fn fail_next_read(&self) {
        self.failing.store(true, Ordering::Relaxed);
    }

    /// A read of the parameters: fails or waits as the test asked.
    async fn read(&self) -> Result<(), OperationOutcomeError> {
        if self.failing.swap(false, Ordering::Relaxed) {
            return Err(OperationOutcomeError::fatal(
                IssueType::exception(),
                "The log could not be read.".to_string(),
            ));
        }
        let hold = self.hold.lock().unwrap().take();
        if let Some(hold) = hold {
            let _ = hold.began.send(());
            let _ = hold.release.await;
        }
        Ok(())
    }

    fn rows(&self, read: impl Fn(&ResourcePollingValue) -> bool) -> Vec<ResourcePollingValue> {
        let rows = self.rows.lock().unwrap();
        rows.iter().filter(|row| read(row)).cloned().collect()
    }

    /// The rows `read` takes, as the repository returns them: the ones that
    /// do not decode in their places.
    fn read_rows(&self, read: impl Fn(&ResourcePollingValue) -> bool) -> Vec<SequenceRow> {
        let undecoded = self.undecoded.lock().unwrap();
        self.rows(read)
            .into_iter()
            .map(|row| {
                if undecoded.contains(&row.sequence) {
                    Err(UndecodedRow {
                        id: row.id,
                        resource_type: row.resource_type.as_ref().to_string(),
                        version_id: row.version_id,
                        project: row.project,
                        tenant: row.tenant,
                        sequence: row.sequence,
                        fhir_method: row.fhir_method,
                        error: "not a SearchParameter".to_string(),
                    })
                } else {
                    Ok(row)
                }
            })
            .collect()
    }
}

impl ResourceSequential for Log {
    /// Lets the lookups that wait run before it answers, as a read of the
    /// repository does.
    async fn max_safe_sequence(&self) -> Result<i64, OperationOutcomeError> {
        self.watermark.fetch_add(1, Ordering::Relaxed);
        tokio::task::yield_now().await;
        Ok(self.last())
    }

    async fn get_sequence(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        _slot: Option<i16>,
        _sequence_id: u64,
        _safe_sequence: i64,
        _most: ReadLimit,
    ) -> Result<SequenceChunk, OperationOutcomeError> {
        unreachable!("a batch is given, not read")
    }

    async fn latest_versions_of_type_as_of(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        resource_type: &AnyResourceType,
        sequence: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        self.standing.fetch_add(1, Ordering::Relaxed);
        self.read().await?;
        let written =
            self.rows(|row| row.resource_type == *resource_type && row.sequence <= sequence);
        Ok(self.read_rows(|row| {
            row.resource_type == *resource_type
                && row.sequence <= sequence
                && !matches!(row.fhir_method, FHIRMethod::Delete)
                && !written.iter().any(|later| {
                    AsRef::<str>::as_ref(&later.id) == AsRef::<str>::as_ref(&row.id)
                        && later.sequence > row.sequence
                })
        }))
    }

    async fn writes_of_type(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        resource_type: &AnyResourceType,
        after: i64,
        up_to: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        self.missed.fetch_add(1, Ordering::Relaxed);
        self.read().await?;
        Ok(self.read_rows(|row| {
            row.resource_type == *resource_type && row.sequence > after && row.sequence <= up_to
        }))
    }
}
