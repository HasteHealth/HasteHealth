use crate::{
    feed_cursor::{self, Lease, Leaseholder},
    traits::Worker,
};
use haste_fhir_model::ResourceTypeError;
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::config::{SearchConfig, SearchEngineBackend};
use haste_fhir_search::project_parameters::ParametersByProject;
use haste_fhir_search::{IndexOutcome, IndexResource, SearchEngine, extraction};
use haste_fhirpath::FHIRPathError;
use haste_jwt::{ProjectId, TenantId, VersionId};
use haste_repository::config::{RepoConfig, create_repo};
use haste_repository::{
    failed_indexing::FailedIndexRecord,
    pg::PGConnection,
    secret_elements,
    sequence::{ResourcePollingValue, ResourceSequential, UndecodedRow},
    types::SearchIndexBackend,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex, Notify, OwnedSemaphorePermit, Semaphore, oneshot, watch},
    task::{JoinError, JoinHandle, JoinSet},
    time::MissedTickBehavior,
};

mod run;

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

/// How much a worker reads and writes at once.
#[derive(Clone, Copy, Debug)]
struct Limits {
    /// The most rows one read of a project returns, and the most a lane
    /// writes at once.
    batch_size: u64,
    /// The most cursors leased at once, each of them a run.
    runs: usize,
    /// The lanes of a run.
    lanes: usize,
    /// The most rows of a chunk that is small: one that goes to one lane
    /// whole.
    small_chunk_rows: usize,
    /// The most writes to the search index in flight, over every run's
    /// lanes.
    writes: usize,
    /// The most bytes the worker's runs hold between them, from their read
    /// to the cursor's move past them ([`BytesInFlight`]). The runs that
    /// are reading share it equally.
    bytes_in_flight: u64,
    /// How long a run that has caught up waits for more rows before it
    /// gives its lease back. Zero: it does not wait.
    linger: Duration,
    /// How long a run reads on once every run slot is taken, before it
    /// gives its lease back for the cursor claimed longest ago to take.
    turn: Duration,
    /// How many rows a project's run has still to read when it splits the
    /// project into its slots. Unset: a run splits no project.
    split_lag_rows: Option<u64>,
    /// How long no slot of a project that a run split is claimed before a
    /// worker merges it.
    quiet_before_merge: Duration,
}

impl Limits {
    /// The most rows of one write of a lane, and of a lane's queue.
    fn lane_batch(&self) -> usize {
        usize::try_from(self.batch_size)
            .unwrap_or(usize::MAX)
            .max(1)
    }
}

/// The bytes a worker's runs hold between them: read and not yet
/// acknowledged, or taken for a read being made. A read takes only what is
/// left of [`Limits::bytes_in_flight`], so the worker holds no more than
/// that and one row for each read being made: a read passes what it took by
/// its last row, and a run that holds nothing reads a row whatever is left.
#[derive(Default)]
struct BytesInFlight {
    held: AtomicU64,
    /// Told whenever bytes are given back.
    given_back: Notify,
}

impl BytesInFlight {
    /// Takes `wanted` of what is left of `most`, or half of what is left if
    /// that is less, and returns how much. With less than `wanted` left it
    /// takes nothing, unless `whatever_is_left` will do: a read is then not
    /// made for a few rows where a later one returns many.
    ///
    /// Half, because a read returns far less than a run may hold, and what
    /// is taken for it is kept from the other runs until it returns: the
    /// reads they make meanwhile then find half as much each, and not
    /// nothing.
    fn take(&self, most: u64, wanted: u64, whatever_is_left: bool) -> u64 {
        let mut taken = 0;
        let _ = self
            .held
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                let left = most.saturating_sub(held);
                taken = if whatever_is_left || left >= wanted {
                    wanted.min(left.div_ceil(2))
                } else {
                    0
                };
                (taken > 0).then(|| held + taken)
            });
        taken
    }

    fn give_back(&self, bytes: u64) {
        if bytes > 0 {
            self.held.fetch_sub(bytes, Ordering::Relaxed);
            self.given_back.notify_waiters();
        }
    }
}

/// What a worker indexes with, shared by its runs.
struct Indexing<Engine> {
    repo: Arc<PGConnection>,
    engine: Arc<Engine>,
    /// Each project's own `SearchParameter`s, as this process has read them
    /// from the repository.
    parameters: ParametersByProject,
    holder: Leaseholder,
    held_leases: Arc<HeldLeases>,
    limits: Limits,
    /// The watermark the runs read up to, as last read.
    watermark: watch::Sender<i64>,
    /// Told by a run that has read up to the watermark and found rows on
    /// the way: more may have been written meanwhile.
    watermark_wanted: Notify,
    /// A permit for each run the worker may still start.
    slots: Arc<Semaphore>,
    /// Whether a cursor may be waiting for a slot: the last claim had none
    /// free, or took every free one. Runs then give their leases back as
    /// they catch up or their turn ends, and keep them otherwise.
    slot_may_be_wanted: AtomicBool,
    /// Tells the runs that are waiting for rows that a cursor may be
    /// waiting for a slot, and that the worker is stopping: they give their
    /// leases back.
    slot_wanted: Notify,
    /// A permit for each write to the search index that may still start.
    write_permits: Semaphore,
    /// How many runs are reading.
    reading: AtomicUsize,
    /// What the runs hold of [`Limits::bytes_in_flight`].
    bytes_in_flight: Arc<BytesInFlight>,
    stopping: AtomicBool,
}

impl<Engine> Indexing<Engine> {
    fn new(
        repo: Arc<PGConnection>,
        engine: Arc<Engine>,
        holder: Leaseholder,
        limits: Limits,
    ) -> Self {
        let permits = |most: usize| most.clamp(1, Semaphore::MAX_PERMITS);
        Indexing {
            repo,
            engine,
            parameters: ParametersByProject::default(),
            holder,
            held_leases: Arc::default(),
            limits,
            watermark: watch::Sender::new(0),
            watermark_wanted: Notify::new(),
            slots: Arc::new(Semaphore::new(permits(limits.runs))),
            slot_may_be_wanted: AtomicBool::new(false),
            slot_wanted: Notify::new(),
            write_permits: Semaphore::new(permits(limits.writes)),
            reading: AtomicUsize::new(0),
            bytes_in_flight: Arc::default(),
            stopping: AtomicBool::new(false),
        }
    }

    /// Has the runs read up to `safe_sequence`, if they do not already.
    fn publish(&self, safe_sequence: i64) {
        self.watermark.send_if_modified(|watermark| {
            let moved = safe_sequence > *watermark;
            if moved {
                *watermark = safe_sequence;
            }
            moved
        });
    }

    /// What one run may hold of [`Limits::bytes_in_flight`]: the runs that
    /// are reading share it equally, so a project indexed alone reads as far
    /// ahead as the worker allows, and one of many no further than it can
    /// write in its turn.
    fn share_of_bytes_in_flight(&self) -> u64 {
        let reading = self.reading.load(Ordering::Relaxed).max(1);
        self.limits.bytes_in_flight / reading as u64
    }

    fn slot_may_be_wanted(&self) -> bool {
        self.slot_may_be_wanted.load(Ordering::Relaxed)
    }

    /// Whether a run started at `started` has had its turn: a cursor may be
    /// waiting for its slot.
    fn turn_is_over(&self, started: Instant) -> bool {
        self.slot_may_be_wanted() && started.elapsed() >= self.limits.turn
    }

    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }
}

/// A lease the worker holds and is indexing a run under.
struct HeldLease {
    tenant: TenantId,
    project: ProjectId,
    /// Tells the run's task that the lease is lost.
    lost: oneshot::Sender<()>,
    /// When the lease runs out unless renewed, by this worker's clock: never
    /// later than the database's `lease_expires_at`.
    expires: Instant,
}

/// The leases this worker holds, by epoch: one for each of its runs, which
/// [`renew_leases`] keeps alive.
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

    /// Stops renewing the lease and telling its task of a loss: its run is
    /// ending it or is done with, or the lease is left to lapse.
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

/// Stops the renewals of a lease when its run's task ends, however it ends.
/// A task that panicked would otherwise keep its cursor leased for as long
/// as the worker runs.
struct Renewed<'a>(&'a HeldLeases, i64);

impl Drop for Renewed<'_> {
    fn drop(&mut self) {
        self.0.forget(self.1);
    }
}

/// Renews the held leases every third of a lease, for as long as it is
/// polled, and tells a run's task when its lease is lost: another worker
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

/// Why a run stopped where it stood, with rows read and not acknowledged.
enum Unacknowledged {
    /// The search index may hold some of those rows, or still be writing
    /// them.
    WriteFailed(IndexingWorkerError),
    /// Another worker may have the cursor by now.
    LeaseLost,
}

impl Unacknowledged {
    fn write_failed(error: impl Into<IndexingWorkerError>) -> Self {
        Self::WriteFailed(error.into())
    }
}

fn to_index_resource(row: ResourcePollingValue) -> IndexResource {
    // Indexed as the API shows it, so no search parameter makes a stored
    // secret a value to search by.
    let mut resource = row.resource.0;
    secret_elements::mask(&mut resource);

    IndexResource {
        tenant: row.tenant,
        id: row.id,
        version_id: VersionId::new(row.version_id),
        project: row.project,
        fhir_method: row.fhir_method,
        resource_type: row.resource_type,
        resource,
        sequence: row.sequence,
    }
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
/// each with its sequence, to be parked so the cursor can move past them.
fn failed_records(
    lease: &Lease,
    total: usize,
    outcome: IndexOutcome,
) -> Result<Vec<(i64, FailedIndexRecord)>, IndexingWorkerError> {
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
        .map(|failure| {
            let record = FailedIndexRecord {
                tenant: failure.resource.tenant,
                project: failure.resource.project,
                version_id: failure.resource.version_id,
                resource_type: failure.resource.resource_type.as_ref().to_string(),
                fhir_method: failure.resource.fhir_method,
                error_message: failure.error.to_string(),
            };
            (failure.resource.sequence, record)
        })
        .collect())
}

/// Logs the rows parked as the cursor moved past them.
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

/// How far a run has moved its cursor.
#[derive(Default)]
struct Progress {
    /// The rows it has moved past.
    rows: AtomicUsize,
    /// Whether it has moved at all. A slot's cursor may move past no row:
    /// to the watermark its run read up to.
    moved: AtomicBool,
}

/// What a run's task came to.
#[derive(Clone, Copy, Default)]
struct Ended {
    /// The rows the cursor moved past.
    rows: usize,
    /// Whether the cursor moved.
    moved: bool,
}

/// Indexes the leased cursor as a [run](run) for as long as the run lasts,
/// holding `_slot`, and returns how far its cursor moved. The run is
/// dropped where it stands once `lost` says the lease is.
///
/// A run that ends by itself has given its lease back. One that a failed
/// write stopped keeps its lease until it lapses, so that a write the search
/// backend may still be carrying out lands before another worker writes the
/// project. Either is logged.
async fn run_leased<Engine: SearchEngine + 'static>(
    indexing: Arc<Indexing<Engine>>,
    lease: Lease,
    mut lost: oneshot::Receiver<()>,
    _slot: OwnedSemaphorePermit,
) -> Ended {
    let _renewed = Renewed(&indexing.held_leases, lease.epoch);
    let progress = Progress::default();

    let outcome = {
        // Boxed: this is spawned per project, and its future holds the
        // run's state.
        let run = Box::pin(run::run(&indexing, &lease, &progress));
        // `lost` fails, and is then left out, once the lease is forgotten.
        tokio::select! {
            biased;
            Ok(()) = &mut lost => Err(Unacknowledged::LeaseLost),
            outcome = run => outcome,
        }
    };

    match outcome {
        Ok(()) => {}
        Err(Unacknowledged::WriteFailed(error)) => {
            tracing::error!(
                "Failed to index tenant: '{}' project: '{}', which stays leased for up to {:?} so that a write still under way lands first. Cause: '{:?}'",
                lease.tenant,
                lease.project.as_ref(),
                indexing.holder.lease_duration,
                error
            );
        }
        Err(Unacknowledged::LeaseLost) => {
            tracing::warn!(
                "Lost the {} lease of tenant '{}' project '{}' mid-run; whoever holds it now indexes its rows.",
                indexing.holder.consumer,
                lease.tenant,
                lease.project.as_ref()
            );
        }
    }
    Ended {
        rows: progress.rows.into_inner(),
        moved: progress.moved.into_inner(),
    }
}

/// What a run's task came to: nothing moved if it panicked, which is
/// logged.
fn ended(joined: Result<Ended, JoinError>) -> Ended {
    joined.unwrap_or_else(|join_error| {
        tracing::error!("Project indexing task panicked: '{:?}'", join_error);
        Ended::default()
    })
}

/// The rows a run's task acknowledged.
fn rows_acknowledged(joined: Result<Ended, JoinError>) -> usize {
    ended(joined).rows
}

/// What a look for cursors came to.
struct Started {
    /// How many runs it started.
    runs: usize,
    /// Whether a cursor may be waiting for a slot: none was free, or every
    /// free one was taken.
    slot_may_be_wanted: bool,
}

/// Reads the watermark, which the worker's runs then read up to, and claims
/// a cursor that has rows at or below it for every free run slot, in one
/// statement: each becomes a run among `runs`. With no slot free it claims
/// nothing. Once no slot is left, the runs that are waiting for rows end.
async fn start_runs<Engine: SearchEngine + 'static>(
    indexing: &Arc<Indexing<Engine>>,
    runs: &mut JoinSet<Ended>,
) -> Result<Started, OperationOutcomeError> {
    // It is a property of the sequence, not of a project: one read serves
    // the claim and every run.
    let safe_sequence = indexing.repo.max_safe_sequence().await?;
    indexing.publish(safe_sequence);

    let slots: Vec<OwnedSemaphorePermit> =
        std::iter::from_fn(|| indexing.slots.clone().try_acquire_owned().ok()).collect();
    if slots.is_empty() {
        indexing.slot_may_be_wanted.store(true, Ordering::Relaxed);
        indexing.slot_wanted.notify_waiters();
        return Ok(Started {
            runs: 0,
            slot_may_be_wanted: true,
        });
    }

    // Read before the claim is sent, as for a renewal.
    let claimed = Instant::now();
    let leases = indexing
        .holder
        .claim(
            &indexing.repo,
            safe_sequence,
            i64::try_from(slots.len()).unwrap_or(i64::MAX),
        )
        .await?;
    let started = Started {
        runs: leases.len(),
        slot_may_be_wanted: leases.len() == slots.len(),
    };
    indexing
        .slot_may_be_wanted
        .store(started.slot_may_be_wanted, Ordering::Relaxed);
    if started.slot_may_be_wanted {
        indexing.slot_wanted.notify_waiters();
    }

    for (lease, slot) in leases.into_iter().zip(slots) {
        let lost = indexing
            .held_leases
            .hold(&lease, claimed + indexing.holder.lease_duration);
        runs.spawn(run_leased(indexing.clone(), lease, lost, slot));
    }
    Ok(started)
}

/// Waits for the runs that end before `until`, or for all of them.
async fn gather(runs: &mut JoinSet<Ended>, until: tokio::time::Instant) {
    while !runs.is_empty() {
        tokio::select! {
            Some(ended) = runs.join_next() => {
                rows_acknowledged(ended);
            }
            () = tokio::time::sleep_until(until) => return,
        }
    }
}

/// Starts runs for as long as `running` says, then has every run give its
/// lease back and waits for them.
///
/// It looks for cursors every `poll_interval`, and sooner while rows are
/// flowing: at once after a claim that started a run and left a slot free,
/// and, with no slot left, once a run that moved its cursor has ended (past
/// rows, or a slot's to the watermark with none of its own to read: the
/// project's other slots may be waiting). A claim
/// reads every free cursor, so with many projects it takes long: that look
/// then waits until as long as the last claim took has passed, unless every
/// run has ended first. The runs that end meanwhile leave it more slots to
/// fill: a worker whose slots are all in use claims for at most half its
/// time.
async fn start_runs_while<Engine: SearchEngine + 'static>(
    indexing: &Arc<Indexing<Engine>>,
    running: &Mutex<bool>,
    poll_interval: Duration,
) {
    let mut runs = JoinSet::new();

    while *running.lock().await {
        while let Some(ended) = runs.try_join_next() {
            rows_acknowledged(ended);
        }

        let looking = tokio::time::Instant::now();
        let started = start_runs(indexing, &mut runs).await;
        let looked = tokio::time::Instant::now();
        let took = looked - looking;

        // How long to wait before the next look.
        let wait = match started {
            Ok(Started {
                slot_may_be_wanted: true,
                ..
            }) => tokio::select! {
                Some(joined) = runs.join_next() => {
                    if ended(joined).moved {
                        gather(&mut runs, looked + took).await;
                        None
                    } else {
                        Some(poll_interval)
                    }
                }
                () = tokio::time::sleep(poll_interval) => None,
            },
            Ok(Started { runs: 0, .. }) => Some(poll_interval),
            Ok(_) => None,
            Err(error) => {
                tracing::error!("Indexing pass failed: {:?}", error);
                Some(ERROR_BACKOFF)
            }
        };

        if let Some(wait) = wait {
            tokio::time::sleep(wait).await;
        }
    }

    indexing.stopping.store(true, Ordering::Relaxed);
    indexing.slot_wanted.notify_waiters();
    while let Some(ended) = runs.join_next().await {
        rows_acknowledged(ended);
    }
}

/// Reads the watermark whenever a run asks for it, for as long as it is
/// polled. A run asks when it has read up to the watermark and found rows:
/// while rows keep coming it reads on at once, and when none came it waits
/// for the next claim's read of the watermark.
async fn read_watermark_when_wanted<Engine>(indexing: &Indexing<Engine>) {
    loop {
        indexing.watermark_wanted.notified().await;
        match indexing.repo.max_safe_sequence().await {
            Ok(safe_sequence) => indexing.publish(safe_sequence),
            Err(error) => {
                tracing::error!("Failed to read the watermark: {:?}", error);
                tokio::time::sleep(ERROR_BACKOFF).await;
            }
        }
    }
}

/// What a running worker does, until it is told to stop and its runs have
/// ended. One task, so the rest stops with the runs: leases are renewed
/// until the last run of a stopping worker has ended.
async fn work<Engine: SearchEngine + 'static>(
    indexing: Arc<Indexing<Engine>>,
    running: Arc<Mutex<bool>>,
    poll_interval: Duration,
) {
    let renewals = renew_leases(
        indexing.repo.clone(),
        indexing.holder.clone(),
        indexing.held_leases.clone(),
    );
    tokio::select! {
        () = start_runs_while(&indexing, &running, poll_interval) => {}
        () = read_watermark_when_wanted(&indexing) => {}
        () = renewals => {}
        () = forget_deletes(indexing.engine.clone()) => {}
        () = merge_quiet_projects(&indexing) => {}
    }
}

/// Default `poll_interval_ms`: short enough that a write is searchable within
/// one poll of the `TestScript` runner's 100 ms wait, long enough to cap idle
/// polling (and with it the watermark scans) at ten claims a second.
const DEFAULT_POLL_INTERVAL_MS: u64 = 100;

/// Default `max_concurrent_limit`.
const DEFAULT_BATCH_SIZE: u64 = 1000;

/// Default `project_concurrency`. Matches `PostgresRepoConfig::default`'s
/// `max_connections`: a run reads on one connection at a time.
const DEFAULT_RUNS: u64 = 10;

/// Default `lanes_per_run`.
const DEFAULT_LANES: u64 = 8;

/// Default `max_bytes_in_flight`: room for a project indexed alone to keep
/// each of eight lanes with a batch in the search index and one queued, at
/// the 2 KB a resource of the indexing benchmark's.
const DEFAULT_BYTES_IN_FLIGHT: u64 = 64 * 1024 * 1024;

/// Default `write_concurrency` with Elasticsearch, which has no pool of
/// connections to take it from.
const DEFAULT_ELASTICSEARCH_WRITES: u64 = 16;

/// How long a run that has caught up keeps its lease, waiting for more rows:
/// a project written to at least this often is claimed once.
const LINGER: Duration = Duration::from_secs(1);

/// How long a run reads on once every run slot is taken. Long enough that
/// the claim and the release each turn costs are a small part of it, and
/// short enough that a project waiting for a slot is not kept long.
const TURN: Duration = Duration::from_millis(250);

/// Default `lease_seconds`. A worker that dies mid-run keeps its projects
/// from the others for at most this long, and so does a failed write.
const DEFAULT_LEASE_SECONDS: u64 = 30;

/// How long the worker waits after the watermark or the claim could not be
/// read: no reason to look again soon.
const ERROR_BACKOFF: Duration = Duration::from_secs(1);

/// How long the search index remembers a delete, and so how late a version
/// written before the delete may reach the index and still be refused. A
/// worker abandons a run once its lease has run out by its own clock, so a
/// write this late comes from one that was stopped mid-write for as long and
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

/// How long no slot of a project that a run split is claimed, which is as
/// long as nothing is written to it, before a worker merges it. Split, a
/// project costs a claim of each of its slots for every write to it, which
/// is little; a merge that came between two bursts of an import would have
/// the next one find the project behind and split it again.
const QUIET_BEFORE_MERGE: Duration = Duration::from_mins(5);

/// Merges the projects that a run split and that have been quiet for
/// [`Limits::quiet_before_merge`], five times in that time, for as long as
/// it is polled. Every worker does, whether or not its own runs split
/// projects: a project another is merging is skipped. A failure is logged
/// and the next round is due.
async fn merge_quiet_projects<Engine>(indexing: &Indexing<Engine>) {
    let quiet_for = indexing.limits.quiet_before_merge;
    let mut ticks = tokio::time::interval((quiet_for / 5).max(Duration::from_millis(1)));
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let consumer = indexing.holder.consumer;
        match feed_cursor::merge_quiet(&indexing.repo, consumer, quiet_for).await {
            Ok(merged) => {
                for (tenant, project) in merged {
                    tracing::info!(
                        "Merged the slots of the {consumer} cursor of tenant '{tenant}' project '{}': nothing was written to it for {quiet_for:?}.",
                        project.as_ref()
                    );
                }
            }
            Err(error) => tracing::warn!(
                "Failed to merge the split projects that are quiet, will retry: {error:?}"
            ),
        }
    }
}

pub struct IndexingWorker {
    limits: Limits,
    poll_interval: Duration,
    lease_duration: Duration,
    running: Arc<tokio::sync::Mutex<bool>>,
    repo: Arc<PGConnection>,
    search_engine: Arc<SearchEngineBackend>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkerEnvironment {
    /// The most rows read from a project in one statement, and the most a
    /// lane writes to the search index in one transaction or bulk request.
    pub max_concurrent_limit: Option<u64>,
    /// The most projects indexed at once: each is a run, which holds the
    /// project's lease. Its name from when indexing went tenant by tenant,
    /// `tenant_concurrency`, is still read; giving both names is an error.
    #[serde(alias = "tenant_concurrency")]
    pub project_concurrency: Option<u64>,
    /// The lanes of a run: how many writes to the search index one project
    /// may have in flight.
    pub lanes_per_run: Option<u64>,
    /// The most writes to the search index in flight, over every project.
    /// Unset: one less than the connections of the Postgres search pool, or
    /// 16 with Elasticsearch.
    pub write_concurrency: Option<u64>,
    /// The most a worker holds of rows read and not yet acknowledged, over
    /// every project, in bytes of their resources as the repository stores
    /// them. A read may pass it by its last row. The projects being read
    /// share it equally.
    pub max_bytes_in_flight: Option<u64>,
    /// How many threads extract what is indexed from resources, apart from
    /// the threads that read and write. Unset: one for each of the machine's
    /// processors.
    pub extract_threads: Option<u64>,
    /// How often a worker looks for projects with rows to index, and for
    /// more rows in the ones it is indexing. Bounds the idle poll rate, and
    /// with it the `max_safe_seq` watermark scans; while rows keep coming it
    /// looks again at once.
    pub poll_interval_ms: Option<u64>,
    /// How long one claim or renewal holds a project for this worker, in
    /// seconds. A run's lease is renewed every third of it, so a run may
    /// take longer; a worker that stops renewing for this long loses the
    /// project to another.
    pub lease_seconds: Option<u64>,
    /// How many rows a project's run has still to read when it splits the
    /// project into its slots, which every worker then indexes at once. A
    /// worker merges the project again once nothing has been written to it
    /// for five minutes. Unset: a project is split by `admin index split`
    /// alone.
    pub split_lag_rows: Option<u64>,
    pub repo: RepoConfig,
    pub search: SearchConfig,
}

impl Default for WorkerEnvironment {
    fn default() -> Self {
        Self {
            max_concurrent_limit: Some(DEFAULT_BATCH_SIZE),
            project_concurrency: Some(DEFAULT_RUNS),
            lanes_per_run: Some(DEFAULT_LANES),
            write_concurrency: None,
            max_bytes_in_flight: Some(DEFAULT_BYTES_IN_FLIGHT),
            extract_threads: None,
            poll_interval_ms: Some(DEFAULT_POLL_INTERVAL_MS),
            lease_seconds: Some(DEFAULT_LEASE_SECONDS),
            split_lag_rows: None,
            repo: RepoConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

impl WorkerEnvironment {
    /// The settings as limits, each at least one.
    fn limits(&self) -> Limits {
        let at_least_one = |setting: u64| usize::try_from(setting.max(1)).unwrap_or(usize::MAX);
        let writes = self.write_concurrency.unwrap_or(match &self.search {
            // One connection stays free for what is not a lane's write.
            SearchConfig::Postgres(postgres) => {
                u64::from(postgres.max_connections).saturating_sub(1)
            }
            SearchConfig::Elasticsearch(_) => DEFAULT_ELASTICSEARCH_WRITES,
        });
        let batch_size = self
            .max_concurrent_limit
            .unwrap_or(DEFAULT_BATCH_SIZE)
            .max(1);
        let lanes = at_least_one(self.lanes_per_run.unwrap_or(DEFAULT_LANES));
        Limits {
            batch_size,
            runs: at_least_one(self.project_concurrency.unwrap_or(DEFAULT_RUNS)),
            lanes,
            // What each lane would write of a full chunk.
            small_chunk_rows: usize::try_from(batch_size).unwrap_or(usize::MAX) / lanes,
            writes: at_least_one(writes),
            bytes_in_flight: self
                .max_bytes_in_flight
                .unwrap_or(DEFAULT_BYTES_IN_FLIGHT)
                .max(1),
            linger: LINGER,
            turn: TURN,
            split_lag_rows: self.split_lag_rows.map(|rows| rows.max(1)),
            quiet_before_merge: QUIET_BEFORE_MERGE,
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

        // The threads start with the first batch, so the first worker of a
        // process sets how many there are.
        if let Some(threads) = config.extract_threads {
            extraction::set_threads(usize::try_from(threads.max(1)).unwrap_or(usize::MAX));
        }

        Ok(Self {
            limits: config.limits(),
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
    fn run(&self) -> impl Future<Output = Result<JoinHandle<()>, OperationOutcomeError>> {
        let indexing = Arc::new(Indexing::new(
            self.repo.clone(),
            self.search_engine.clone(),
            Leaseholder::new(self.search_engine.lock_kind().as_str(), self.lease_duration),
            self.limits,
        ));
        tracing::info!(
            worker = %indexing.holder.owner,
            consumer = indexing.holder.consumer,
            limits = ?indexing.limits,
            "Starting indexing worker..."
        );
        std::future::ready(Ok(tokio::spawn(work(
            indexing,
            self.running.clone(),
            self.poll_interval,
        ))))
    }

    async fn stop(&mut self) -> Result<(), OperationOutcomeError> {
        let mut running = self.running.lock().await;
        *running = false;
        Ok(())
    }
}

/// Has the project indexed into `backend` as its
/// [slots](haste_repository::sequence::SLOTS): each has a cursor of its own
/// that any worker may lease, so the project is indexed by as many runs at
/// once as it has slots, over as many workers as there are. Each resource's
/// versions are in one slot and still indexed in the order written.
///
/// The slots start from where the project's cursor stood. A run that was
/// indexing the project stops at its next renewal, and what it had written
/// past that point is written again. False, and nothing changes, if there
/// is no such project or it is split already.
///
/// # Errors
///
/// Fails if the repository could not be written.
pub async fn split_project(
    repo: &PGConnection,
    backend: SearchIndexBackend,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<bool, OperationOutcomeError> {
    feed_cursor::split(repo, backend.as_str(), tenant, project).await
}

/// Has a project that was [split](split_project) indexed as one run again,
/// from the lowest position its slots reached: the rows above it that a
/// slot had passed are indexed again. Runs that were indexing its slots
/// stop at their next renewal. False, and nothing changes, if the project
/// is not split.
///
/// # Errors
///
/// Fails if the repository could not be written.
pub async fn merge_project(
    repo: &PGConnection,
    backend: SearchIndexBackend,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<bool, OperationOutcomeError> {
    feed_cursor::merge(repo, backend.as_str(), tenant, project).await
}

#[cfg(test)]
mod tests;
