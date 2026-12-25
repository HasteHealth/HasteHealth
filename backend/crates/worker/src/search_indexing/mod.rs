use crate::{
    feed_cursor::{Lease, Leaseholder},
    traits::Worker,
};
use haste_fhir_model::ResourceTypeError;
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::config::{SearchConfig, SearchEngineBackend};
use haste_fhir_search::project_parameters::{BatchRows, ParametersByProject};
use haste_fhir_search::{IndexOutcome, IndexResource, SearchEngine};
use haste_fhirpath::FHIRPathError;
use haste_jwt::{ProjectId, TenantId, VersionId};
use haste_repository::config::{RepoConfig, create_repo};
use haste_repository::{
    failed_indexing::FailedIndexRecord,
    pg::PGConnection,
    sequence::{ResourcePollingValue, ResourceSequential, UndecodedRow, sequence_of},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex, oneshot},
    task::{JoinError, JoinHandle, JoinSet},
    time::MissedTickBehavior,
};

#[derive(OperationOutcomeError, Debug)]
pub enum IndexingWorkerError {
    #[fatal(code = "exception", diagnostic = "Database error: '{arg0}'")]
    DatabaseConnectionError(#[from] sqlx::Error),
    #[fatal(code = "exception", diagnostic = "Lock error: '{arg0}'")]
    OperationError(#[from] OperationOutcomeError),
    #[fatal(code = "exception", diagnostic = "Elasticsearch error: '{arg0}'")]
    ElasticsearchError(#[from] elasticsearch::Error),
    #[fatal(code = "exception", diagnostic = "FHIRPath error: '{arg0}'")]
    FHIRPathError(#[from] FHIRPathError),
    #[fatal(
        code = "exception",
        diagnostic = "Missing search parameters for resource: '{arg0}'"
    )]
    MissingSearchParameters(String),
    #[fatal(
        code = "exception",
        diagnostic = "Fatal error occurred during indexing"
    )]
    Fatal,
    #[fatal(
        code = "exception",
        diagnostic = "Artifact error: Invalid resource type '{arg0}'"
    )]
    ResourceTypeError(#[from] ResourceTypeError),
}

/// What a worker indexes with, shared by its passes and the batches being
/// indexed.
struct Indexing<Engine> {
    repo: Arc<PGConnection>,
    engine: Arc<Engine>,
    /// Each project's own `SearchParameter`s, as this process has read them
    /// from the repository.
    parameters: ParametersByProject,
    holder: Leaseholder,
    held_leases: Arc<HeldLeases>,
    /// The most rows of a project read and indexed in one batch.
    batch_size: u64,
    /// The most cursors claimed in one pass, each indexed in a task of its own.
    concurrency: i64,
}

/// A lease the worker holds and is indexing a batch under.
struct HeldLease {
    tenant: TenantId,
    project: ProjectId,
    /// Tells the batch's task that the lease is lost.
    lost: oneshot::Sender<()>,
    /// When the lease runs out unless renewed, by this worker's clock: never
    /// later than the database's `lease_expires_at`.
    expires: Instant,
}

/// The leases this worker holds, by epoch: one for each batch it is
/// indexing, which [`renew_leases`] keeps alive.
#[derive(Default)]
struct HeldLeases(std::sync::Mutex<HashMap<i64, HeldLease>>);

impl HeldLeases {
    fn leases(&self) -> std::sync::MutexGuard<'_, HashMap<i64, HeldLease>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Has `lease` renewed from now on. The receiver resolves if the lease
    /// is lost before it is [forgotten](Self::forget).
    fn hold(&self, lease: &Lease, expires: Instant) -> oneshot::Receiver<()> {
        let (lost, is_lost) = oneshot::channel();
        self.leases().insert(
            lease.epoch,
            HeldLease {
                tenant: lease.tenant.clone(),
                project: lease.project.clone(),
                lost,
                expires,
            },
        );
        is_lost
    }

    /// Stops renewing the lease and telling its task of a loss: its batch is
    /// being acknowledged or is done with, or the lease is left to lapse.
    fn forget(&self, epoch: i64) {
        self.leases().remove(&epoch);
    }

    fn held(&self) -> Vec<(TenantId, ProjectId, i64)> {
        self.leases()
            .iter()
            .map(|(epoch, held)| (held.tenant.clone(), held.project.clone(), *epoch))
            .collect()
    }

    /// Records a renewal of `sent`: the leases in `renewed` now last until
    /// `expires`, and each of the others is lost.
    fn renewed(&self, sent: &[(TenantId, ProjectId, i64)], renewed: &[i64], expires: Instant) {
        let mut leases = self.leases();
        for (.., epoch) in sent {
            if renewed.contains(epoch) {
                if let Some(held) = leases.get_mut(epoch) {
                    held.expires = expires;
                }
            } else if let Some(held) = leases.remove(epoch) {
                let _ = held.lost.send(());
            }
        }
    }

    /// Loses every lease that has run out by this worker's clock.
    fn lose_expired(&self, now: Instant) {
        self.leases()
            .extract_if(|_, held| held.expires <= now)
            .for_each(|(_, held)| {
                let _ = held.lost.send(());
            });
    }
}

/// Stops the renewals of a lease when its batch's task ends, however it ends.
/// A task that panicked would otherwise keep its cursor leased for as long
/// as the worker runs.
struct Renewed<'a>(&'a HeldLeases, i64);

impl Drop for Renewed<'_> {
    fn drop(&mut self) {
        self.0.forget(self.1);
    }
}

/// Renews the held leases every third of a lease, for as long as it is
/// polled, and tells a batch's task when its lease is lost: another worker
/// claimed the cursor, or no renewal has succeeded for a whole lease.
async fn renew_leases(repo: Arc<PGConnection>, holder: Leaseholder, held_leases: Arc<HeldLeases>) {
    let period = (holder.lease_duration / 3).max(Duration::from_millis(1));
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let held = held_leases.held();
        if held.is_empty() {
            continue;
        }
        // Read before the renewal is sent, so that the worker never takes a
        // lease to last longer than the database does.
        let sent = Instant::now();
        // A renewal that hangs is one that failed: the next is due.
        let renewal = tokio::time::timeout(period, holder.renew(&repo, &held)).await;
        if let Ok(Ok(renewed)) = &renewal {
            held_leases.renewed(&held, renewed, sent + holder.lease_duration);
        } else {
            tracing::warn!(
                "Failed to renew {} {} lease(s), will retry: {:?}",
                held.len(),
                holder.consumer,
                renewal
            );
            held_leases.lose_expired(Instant::now());
        }
    }
}

/// Why a leased batch was not acknowledged.
enum Unacknowledged {
    /// The cursor's rows are gone since the claim saw them.
    NothingRead,
    /// Nothing reached the search index.
    ReadFailed(IndexingWorkerError),
    /// The search index may hold part of the batch, or still be writing it.
    WriteFailed(IndexingWorkerError),
    /// Another worker may have the cursor by now.
    LeaseLost,
}

impl Unacknowledged {
    fn read_failed(error: impl Into<IndexingWorkerError>) -> Self {
        Self::ReadFailed(error.into())
    }

    fn write_failed(error: impl Into<IndexingWorkerError>) -> Self {
        Self::WriteFailed(error.into())
    }
}

fn to_index_resources(resources: Vec<ResourcePollingValue>) -> Vec<IndexResource> {
    resources
        .into_iter()
        .map(|r| IndexResource {
            tenant: r.tenant,
            id: r.id,
            version_id: VersionId::new(r.version_id),
            project: r.project,
            fhir_method: r.fhir_method,
            resource_type: r.resource_type,
            resource: r.resource.0,
            sequence: r.sequence,
        })
        .collect()
}

/// A row that did not decode, to be parked so the cursor can move past it:
/// it was never given to the search engine.
fn undecoded_record(row: UndecodedRow) -> FailedIndexRecord {
    FailedIndexRecord {
        tenant: row.tenant,
        project: row.project,
        version_id: VersionId::new(row.version_id),
        resource_type: row.resource_type,
        fhir_method: row.fhir_method,
        error_message: format!("The row could not be decoded: {}", row.error),
    }
}

/// The rows the search engine failed to index of the `total` given to it,
/// to be parked so the cursor can move past them.
fn failed_records(
    lease: &Lease,
    total: usize,
    outcome: IndexOutcome,
) -> Result<Vec<FailedIndexRecord>, IndexingWorkerError> {
    let accounted_for = outcome.succeeded + outcome.failed.len();
    if accounted_for != total {
        tracing::error!(
            "Indexed+failed resource count '{}' does not match retrieved resource count '{}' for tenant '{}' project '{}'",
            accounted_for,
            total,
            lease.tenant,
            lease.project.as_ref()
        );
        return Err(IndexingWorkerError::Fatal);
    }

    Ok(outcome
        .failed
        .into_iter()
        .map(|failure| FailedIndexRecord {
            tenant: failure.resource.tenant,
            project: failure.resource.project,
            version_id: failure.resource.version_id,
            resource_type: failure.resource.resource_type.as_ref().to_string(),
            fhir_method: failure.resource.fhir_method,
            error_message: failure.error.to_string(),
        })
        .collect())
}

/// Logs the rows parked with an acknowledged batch.
fn log_parked(lease: &Lease, failures: &[FailedIndexRecord]) {
    if failures.is_empty() {
        return;
    }

    tracing::warn!(
        "Parked {} resource(s) that failed indexing for tenant '{}' project '{}'.",
        failures.len(),
        lease.tenant,
        lease.project.as_ref()
    );

    for failure in failures {
        tracing::error!(
            tenant = %lease.tenant,
            project = %lease.project.as_ref(),
            resource_type = %failure.resource_type,
            version_id = failure.version_id.as_ref(),
            fhir_method = failure.fhir_method.as_str(),
            error = %failure.error_message,
            "Search indexing failed for resource"
        );
    }
}

static TOTAL_INDEXED: std::sync::LazyLock<Mutex<usize>> =
    std::sync::LazyLock::new(|| Mutex::new(0));

/// Reads the next batch of the leased cursor, indexes it and acknowledges
/// it, with no transaction open: the lease alone keeps other workers off
/// the cursor meanwhile. The batch is indexed with the parameters of the
/// project's release and the project's own as of its rows. The cursor moves
/// to the batch's last row, in the statement that parks the rows that did
/// not decode and the ones the search engine failed on and ends the lease,
/// and only if the lease still holds it. Returns the rows acknowledged.
async fn index_batch<Engine: SearchEngine>(
    indexing: &Indexing<Engine>,
    lease: &Lease,
    safe_sequence: i64,
) -> Result<usize, Unacknowledged> {
    let start = Instant::now();
    let rows = indexing
        .repo
        .get_sequence(
            &lease.tenant,
            &lease.project,
            lease.position.cast_unsigned(),
            safe_sequence,
            Some(indexing.batch_size),
        )
        .await
        .map_err(Unacknowledged::read_failed)?;

    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return Err(Unacknowledged::NothingRead);
    };
    let (first, position, total) = (sequence_of(first), sequence_of(last), rows.len());

    // A row that does not decode is not the search engine's to index: it is
    // parked with the rows the engine fails on, and the cursor moves past it.
    let (mut resources, mut undecoded) = (Vec::with_capacity(total), Vec::new());
    for row in rows {
        match row {
            Ok(row) => resources.push(row),
            Err(row) => undecoded.push(row),
        }
    }

    // Every row of the project above the cursor up to the batch's last, read
    // up to the watermark: what `of_batch` asks of a batch.
    let resources = to_index_resources(resources);
    let own_parameters = indexing
        .parameters
        .of_batch(
            &*indexing.repo,
            &lease.tenant,
            &lease.project,
            BatchRows {
                after: lease.position,
                up_to: safe_sequence,
                decoded: &resources,
                undecoded: &undecoded,
            },
        )
        .await
        .map_err(Unacknowledged::read_failed)?;
    let resources_successfully_decoded = resources.len();

    let outcome = indexing
        .engine
        .index(
            lease.fhir_version.clone(),
            resources,
            own_parameters.as_deref(),
        )
        .await
        .map_err(Unacknowledged::write_failed)?;
    let succeeded = outcome.succeeded;
    let mut failures = failed_records(lease, resources_successfully_decoded, outcome)
        .map_err(Unacknowledged::write_failed)?;
    failures.extend(undecoded.into_iter().map(undecoded_record));

    // The acknowledgement decides from here whether the lease still holds:
    // a renewal that raced it would report a lease it has just ended as lost.
    indexing.held_leases.forget(lease.epoch);
    if !indexing
        .holder
        .acknowledge(&indexing.repo, lease, position, &failures)
        .await
        .map_err(Unacknowledged::write_failed)?
    {
        return Err(Unacknowledged::LeaseLost);
    }
    log_parked(lease, &failures);

    let span = position + 1 - first;
    if total as u64 != span.unsigned_abs() {
        tracing::event!(
            tracing::Level::WARN,
            first_seq = first,
            last_seq = position,
            total,
            diff = span,
            "Sequence gap detected while indexing tenant '{}' project '{}' ({}) - resources may have been skipped.",
            lease.tenant,
            lease.project.as_ref(),
            indexing.holder.consumer
        );
    }

    *(TOTAL_INDEXED.lock().await) += succeeded;

    tracing::trace!(
        "Indexed {} resources for tenant '{}' project '{}' in {:.2?} (up to sequence {})",
        total,
        lease.tenant,
        lease.project.as_ref(),
        start.elapsed(),
        position
    );
    Ok(total)
}

/// Ends `lease` so its cursor can be claimed again at once. A failure is
/// logged: the lease then lapses by itself.
async fn release<Engine>(indexing: &Indexing<Engine>, lease: &Lease) {
    if let Err(error) = indexing.holder.release(&indexing.repo, lease).await {
        tracing::error!(
            "Failed to release the {} lease of tenant '{}' project '{}', which stays leased for up to {:?}: '{:?}'",
            indexing.holder.consumer,
            lease.tenant,
            lease.project.as_ref(),
            indexing.holder.lease_duration,
            error
        );
    }
}

/// Indexes one batch of the leased cursor and returns the rows acknowledged
/// (zero on failure, which is logged). The batch is dropped where it stands
/// once `lost` says the lease is.
///
/// A batch that never reached the search index gives its lease back, to be
/// tried again at once. One that failed in the write, or after it, keeps its
/// lease until it lapses, so that a write the search backend may still be
/// carrying out lands before another worker writes the project.
async fn index_leased<Engine: SearchEngine>(
    indexing: Arc<Indexing<Engine>>,
    lease: Lease,
    mut lost: oneshot::Receiver<()>,
    safe_sequence: i64,
) -> usize {
    let _renewed = Renewed(&indexing.held_leases, lease.epoch);

    // Boxed: the search engine's indexing future is large, and this one is
    // spawned per project.
    let batch = Box::pin(index_batch(&indexing, &lease, safe_sequence));
    // `lost` fails, and is then left out, once the lease is forgotten.
    let outcome = tokio::select! {
        biased;
        Ok(()) = &mut lost => Err(Unacknowledged::LeaseLost),
        outcome = batch => outcome,
    };

    match outcome {
        Ok(rows) => rows,
        Err(Unacknowledged::NothingRead) => {
            release(&indexing, &lease).await;
            0
        }
        Err(Unacknowledged::ReadFailed(error)) => {
            tracing::error!(
                "Failed to index tenant: '{}' project: '{}' cause: '{:?}'",
                lease.tenant,
                lease.project.as_ref(),
                error
            );
            release(&indexing, &lease).await;
            0
        }
        Err(Unacknowledged::WriteFailed(error)) => {
            tracing::error!(
                "Failed to index tenant: '{}' project: '{}', which stays leased for up to {:?} so that a write still under way lands first. Cause: '{:?}'",
                lease.tenant,
                lease.project.as_ref(),
                indexing.holder.lease_duration,
                error
            );
            0
        }
        Err(Unacknowledged::LeaseLost) => {
            tracing::warn!(
                "Lost the {} lease of tenant '{}' project '{}' mid-batch; whoever holds it now indexes the batch.",
                indexing.holder.consumer,
                lease.tenant,
                lease.project.as_ref()
            );
            0
        }
    }
}

/// The rows a batch's task acknowledged, or zero if it panicked, which is
/// logged.
fn rows_fetched(joined: Result<usize, JoinError>) -> usize {
    joined.unwrap_or_else(|join_error| {
        tracing::error!("Project indexing task panicked: '{:?}'", join_error);
        0
    })
}

/// One pass: reads the watermark, claims up to `concurrency` cursors that
/// have rows at or below it, in one statement, and indexes a batch of each
/// in a task of its own. Returns the rows acknowledged; zero means that no
/// project had rows another worker is not already indexing, or that every
/// batch failed.
async fn pass<Engine: SearchEngine + 'static>(
    indexing: &Arc<Indexing<Engine>>,
) -> Result<usize, OperationOutcomeError> {
    // One watermark per pass. It is a property of the sequence, not of a
    // project, and every row read in this pass is at or below it.
    let safe_sequence = indexing.repo.max_safe_sequence().await?;

    // Read before the claim is sent, as for a renewal.
    let claimed = Instant::now();
    let leases = indexing
        .holder
        .claim(&indexing.repo, safe_sequence, indexing.concurrency)
        .await?;

    let mut batches = JoinSet::new();
    for lease in leases {
        let lost = indexing
            .held_leases
            .hold(&lease, claimed + indexing.holder.lease_duration);
        batches.spawn(index_leased(indexing.clone(), lease, lost, safe_sequence));
    }

    let mut rows = 0;
    while let Some(joined) = batches.join_next().await {
        rows += rows_fetched(joined);
    }
    Ok(rows)
}

/// Default `poll_interval_ms`: short enough that a write is searchable within
/// one poll of the `TestScript` runner's 100 ms wait, long enough to cap idle
/// polling (and with it the watermark scans) at ten passes a second.
const DEFAULT_POLL_INTERVAL_MS: u64 = 100;

/// Default `lease_seconds`. A worker that dies mid-batch keeps its projects
/// from the others for at most this long, and so does a failed write.
const DEFAULT_LEASE_SECONDS: u64 = 30;

/// How long the loop waits after a pass that failed outright (the watermark
/// or the claim could not be read): no reason to look again soon.
const ERROR_BACKOFF: Duration = Duration::from_secs(1);

/// How long the search index remembers a delete, and so how late a version
/// written before the delete may reach the index and still be refused. A
/// worker abandons a batch once its lease has run out by its own clock, so a
/// write this late comes from one that was stopped mid-batch for as long and
/// then went on with its connection still open. A remembered delete costs
/// the Postgres index one small row, which is what keeps this from being
/// longer.
const DELETES_REMEMBERED_FOR: Duration = Duration::from_hours(1);

/// How often a worker has the search index forget the deletes it has
/// remembered for [`DELETES_REMEMBERED_FOR`].
const FORGET_DELETES_EVERY: Duration = Duration::from_mins(1);

/// Has `engine` forget its old deletes every [`FORGET_DELETES_EVERY`], for as
/// long as it is polled. Every worker does: the index skips what another is
/// already forgetting. A failure is logged and the next round is due.
async fn forget_deletes<Engine: SearchEngine>(engine: Arc<Engine>) {
    let mut ticks = tokio::time::interval(FORGET_DELETES_EVERY);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        match engine.forget_deletes(DELETES_REMEMBERED_FOR).await {
            Ok(0) => {}
            Ok(forgotten) => tracing::debug!(
                "The search index forgot {forgotten} deletes older than {DELETES_REMEMBERED_FOR:?}"
            ),
            Err(error) => tracing::warn!(
                "The search index failed to forget its old deletes, will retry: {error:?}"
            ),
        }
    }
}

pub struct IndexingWorker {
    max_concurrent_limit: Option<u64>,
    project_concurrency: Option<u64>,
    poll_interval: Duration,
    lease_duration: Duration,
    running: Arc<tokio::sync::Mutex<bool>>,
    repo: Arc<PGConnection>,
    search_engine: Arc<SearchEngineBackend>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkerEnvironment {
    pub max_concurrent_limit: Option<u64>,
    /// The most projects indexed at once: how many a pass claims. Its name
    /// from when indexing went tenant by tenant, `tenant_concurrency`, is
    /// still read; giving both names is an error.
    #[serde(alias = "tenant_concurrency")]
    pub project_concurrency: Option<u64>,
    /// How long a pass sleeps before polling again when no project had
    /// anything new to index. Bounds the idle poll rate, and with it the
    /// `max_safe_seq` watermark scans; passes that found rows run back to
    /// back.
    pub poll_interval_ms: Option<u64>,
    /// How long one claim or renewal holds a project for this worker, in
    /// seconds. A batch's lease is renewed every third of it, so a batch may
    /// take longer; a worker that stops renewing for this long loses the
    /// project to another.
    pub lease_seconds: Option<u64>,
    pub repo: RepoConfig,
    pub search: SearchConfig,
}

impl Default for WorkerEnvironment {
    fn default() -> Self {
        Self {
            max_concurrent_limit: Some(1000),
            // Matches `PostgresRepoConfig::default`'s `max_connections`.
            project_concurrency: Some(10),
            poll_interval_ms: Some(DEFAULT_POLL_INTERVAL_MS),
            lease_seconds: Some(DEFAULT_LEASE_SECONDS),
            repo: RepoConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

impl IndexingWorker {
    /// Creates and initializes a new worker.
    ///
    /// This initializes the repository and search engine using the provided
    /// configuration, then waits for the search engine to become available.
    /// The search engine connection is retried up to 5 times, with a 5-second
    /// delay between attempts.
    ///
    /// # Arguments
    ///
    /// * `config` - Shared worker configuration containing the repository,
    ///   search engine, and concurrency settings.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - creating the repository fails.
    /// - creating the search engine fails.
    /// - the search engine remains unavailable after 5 connection attempts.
    ///
    /// # Returns
    ///
    /// Returns an initialized [`Self`] with the repository and search engine
    /// ready for use.
    pub async fn new(config: Arc<WorkerEnvironment>) -> Result<Self, OperationOutcomeError> {
        let repo = create_repo(&config.repo).await?;

        // This worker only writes documents, so it is never allowed to change
        // the index's shape out from under a running server.
        let search_engine =
            haste_fhir_search::config::create_search_engine(&config.search, repo.clone(), false)
                .await?;

        let mut attempts = 0;
        while search_engine.is_connected().await.is_err() && attempts < 5 {
            tracing::error!(
                "{} is not connected, retrying in 5 seconds...",
                search_engine.name()
            );
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            attempts += 1;
        }

        search_engine.is_connected().await?;

        Ok(Self {
            max_concurrent_limit: config.max_concurrent_limit,
            project_concurrency: config.project_concurrency,
            poll_interval: Duration::from_millis(
                config.poll_interval_ms.unwrap_or(DEFAULT_POLL_INTERVAL_MS),
            ),
            lease_duration: Duration::from_secs(
                config.lease_seconds.unwrap_or(DEFAULT_LEASE_SECONDS).max(1),
            ),
            running: Arc::new(tokio::sync::Mutex::new(true)),
            repo,
            search_engine,
        })
    }
}

impl Worker for IndexingWorker {
    async fn run(&self) -> Result<JoinHandle<()>, OperationOutcomeError> {
        let mut k = *TOTAL_INDEXED.lock().await;

        let indexing = Arc::new(Indexing {
            repo: self.repo.clone(),
            engine: self.search_engine.clone(),
            parameters: ParametersByProject::default(),
            holder: Leaseholder::new(self.search_engine.lock_kind().as_str(), self.lease_duration),
            held_leases: Arc::default(),
            batch_size: self.max_concurrent_limit.unwrap_or(1000),
            concurrency: i64::try_from(self.project_concurrency.unwrap_or(10).max(1))
                .unwrap_or(i64::MAX),
        });
        let running = self.running.clone();
        let poll_interval = self.poll_interval;

        tracing::info!(
            worker = %indexing.holder.owner,
            consumer = indexing.holder.consumer,
            "Starting indexing worker..."
        );

        let spawned = tokio::spawn(async move {
            let renewals = renew_leases(
                indexing.repo.clone(),
                indexing.holder.clone(),
                indexing.held_leases.clone(),
            );
            let passes = async {
                while *running.lock().await {
                    // How long to wait before the next pass: the poll
                    // interval when no project had anything new, and none at
                    // all while rows are flowing.
                    let backoff = match pass(&indexing).await {
                        Ok(0) => Some(poll_interval),
                        Ok(_) => None,
                        Err(error) => {
                            tracing::error!("Indexing pass failed: {:?}", error);
                            Some(ERROR_BACKOFF)
                        }
                    };

                    if k != *TOTAL_INDEXED.lock().await {
                        k = *TOTAL_INDEXED.lock().await;
                        tracing::info!("TOTAL INDEXED SO FAR: {}", k);
                    }

                    if let Some(backoff) = backoff {
                        tokio::time::sleep(backoff).await;
                    }
                }
            };
            let forgetting = forget_deletes(indexing.engine.clone());
            // One task, so the renewals and the forgetting stop with the
            // passes.
            tokio::select! {
                () = passes => {}
                () = renewals => {}
                () = forgetting => {}
            }
        });

        Ok(spawned)
    }

    async fn stop(&mut self) -> Result<(), OperationOutcomeError> {
        let mut running = self.running.lock().await;
        *running = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
