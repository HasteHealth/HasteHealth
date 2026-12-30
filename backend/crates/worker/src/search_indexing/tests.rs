use super::*;
use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, terminology::IssueType};
use haste_fhir_search::{
    AnyOf, IndexFailure, SearchOptions, SearchParameterResolve, SearchReturn,
    config::ElasticsearchConfig,
    elastic_search::RefreshPolicy,
    memory::SearchParametersIndex,
    pg_search::{PgSearchEngine, search_parameter_resolver::PgIndexSearch},
    project_parameters::{IndexSearch, ProjectParameterResolver},
};
use haste_fhirpath::FPEngine;
use haste_repository::{
    sequence::SLOTS,
    types::{SearchIndexBackend, SupportedFHIRVersions},
};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::sync::Notify;

const TENANT: &str = "tenant-a";
const CONSUMER: &str = SearchIndexBackend::Postgres.as_str();
/// Longer than any test: a lease of this length ends only when a test ends it.
const LEASE_DURATION: Duration = Duration::from_secs(60);

fn tenant() -> TenantId {
    TenantId::new(TENANT.to_owned()).expect("valid tenant id")
}

fn project_id(project: &str) -> ProjectId {
    ProjectId::new(project.to_owned()).expect("valid project id")
}

fn holder(owner: &str, lease_duration: Duration) -> Leaseholder {
    Leaseholder {
        consumer: CONSUMER,
        owner: owner.to_owned(),
        lease_duration,
    }
}

/// The limits of the tests' workers: chunks of `batch_size` rows, `runs`
/// run slots, and one lane, so that a project's rows reach the engine in
/// the order written.
///
/// A run ends as soon as it has caught up, and once no slot is free as soon
/// as it has read one chunk. So a pass indexes each project it claims up to
/// the watermark, or, with a single slot, one chunk of one project.
fn limits(batch_size: u64, runs: usize) -> Limits {
    Limits {
        batch_size,
        runs,
        lanes: 1,
        small_chunk_rows: 0,
        writes: 16,
        bytes_in_flight: u64::MAX,
        linger: Duration::ZERO,
        turn: Duration::ZERO,
        split_lag_rows: None,
        quiet_before_merge: Duration::from_mins(5),
    }
}

/// A worker named `owner` that indexes into `engine`, with
/// [`limits`]`(batch_size, runs)`.
fn worker<Engine>(
    pool: &PgPool,
    engine: Arc<Engine>,
    owner: &str,
    lease_duration: Duration,
    batch_size: u64,
    runs: usize,
) -> Arc<Indexing<Engine>> {
    worker_with(
        pool,
        engine,
        holder(owner, lease_duration),
        limits(batch_size, runs),
    )
}

fn worker_with<Engine>(
    pool: &PgPool,
    engine: Arc<Engine>,
    holder: Leaseholder,
    limits: Limits,
) -> Arc<Indexing<Engine>> {
    Arc::new(Indexing::new(
        Arc::new(PGConnection::pool(pool.clone())),
        engine,
        holder,
        limits,
    ))
}

/// One row as the search engine received it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Received {
    project: String,
    resource_type: String,
    id: String,
    sequence: i64,
}

/// Records every batch it is asked to index, in the order the calls reach
/// it, and indexes nothing. Engines made with [`Self::sharing`] stand for
/// other workers, recording to one log. It can be made to fail its next
/// write or to panic in it, to report the first row of every batch as
/// failed, and to stop in
/// `index` until told to go on, for every batch or for those that hold a
/// row it is told to stop on.
#[derive(Default)]
struct RecordingEngine {
    log: Arc<std::sync::Mutex<Vec<Received>>>,
    /// How many rows each call held, in the order the calls returned.
    batches: std::sync::Mutex<Vec<usize>>,
    /// The calls in flight, and the most there were at once.
    writing: AtomicUsize,
    most_writing: AtomicUsize,
    fail_write: AtomicBool,
    panic_write: AtomicBool,
    fail_first_row: bool,
    pause: Option<Pause>,
    /// With `pause`: only a batch that holds such a row stops.
    pause_on: Option<fn(&IndexResource) -> bool>,
}

/// Where a paused [`RecordingEngine`] stops: in `index`, once it has
/// notified `reached`, until `resume` is notified.
#[derive(Default)]
struct Pause {
    reached: Notify,
    resume: Notify,
}

impl RecordingEngine {
    /// Another worker's engine, recording to this one's log.
    fn sharing(&self) -> Self {
        Self {
            log: self.log.clone(),
            ..Self::default()
        }
    }

    fn paused() -> Self {
        Self {
            pause: Some(Pause::default()),
            ..Self::default()
        }
    }

    /// Stops in `index` only with a batch that holds a row `stops` is true
    /// of.
    fn paused_on(stops: fn(&IndexResource) -> bool) -> Self {
        Self {
            pause_on: Some(stops),
            ..Self::paused()
        }
    }

    fn pause(&self) -> &Pause {
        self.pause.as_ref().expect("a paused engine")
    }

    /// Every row indexed, by any worker sharing the log, in order.
    fn received(&self) -> Vec<Received> {
        self.log.lock().expect("not poisoned").clone()
    }

    fn sequences(&self) -> Vec<i64> {
        self.received().iter().map(|row| row.sequence).collect()
    }

    fn batches(&self) -> Vec<usize> {
        self.batches.lock().expect("not poisoned").clone()
    }

    /// Has the next write that gets as far as writing go wrong.
    fn goes_wrong(&self, how: Wrong) {
        match how {
            Wrong::Fails => self.fail_write.store(true, Ordering::SeqCst),
            Wrong::Panics => self.panic_write.store(true, Ordering::SeqCst),
        }
    }
}

/// How a write goes wrong.
#[derive(Clone, Copy, Debug)]
enum Wrong {
    Fails,
    Panics,
}

/// Counts a call to `index` as in flight until it is dropped.
struct Writing<'a>(&'a AtomicUsize);

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn failure() -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), "test failure".to_owned())
}

impl SearchEngine for RecordingEngine {
    async fn search(
        &self,
        _fhir_version: &SupportedFHIRVersions,
        _tenant: &TenantId,
        _project: &ProjectId,
        _search_request: &SearchRequest,
        _options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        Ok(SearchReturn {
            total: None,
            entries: Vec::new(),
        })
    }

    async fn check_filter(
        &self,
        _fhir_version: &SupportedFHIRVersions,
        _tenant: &TenantId,
        _project: &ProjectId,
        _resource_type: &AnyResourceType,
        _filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        Ok(())
    }

    async fn index(
        &self,
        _fhir_version: SupportedFHIRVersions,
        mut resources: Vec<IndexResource>,
        _own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        let writing = self.writing.fetch_add(1, Ordering::SeqCst) + 1;
        let _writing = Writing(&self.writing);
        self.most_writing.fetch_max(writing, Ordering::SeqCst);

        if let Some(pause) = &self.pause
            && self
                .pause_on
                .is_none_or(|stops| resources.iter().any(stops))
        {
            pause.reached.notify_one();
            pause.resume.notified().await;
        }
        // Long enough for the other workers' batches to overlap this one.
        tokio::time::sleep(Duration::from_millis(2)).await;
        if self.fail_write.swap(false, Ordering::SeqCst) {
            return Err(failure());
        }
        assert!(
            !self.panic_write.swap(false, Ordering::SeqCst),
            "the write panics"
        );
        self.batches
            .lock()
            .expect("not poisoned")
            .push(resources.len());
        self.log
            .lock()
            .expect("not poisoned")
            .extend(resources.iter().map(|resource| Received {
                project: resource.project.as_ref().to_owned(),
                resource_type: resource.resource_type.as_ref().to_owned(),
                id: resource.id.as_ref().to_owned(),
                sequence: resource.sequence,
            }));
        let failed: Vec<IndexFailure> = resources
            .drain(..usize::from(self.fail_first_row))
            .map(|resource| IndexFailure {
                resource,
                error: failure(),
            })
            .collect();
        Ok(IndexOutcome {
            succeeded: resources.len(),
            failed,
        })
    }

    async fn forget_deletes(
        &self,
        _remembered_for: Duration,
    ) -> Result<u64, OperationOutcomeError> {
        Ok(0)
    }

    async fn migrate(
        &self,
        _fhir_version: &SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        Ok(())
    }
}

async fn create_projects(pool: &PgPool, projects: &[&str]) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(TENANT)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version) SELECT $1, id, 'r4' FROM unnest($2::text[]) AS id",
    )
    .bind(TENANT)
    .bind(projects)
    .execute(pool)
    .await?;
    Ok(())
}

/// How a write begins: registered with the watermark, as the server's are.
const BEGIN_WRITE: &str = "BEGIN; SELECT register_sequence_transaction('resources_sequence_seq')";

/// Inserts one version of a resource and returns its sequence.
async fn insert(
    executor: impl sqlx::PgExecutor<'_>,
    project: &str,
    resource_type: &str,
    id: &str,
    method: &str,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         VALUES ($1, $2, 'author', 'Membership', 'r4', $5::fhir_method,
             jsonb_build_object(
                 'resourceType', $3::text,
                 'id', $4::text,
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z')))
         RETURNING sequence",
    )
    .bind(TENANT)
    .bind(project)
    .bind(resource_type)
    .bind(id)
    .bind(method)
    .fetch_one(executor)
    .await
}

/// Writes one version of a resource in a transaction of its own and returns
/// its sequence.
async fn write(
    pool: &PgPool,
    project: &str,
    resource_type: &str,
    id: &str,
    method: &str,
) -> sqlx::Result<i64> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let sequence = insert(&mut *tx, project, resource_type, id, method).await?;
    tx.commit().await?;
    Ok(sequence)
}

/// Writes `count` patients to the project and returns their sequences.
async fn write_patients(pool: &PgPool, project: &str, count: usize) -> sqlx::Result<Vec<i64>> {
    let mut sequences = Vec::with_capacity(count);
    for n in 0..count {
        sequences.push(write(pool, project, "Patient", &format!("p{n}"), "create").await?);
    }
    Ok(sequences)
}

/// Every row of the database, in sequence order, as a search engine
/// receives it.
async fn all_rows(pool: &PgPool) -> sqlx::Result<Vec<Received>> {
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT project, resource_type, id, sequence FROM resources ORDER BY sequence",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(project, resource_type, id, sequence)| Received {
            project,
            resource_type,
            id,
            sequence,
        })
        .collect())
}

async fn watermark(pool: &PgPool) -> i64 {
    PGConnection::pool(pool.clone())
        .max_safe_sequence()
        .await
        .expect("the watermark is read")
}

async fn cursor(pool: &PgPool, project: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT position FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

/// Who holds the project's cursor, lapsed or not.
async fn owner(pool: &PgPool, project: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT owner FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

async fn epoch(pool: &PgPool, project: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT epoch FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

/// Ends every lease now held, as time passing would.
async fn lapse(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE feed_cursors SET lease_expires_at = now() - interval '1 second'
         WHERE consumer = $1 AND owner IS NOT NULL AND lease_expires_at >= now()",
    )
    .bind(CONSUMER)
    .execute(pool)
    .await?;
    Ok(())
}

/// Ends every lease now held that no statement is writing to. Unlike
/// [`lapse`] it waits for no row, so it cannot deadlock with a worker's
/// renewal of several leases.
async fn lapse_unlocked(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE feed_cursors c SET lease_expires_at = now() - interval '1 second'
         FROM (
             SELECT tenant, project, slot FROM feed_cursors
             WHERE consumer = $1 AND owner IS NOT NULL AND lease_expires_at >= now()
             FOR NO KEY UPDATE SKIP LOCKED
         ) AS held
         WHERE c.tenant = held.tenant AND c.project = held.project AND c.consumer = $1
           AND c.slot = held.slot",
    )
    .bind(CONSUMER)
    .execute(pool)
    .await?;
    Ok(())
}

/// Gives the project's cursors to `owner` for a minute, as a claim by that
/// worker would once the lease on them had lapsed.
async fn claim_as(
    executor: impl sqlx::PgExecutor<'_>,
    project: &str,
    owner: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE feed_cursors
         SET owner = $4, lease_expires_at = now() + interval '60 seconds',
             epoch = nextval('feed_cursors_epoch_seq')
         WHERE tenant = $1 AND project = $2 AND consumer = $3",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .bind(owner)
    .execute(executor)
    .await?;
    Ok(())
}

async fn parked(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM failed_search_indexing")
        .fetch_one(pool)
        .await
}

/// How many cursors a claim may take have rows of their project above them.
async fn cursors_behind(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM feed_cursors c
         WHERE c.consumer = $1 AND NOT c.split
         AND c.position <
             COALESCE((SELECT max(r.sequence) FROM resources r
                 WHERE r.tenant = c.tenant AND r.project = c.project), 0)",
    )
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

/// Claims a cursor for each of the worker's free run slots, waits until
/// every run has ended and returns the rows they acknowledged.
async fn one_pass<Engine: SearchEngine + 'static>(worker: &Arc<Indexing<Engine>>) -> usize {
    let mut runs = JoinSet::new();
    start_runs(worker, &mut runs).await.expect("a claim");
    let mut rows = 0;
    while let Some(ended) = runs.join_next().await {
        rows += rows_acknowledged(ended);
    }
    rows
}

/// Waits until the project's cursor is at `position`, for as long as a test
/// may take.
async fn cursor_reaches(pool: &PgPool, project: &str, position: i64) -> sqlx::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let at = cursor(pool, project).await?;
        if at == position {
            return Ok(());
        }
        assert!(
            Instant::now() < deadline,
            "the cursor of {project} is at {at}, not {position}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// A run moves its cursor to the last row it read and ends its lease. A
/// cursor leased to another worker, or that another worker is claiming, is
/// left alone, and a pass with nothing to read claims nothing.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_moves_its_cursor_and_ends_its_lease(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 5).await?;
    let engine = Arc::new(RecordingEngine::default());
    // One run slot: a pass is one chunk.
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 1);

    assert_eq!(one_pass(&a).await, 2);
    assert_eq!(cursor(&pool, "project-a").await?, rows[1]);
    assert_eq!(owner(&pool, "project-a").await?, None);

    // Leased to another worker: nothing is read and the cursor stays.
    let repo = PGConnection::pool(pool.clone());
    let b = holder("worker-b", LEASE_DURATION);
    let held = b
        .claim(&repo, watermark(&pool).await, 10)
        .await
        .expect("a claim");
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].position, rows[1]);
    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-b")
    );
    b.release(&repo, &held[0]).await.expect("released");
    assert_eq!(owner(&pool, "project-a").await?, None);

    // Being claimed by another worker, whose statement has not committed: a
    // claim neither waits for the cursor nor takes it.
    let mut claiming = pool.begin().await?;
    claim_as(&mut *claiming, "project-a", "worker-b").await?;
    let racing = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    claiming.commit().await?;
    assert_eq!(
        racing.await.expect("the pass finished"),
        0,
        "one cursor went to two workers"
    );
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-b")
    );
    assert_eq!(engine.sequences(), rows[..2]);

    // The rest of the project once that lease lapses, then nothing more.
    lapse(&pool).await?;
    while one_pass(&a).await > 0 {}
    assert_eq!(cursor(&pool, "project-a").await?, rows[4]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(engine.sequences(), rows);

    // Nothing to read: nothing is claimed.
    let last_claim = epoch(&pool, "project-a").await?;
    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(epoch(&pool, "project-a").await?, last_claim);
    Ok(())
}

/// A pass reads no row above a write still in flight, though later rows
/// have committed: the cursor would move past the row that write is about
/// to commit. It reads the rows below the write, then claims nothing until
/// the write commits, and then reads the rest in order.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_pass_stops_below_a_write_still_in_flight(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let first = write(&pool, "project-a", "Patient", "first", "create").await?;
    let mut held_leases = pool.begin_with(BEGIN_WRITE).await?;
    let early = insert(&mut *held_leases, "project-a", "Patient", "early", "create").await?;
    let late = write(&pool, "project-a", "Patient", "late", "create").await?;
    assert!(first < early && early < late);

    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 10, 10);
    assert_eq!(one_pass(&a).await, 1);
    assert_eq!(engine.sequences(), [first]);
    assert_eq!(cursor(&pool, "project-a").await?, first);

    let last_claim = epoch(&pool, "project-a").await?;
    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(epoch(&pool, "project-a").await?, last_claim, "claimed");

    held_leases.commit().await?;
    assert_eq!(one_pass(&a).await, 2);
    assert_eq!(engine.sequences(), [first, early, late]);
    assert_eq!(cursor(&pool, "project-a").await?, late);
    Ok(())
}

/// A worker whose lease lapsed mid-run, and whose cursor another worker has
/// claimed since, acknowledges nothing: the cursor stays where the other
/// worker put it and none of its rows' failures are parked. Nor does the old
/// lease renew or release the cursor, even for the same worker. Each worker
/// has one run slot, so a pass is one chunk.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_whose_lease_lapsed_acknowledges_nothing(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 6).await?;

    // Worker A claims the cursor, reads a batch and stops indexing it.
    let slow = Arc::new(RecordingEngine {
        fail_first_row: true,
        ..RecordingEngine::paused()
    });
    let a = worker(&pool, slow.clone(), "worker-a", LEASE_DURATION, 2, 1);
    let first = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    slow.pause().reached.notified().await;

    // A's lease lapses, and worker B indexes that batch and the next.
    lapse(&pool).await?;
    let fast = Arc::new(RecordingEngine::default());
    let b = worker(&pool, fast.clone(), "worker-b", LEASE_DURATION, 2, 1);
    assert_eq!(one_pass(&b).await, 2);
    assert_eq!(one_pass(&b).await, 2);
    assert_eq!(cursor(&pool, "project-a").await?, rows[3]);

    // A goes on and finds its lease gone: the cursor does not go back to the
    // end of A's batch, and the row A's engine failed on is not parked.
    slow.pause().resume.notify_one();
    assert_eq!(first.await.expect("worker A finishes"), 0);
    assert_eq!(cursor(&pool, "project-a").await?, rows[3]);
    assert_eq!(parked(&pool).await?, 0);
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(fast.sequences(), rows[..4]);

    // A lease that lapsed and whose cursor was claimed again, by the same
    // worker here, acknowledges, releases and renews nothing.
    let repo = PGConnection::pool(pool.clone());
    let safe_sequence = watermark(&pool).await;
    let holder = holder("worker-a", LEASE_DURATION);
    let old = holder
        .claim(&repo, safe_sequence, 10)
        .await
        .expect("claimed");
    lapse(&pool).await?;
    let new = holder
        .claim(&repo, safe_sequence, 10)
        .await
        .expect("claimed");
    assert!(new[0].epoch > old[0].epoch);
    assert!(
        !holder
            .acknowledge(&repo, &old[0], rows[5], &[])
            .await
            .expect("an acknowledgement")
    );
    holder.release(&repo, &old[0]).await.expect("a release");
    let held = [(tenant(), project_id("project-a"), old[0].epoch)];
    assert_eq!(
        holder.renew(&repo, &held).await.expect("a renewal"),
        Vec::<i64>::new()
    );
    assert_eq!(cursor(&pool, "project-a").await?, rows[3]);
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-a")
    );

    // The lease that holds the cursor does all three.
    let held = [(tenant(), project_id("project-a"), new[0].epoch)];
    assert_eq!(
        holder.renew(&repo, &held).await.expect("a renewal"),
        vec![new[0].epoch]
    );
    assert!(
        holder
            .acknowledge(&repo, &new[0], rows[5], &[])
            .await
            .expect("an acknowledgement")
    );
    assert_eq!(cursor(&pool, "project-a").await?, rows[5]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    Ok(())
}

/// A run whose read fails gives its lease back, so the project can be
/// retried at once. One whose write fails keeps it until it lapses, leaving
/// a write the search backend may still be making time to land before
/// another worker writes the project. The worker has one run slot, so a pass
/// is one chunk.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn only_a_failed_write_keeps_the_lease(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    // A row that fails the read: it is stored as a FHIR version this server
    // has no model of, so the server is the wrong one for the project.
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    sqlx::query(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         VALUES ($1, 'project-a', 'author', 'Membership', 'r4b', 'create',
             jsonb_build_object(
                 'resourceType', 'Patient',
                 'id', 'x',
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z')))",
    )
    .bind(TENANT)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 1);

    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(owner(&pool, "project-a").await?, None, "released");
    assert_eq!(cursor(&pool, "project-a").await?, 0);
    assert_eq!(parked(&pool).await?, 0);

    sqlx::query("DELETE FROM resources WHERE fhir_version = 'r4b'")
        .execute(&pool)
        .await?;
    let rows = write_patients(&pool, "project-a", 3).await?;

    engine.fail_write.store(true, Ordering::SeqCst);
    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-a"),
        "kept"
    );
    assert_eq!(cursor(&pool, "project-a").await?, 0);
    assert_eq!(one_pass(&a).await, 0, "still leased");
    assert!(engine.received().is_empty());

    lapse(&pool).await?;
    assert_eq!(one_pass(&a).await, 2);
    assert_eq!(cursor(&pool, "project-a").await?, rows[1]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(engine.sequences(), rows[..2]);
    Ok(())
}

/// The rows a batch's search engine fails on are parked with the
/// acknowledgement, and the cursor moves past them.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn rows_that_fail_indexing_are_parked_as_the_cursor_moves(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 3).await?;
    let engine = Arc::new(RecordingEngine {
        fail_first_row: true,
        ..RecordingEngine::default()
    });
    let a = worker(&pool, engine, "worker-a", LEASE_DURATION, 10, 10);

    assert_eq!(one_pass(&a).await, 3);
    assert_eq!(cursor(&pool, "project-a").await?, rows[2]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    let parked: Vec<String> = sqlx::query_scalar(
        "SELECT r.id FROM failed_search_indexing f
         JOIN resources r USING (tenant, project, version_id)",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(parked, ["p0"]);
    Ok(())
}

/// Claims take the cursors claimed longest ago first, so a project that
/// always has rows to read cannot keep the others waiting, and never more
/// than the limit.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn claims_take_turns_between_projects(pool: PgPool) -> sqlx::Result<()> {
    let projects = ["project-a", "project-b", "project-c"];
    create_projects(&pool, &projects).await?;
    for project in projects {
        write_patients(&pool, project, 1).await?;
    }
    let repo = PGConnection::pool(pool.clone());
    let safe_sequence = watermark(&pool).await;
    let holder = holder("worker-a", LEASE_DURATION);

    // Each lease is given back with its rows unread, so every project has
    // work at every claim.
    let mut turns = Vec::new();
    for _ in 0..6 {
        let claimed = holder
            .claim(&repo, safe_sequence, 1)
            .await
            .expect("claimed");
        assert_eq!(claimed.len(), 1, "one cursor at a time");
        holder.release(&repo, &claimed[0]).await.expect("released");
        turns.push(claimed[0].project.as_ref().to_owned());
    }
    let first_round: HashSet<&str> = turns[..3].iter().map(String::as_str).collect();
    assert_eq!(first_round, HashSet::from(projects), "{turns:?}");
    assert_eq!(turns[3..], turns[..3]);

    let two = holder
        .claim(&repo, safe_sequence, 2)
        .await
        .expect("claimed");
    let two: HashSet<&str> = two.iter().map(|lease| lease.project.as_ref()).collect();
    assert_eq!(two, turns[..2].iter().map(String::as_str).collect());
    let rest = holder
        .claim(&repo, safe_sequence, 2)
        .await
        .expect("claimed");
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].project.as_ref(), turns[2]);
    Ok(())
}

/// Claims made at the same time never give one cursor to two workers.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn concurrent_claims_never_share_a_cursor(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let pool = pool_options
        .max_connections(20)
        .connect_with(connect_options)
        .await?;
    let projects = ["p1", "p2", "p3", "p4", "p5", "p6"];
    create_projects(&pool, &projects).await?;
    for project in projects {
        write_patients(&pool, project, 1).await?;
    }
    let safe_sequence = watermark(&pool).await;
    let repo = Arc::new(PGConnection::pool(pool.clone()));
    let held: Arc<std::sync::Mutex<HashSet<String>>> = Arc::default();

    let mut workers = JoinSet::new();
    for n in 0..12 {
        let (repo, held) = (repo.clone(), held.clone());
        workers.spawn(async move {
            let holder = holder(&format!("worker-{n}"), LEASE_DURATION);
            let mut claimed = 0;
            for _ in 0..40 {
                let leases = holder
                    .claim(&repo, safe_sequence, 2)
                    .await
                    .expect("a claim");
                for lease in &leases {
                    let project = lease.project.as_ref().to_owned();
                    assert!(
                        held.lock().expect("not poisoned").insert(project),
                        "{lease:?} is held by another worker"
                    );
                }
                tokio::task::yield_now().await;
                for lease in &leases {
                    held.lock()
                        .expect("not poisoned")
                        .remove(lease.project.as_ref());
                    holder.release(&repo, lease).await.expect("a release");
                }
                claimed += leases.len();
            }
            claimed
        });
    }
    let mut claimed = 0;
    while let Some(joined) = workers.join_next().await {
        claimed += joined.expect("the worker finished");
    }
    assert!(claimed > 0);
    Ok(())
}

/// The lease of a batch that takes longer than a lease is renewed until the
/// batch is acknowledged: no other worker can claim its cursor meanwhile.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_that_outlasts_its_lease_keeps_it(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 2).await?;
    let lease_duration = Duration::from_millis(900);
    let slow = Arc::new(RecordingEngine::paused());
    let a = worker(&pool, slow.clone(), "worker-a", lease_duration, 2, 10);
    let renewals = tokio::spawn(renew_leases(
        a.repo.clone(),
        a.holder.clone(),
        a.held_leases.clone(),
    ));
    let batch = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    slow.pause().reached.notified().await;

    tokio::time::sleep(lease_duration * 2).await;
    let repo = PGConnection::pool(pool.clone());
    let taken = holder("worker-b", LEASE_DURATION)
        .claim(&repo, watermark(&pool).await, 10)
        .await
        .expect("a claim");
    assert!(taken.is_empty(), "the lease lapsed mid-batch: {taken:?}");

    slow.pause().resume.notify_one();
    assert_eq!(batch.await.expect("the pass finished"), 2);
    assert_eq!(cursor(&pool, "project-a").await?, rows[1]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    renewals.abort();
    Ok(())
}

/// A worker learns from a renewal that another worker has claimed the
/// cursor of a batch it has in flight, and drops the batch where it stands.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_lost_lease_stops_its_batch(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    write_patients(&pool, "project-a", 2).await?;
    let slow = Arc::new(RecordingEngine::paused());
    let a = worker(
        &pool,
        slow.clone(),
        "worker-a",
        Duration::from_millis(900),
        2,
        10,
    );
    let renewals = tokio::spawn(renew_leases(
        a.repo.clone(),
        a.holder.clone(),
        a.held_leases.clone(),
    ));
    let batch = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    slow.pause().reached.notified().await;

    claim_as(&pool, "project-a", "worker-b").await?;

    // The engine is never told to go on: the batch ends because it is
    // dropped.
    let rows = tokio::time::timeout(Duration::from_secs(20), batch)
        .await
        .expect("the batch stops once its lease is lost")
        .expect("the pass finished");
    assert_eq!(rows, 0);
    assert!(slow.received().is_empty());
    assert_eq!(cursor(&pool, "project-a").await?, 0);
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-b")
    );
    assert!(a.held_leases.held().is_empty());
    renewals.abort();
    Ok(())
}

/// Writes rows `rows` of the concurrent tests, spread over `projects`:
/// versions of a few patients, some of them deletes.
async fn write_rows(
    pool: &PgPool,
    projects: &[&str],
    rows: std::ops::Range<usize>,
) -> sqlx::Result<()> {
    for n in rows {
        let project = projects[n % projects.len()];
        let patient = format!("p{}", n % 17);
        let method = if n % 13 == 12 { "delete" } else { "update" };
        write(pool, project, "Patient", &patient, method).await?;
        if n % 10 == 0 {
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
    }
    Ok(())
}

/// Watches the cursors for as long as it is polled, and panics if one goes
/// back: a cursor only ever moves forward, whoever moves it.
async fn cursors_never_go_back(pool: PgPool) {
    let mut last: HashMap<String, i64> = HashMap::new();
    loop {
        let positions: Vec<(String, i64)> = sqlx::query_as(
            "SELECT project || ' slot ' || slot, position FROM feed_cursors
             WHERE consumer = $1",
        )
        .bind(CONSUMER)
        .fetch_all(&pool)
        .await
        .expect("cursors");
        for (project, position) in positions {
            let before = last.insert(project.clone(), position).unwrap_or(0);
            assert!(before <= position, "{project} went back from {before}");
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// Runs three workers over three projects while they are written to, until
/// every cursor has reached the end of its project, and returns the rows
/// the workers' engines received and the rows written. With `lapsing`,
/// every lease held is ended every few milliseconds, so that workers keep
/// taking projects from each other mid-batch. With `split`, the first
/// project is indexed through its slots.
async fn index_concurrently(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
    lapsing: bool,
    split: bool,
) -> sqlx::Result<(Vec<Received>, Vec<Received>)> {
    let pool = pool_options
        .max_connections(20)
        .connect_with(connect_options)
        .await?;
    let projects = ["project-a", "project-b", "project-c"];
    create_projects(&pool, &projects).await?;
    if split {
        assert!(split_project(&pool, "project-a").await);
    }

    // A backlog, so that projects fill whole batches, then writes while the
    // workers run.
    write_rows(&pool, &projects, 0..90).await?;

    let engine = RecordingEngine::default();
    let written = Arc::new(AtomicBool::new(false));

    let mut workers = JoinSet::new();
    for n in 1..=3 {
        let worker = worker(
            &pool,
            Arc::new(engine.sharing()),
            &format!("worker-{n}"),
            LEASE_DURATION,
            4,
            2,
        );
        let (written, pool) = (written.clone(), pool.clone());
        workers.spawn(async move {
            loop {
                let done = written.load(Ordering::SeqCst);
                one_pass(&worker).await;
                if done && cursors_behind(&pool).await.expect("cursors") == 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
    }

    let watching = tokio::spawn(cursors_never_go_back(pool.clone()));
    let lapses = lapsing.then(|| {
        let pool = pool.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(7)).await;
                lapse(&pool).await.expect("leases lapse");
            }
        })
    });

    write_rows(&pool, &projects, 90..240).await?;
    written.store(true, Ordering::SeqCst);

    tokio::time::timeout(Duration::from_secs(120), async {
        while let Some(joined) = workers.join_next().await {
            joined.expect("the worker finished");
        }
    })
    .await
    .expect("the workers caught up");

    if let Some(lapses) = lapses {
        lapses.abort();
    }
    assert!(!watching.is_finished(), "a cursor went back");
    watching.abort();
    assert_eq!(parked(&pool).await?, 0);

    Ok((engine.received(), all_rows(&pool).await?))
}

/// Several workers indexing the same projects while they are written to
/// hand every row to the search index once, and every version of a resource
/// in the order it was written.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn concurrent_workers_index_every_row_once_in_order(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_concurrently(pool_options, connect_options, false, false).await?;
    assert_every_row_once_in_order(&received, all);
    Ok(())
}

/// Every row written was received once, and every version of a resource in
/// the order written.
fn assert_every_row_once_in_order(received: &[Received], mut all: Vec<Received>) {
    let mut once = received.to_vec();
    once.sort();
    all.sort();
    assert_eq!(once, all, "every row exactly once");

    let mut last_of: HashMap<(&str, &str), i64> = HashMap::new();
    for row in received {
        if let Some(last) = last_of.insert((&row.project, &row.id), row.sequence) {
            assert!(last < row.sequence, "{row:?} after sequence {last}");
        }
    }
}

/// The same with leases that keep lapsing mid-batch. A batch may then reach
/// the search index from two workers, which the index has to tell apart, but
/// no row is missed, only the lease that holds a cursor moves it, and every
/// cursor reaches the end of its project.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn workers_whose_leases_lapse_still_index_every_row(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_concurrently(pool_options, connect_options, true, false).await?;

    let received: HashSet<Received> = received.into_iter().collect();
    let all: HashSet<Received> = all.into_iter().collect();
    assert_eq!(received, all, "every row at least once");
    Ok(())
}

/// An idle pass over 10,000 projects claims nothing, and a pass after one
/// of them is written to claims that one alone.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_pass_over_10_000_projects_claims_only_those_with_rows_to_read(
    pool: PgPool,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(TENANT)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version)
         SELECT $1, 'project-' || n, 'r4' FROM generate_series(1, 10000) AS n",
    )
    .bind(TENANT)
    .execute(&pool)
    .await?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    sqlx::query(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         SELECT $1, 'project-' || n, 'author', 'Membership', 'r4', 'create',
             jsonb_build_object(
                 'resourceType', 'Patient',
                 'id', 'p' || n,
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z'))
         FROM generate_series(1, 10000) AS n",
    )
    .bind(TENANT)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    // Every cursor has read its project to the end.
    sqlx::query(
        "UPDATE feed_cursors c SET position = (
             SELECT max(r.sequence) FROM resources r
             WHERE r.tenant = c.tenant AND r.project = c.project)
         WHERE c.tenant = $1",
    )
    .bind(TENANT)
    .execute(&pool)
    .await?;

    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 100, 10);
    let claims = "SELECT count(*) FROM feed_cursors WHERE epoch > 0";

    assert_eq!(one_pass(&a).await, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(claims)
            .fetch_one(&pool)
            .await?,
        0
    );

    let written = write(&pool, "project-7391", "Patient", "new", "create").await?;
    assert_eq!(one_pass(&a).await, 1);
    assert_eq!(engine.sequences(), [written]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(claims)
            .fetch_one(&pool)
            .await?,
        1
    );
    assert_eq!(cursor(&pool, "project-7391").await?, written);
    Ok(())
}

/// The migration carries every cursor of `search_index_locks` over to
/// `feed_cursors`, unleased, and a project created after it gets a cursor
/// for each search backend.
#[sqlx::test(migrations = false)]
async fn the_migration_carries_every_cursor_over(pool: PgPool) -> sqlx::Result<()> {
    let migrator = sqlx::migrate!("../migrations/sql/repository");
    migrator.run_to(20_261_217_120_000, &pool).await?;
    create_projects(&pool, &["project-a", "project-b"]).await?;
    sqlx::query(
        "UPDATE search_index_locks SET index_sequence_position =
             CASE WHEN project = 'project-a' THEN 42 ELSE 0 END
             + CASE WHEN backend = 'postgres' THEN 1 ELSE 0 END
         WHERE tenant = $1",
    )
    .bind(TENANT)
    .execute(&pool)
    .await?;

    migrator.run(&pool).await?;

    let gone: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT to_regclass('search_index_locks')::text, to_regtype('search_index_backend')::text",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(gone, (None, None));

    create_projects(&pool, &["project-c"]).await?;
    type Cursor = (String, String, i64, Option<String>, bool, i64);
    let cursors: Vec<Cursor> = sqlx::query_as(
        "SELECT project, consumer, position, owner, lease_expires_at IS NULL, epoch
         FROM feed_cursors WHERE tenant = $1 ORDER BY project, consumer",
    )
    .bind(TENANT)
    .fetch_all(&pool)
    .await?;
    let expected: Vec<Cursor> = [
        ("project-a", "elasticsearch", 42),
        ("project-a", "postgres", 43),
        ("project-b", "elasticsearch", 0),
        ("project-b", "postgres", 1),
        ("project-c", "elasticsearch", 0),
        ("project-c", "postgres", 0),
    ]
    .into_iter()
    .map(|(project, consumer, position)| {
        (
            project.to_owned(),
            consumer.to_owned(),
            position,
            None,
            true,
            0,
        )
    })
    .collect();
    assert_eq!(cursors, expected);
    Ok(())
}

/// The project the tests of a project's own parameters index.
const PROJECT: &str = "project-a";

/// A `SearchParameter` of the project's own: a Patient's nicknames.
const NICKNAME: &str = r#"{"resourceType":"SearchParameter","id":"nickname","url":"http://example.org/SearchParameter/nickname","name":"nickname","status":"active","description":"A nickname","code":"nickname","base":["Patient"],"type":"string","expression":"Patient.name.where(use = 'nickname').given"}"#;

/// A Patient with id `id` that a search for the nickname `Bo` finds.
fn nicknamed(id: &str) -> String {
    format!(
        r#"{{"resourceType":"Patient","id":"{id}","name":[{{"use":"nickname","given":["Bo"]}}]}}"#
    )
}

/// A search engine as a process builds it for Postgres, with a copy of its
/// own of each project's parameters to search with.
fn pg_engine(pool: &PgPool) -> Arc<SearchEngineBackend> {
    Arc::new(SearchEngineBackend::Postgres(PgSearchEngine::new(
        Arc::new(ProjectParameterResolver::new(
            PgIndexSearch::new(pool.clone()),
            Arc::new(PGConnection::pool(pool.clone())),
        )),
        Arc::new(FPEngine::new()),
        pool.clone(),
    )))
}

/// One process that indexes into the PG search index, one chunk of
/// `batch_size` rows of the project a pass.
fn pg_worker(pool: &PgPool, owner: &str, batch_size: u64) -> Arc<Indexing<SearchEngineBackend>> {
    worker(pool, pg_engine(pool), owner, LEASE_DURATION, batch_size, 1)
}

/// The project, in a database that holds the repository's tables and the PG
/// search index's.
async fn project_with_a_search_index(pool: &PgPool) -> sqlx::Result<()> {
    let mut search = sqlx::migrate!("../migrations/sql/search");
    search.dangerous_set_table_name("_sqlx_search_migrations");
    search.run(pool).await?;
    create_projects(pool, &[PROJECT]).await
}

/// Writes `resource` to the project as a version of its own.
async fn write_resource(pool: &PgPool, method: &str, resource: &str) -> sqlx::Result<()> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    sqlx::query(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         VALUES ($1, $2, 'author', 'Membership', 'r4', $4::fhir_method,
             $3::jsonb || jsonb_build_object(
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z')))",
    )
    .bind(TENANT)
    .bind(PROJECT)
    .bind(resource)
    .bind(method)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// How many Patients a server's search for the nickname `Bo` finds.
async fn found_by_nickname(pool: &PgPool) -> usize {
    found_by(pool, "nickname=Bo&_count=100").await
}

/// How many Patients of the project a server's search by `query` finds.
async fn found_by(pool: &PgPool, query: &str) -> usize {
    patients_found_by(pool, query).await.len()
}

/// The Patients of the project a server's search by `query` finds.
async fn patients_found_by(pool: &PgPool, query: &str) -> Vec<haste_fhir_search::SearchEntry> {
    let fhir_version: SupportedFHIRVersions =
        sqlx::query_scalar("SELECT fhir_version FROM projects WHERE tenant = $1 AND id = $2")
            .bind(TENANT)
            .bind(PROJECT)
            .fetch_one(pool)
            .await
            .expect("the project is read");
    pg_engine(pool)
        .search(
            &fhir_version,
            &tenant(),
            &project_id(PROJECT),
            &SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type: AnyResourceType::Patient,
                parameters: ParsedParameters::try_from(query).expect("parses"),
            }),
            None,
        )
        .await
        .expect("the project has the parameter")
        .entries
}

/// Three processes index one project. Each has indexed it before one of
/// them indexes a new `SearchParameter`; the other two then index 40
/// Patients it matches, taking turns. A search by it finds all 40: each
/// was indexed with the parameter, whichever process indexed it. With
/// each process indexing from a copy of the parameters it kept for
/// minutes, the two that had not indexed the parameter left it out.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn three_workers_index_with_a_parameter_one_of_them_indexed(
    pool: PgPool,
) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;
    let workers = ["worker-a", "worker-b", "worker-c"].map(|owner| pg_worker(&pool, owner, 1000));

    for (n, worker) in workers.iter().enumerate() {
        write_resource(&pool, "create", &nicknamed(&format!("early-{n}"))).await?;
        assert_eq!(one_pass(worker).await, 1);
    }

    write_resource(&pool, "create", NICKNAME).await?;
    assert_eq!(one_pass(&workers[0]).await, 1);

    for batch in 0..10 {
        for n in 0..4 {
            write_resource(&pool, "create", &nicknamed(&format!("late-{batch}-{n}"))).await?;
        }
        assert_eq!(one_pass(&workers[1 + batch % 2]).await, 4);
    }

    // The three written before the parameter were indexed without it.
    assert_eq!(found_by_nickname(&pool).await, 40);
    Ok(())
}

/// The PG search index, remembering of each search a resolver makes of it
/// the `code` it asks for (`None`: every active parameter) and the rows it
/// may return.
#[derive(Clone)]
struct WatchedIndex {
    index: PgIndexSearch,
    searches: Arc<std::sync::Mutex<Vec<(Option<String>, Option<u64>)>>>,
}

impl IndexSearch for WatchedIndex {
    async fn search(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        request: &SearchRequest,
        options: &SearchOptions,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        let SearchRequest::Type(search) = request else {
            panic!("a resolver searches SearchParameter");
        };
        let code = search
            .parameters
            .parameters()
            .iter()
            .find_map(|parameter| match parameter {
                ParsedParameter::Resource(parameter) if parameter.name == "code" => {
                    Some(parameter.value.join(","))
                }
                _ => None,
            });
        self.searches
            .lock()
            .expect("not poisoned")
            .push((code, options.count_limit));
        self.index
            .search(release, tenant, project, request, options)
            .await
    }
}

/// A name the project does not define is looked up in the index alone,
/// every time: the copy of the project's parameters is read once. A
/// parameter indexed since is found by its name, and then held.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_name_the_project_does_not_define_costs_one_search_for_it(
    pool: PgPool,
) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;
    let worker = pg_worker(&pool, "worker-a", 1000);
    write_resource(&pool, "create", NICKNAME).await?;
    assert_eq!(one_pass(&worker).await, 1);

    let searches = Arc::new(std::sync::Mutex::new(Vec::new()));
    let resolver = ProjectParameterResolver::new(
        WatchedIndex {
            index: PgIndexSearch::new(pool.clone()),
            searches: searches.clone(),
        },
        Arc::new(PGConnection::pool(pool.clone())),
    );
    let (tenant, project) = (tenant(), project_id(PROJECT));
    let named = async |resource_type: AnyResourceType, code: &'static str| {
        resolver
            .by_name(
                FHIRRelease::R4,
                &tenant,
                &project,
                Some(&resource_type),
                code,
            )
            .await
            .expect("the index is searched")
            .is_some()
    };
    let made = || std::mem::take(&mut *searches.lock().expect("not poisoned"));
    let all = (None, Some(haste_fhir_search::MAX_COUNT));
    let one = |code: &str| (Some(code.to_string()), None);

    assert!(named(AnyResourceType::Patient, "nickname").await);
    assert_eq!(made(), [all]);

    for _ in 0..3 {
        assert!(!named(AnyResourceType::Patient, "unknown").await);
    }
    // A parameter of another type is not this type's, however often asked.
    assert!(!named(AnyResourceType::Observation, "nickname").await);
    assert!(!named(AnyResourceType::Observation, "nickname").await);
    assert_eq!(
        made(),
        [
            one("unknown"),
            one("unknown"),
            one("unknown"),
            one("nickname"),
            one("nickname")
        ]
    );

    let alias = NICKNAME.replace("nickname", "alias");
    write_resource(&pool, "create", &alias).await?;
    assert_eq!(one_pass(&worker).await, 1);
    assert!(named(AnyResourceType::Patient, "alias").await);
    assert!(named(AnyResourceType::Patient, "alias").await);
    assert!(named(AnyResourceType::Patient, "nickname").await);
    assert_eq!(made(), [one("alias")]);
    Ok(())
}

/// A process new to a project indexes a batch that holds a new
/// `SearchParameter` with it: the Patients written after it, and the one
/// written before it in the same batch.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_is_indexed_with_the_parameter_it_holds(pool: PgPool) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;

    write_resource(&pool, "create", &nicknamed("before")).await?;
    write_resource(&pool, "create", NICKNAME).await?;
    for n in 0..5 {
        write_resource(&pool, "create", &nicknamed(&format!("after-{n}"))).await?;
    }
    assert_eq!(one_pass(&pg_worker(&pool, "worker-a", 1000)).await, 7);

    assert_eq!(found_by_nickname(&pool).await, 6);
    Ok(())
}

/// A worker that indexes a project a few rows at a time takes a new
/// `SearchParameter` from the batch that holds it: the Patients of that
/// batch and of every later one are found by it, the ones it indexed
/// before are not.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_takes_a_parameter_from_the_batch_that_holds_it(pool: PgPool) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;
    let worker = pg_worker(&pool, "worker-a", 3);

    for n in 0..4 {
        write_resource(&pool, "create", &nicknamed(&format!("before-{n}"))).await?;
    }
    assert_eq!(one_pass(&worker).await, 3);

    write_resource(&pool, "create", NICKNAME).await?;
    for n in 0..5 {
        write_resource(&pool, "create", &nicknamed(&format!("after-{n}"))).await?;
    }
    // The fourth Patient, the parameter and one Patient after it.
    assert_eq!(one_pass(&worker).await, 3);
    assert_eq!(one_pass(&worker).await, 3);
    assert_eq!(one_pass(&worker).await, 1);
    assert_eq!(one_pass(&worker).await, 0);

    // `before-3` shares a batch with the parameter.
    assert_eq!(found_by_nickname(&pool).await, 6);
    Ok(())
}

/// A parameter one process indexed the delete of is no longer indexed
/// with by another: a Patient written after the delete has no value for
/// it, so once the parameter is created again a search by it finds only
/// the Patients written since.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_stops_indexing_with_a_parameter_another_indexed_the_delete_of(
    pool: PgPool,
) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;
    let workers = ["worker-a", "worker-b"].map(|owner| pg_worker(&pool, owner, 1000));

    write_resource(&pool, "create", NICKNAME).await?;
    write_resource(&pool, "create", &nicknamed("with")).await?;
    assert_eq!(one_pass(&workers[1]).await, 2);
    assert_eq!(found_by_nickname(&pool).await, 1);

    write_resource(&pool, "delete", NICKNAME).await?;
    assert_eq!(one_pass(&workers[0]).await, 1);
    write_resource(&pool, "create", &nicknamed("without")).await?;
    assert_eq!(one_pass(&workers[1]).await, 1);

    write_resource(&pool, "create", NICKNAME).await?;
    assert_eq!(one_pass(&workers[0]).await, 1);
    write_resource(&pool, "create", &nicknamed("again")).await?;
    assert_eq!(one_pass(&workers[1]).await, 1);

    assert_eq!(found_by_nickname(&pool).await, 2);
    Ok(())
}

/// The worker's settings as `haste-health worker` reads them: `haste.toml`,
/// then the environment over it, a variable `HASTE_<NAME>` being the setting
/// `<name>`. Both are handed in. The tests beside these read the process's
/// environment as they start (`DATABASE_URL`), so no test changes it.
fn settings(file: &str, environment: &[(&str, &str)]) -> Result<WorkerEnvironment, figment::Error> {
    use figment::providers::{Format as _, Serialized, Toml};
    environment
        .iter()
        .fold(
            figment::Figment::new().merge(Toml::string(file)),
            |settings, (name, value)| {
                let name = name.strip_prefix("HASTE_").expect("a setting's variable");
                // As figment reads a variable's value.
                let value: figment::value::Value = value.parse().expect("any text is a value");
                settings.merge(Serialized::default(&name.to_lowercase(), value))
            },
        )
        .extract()
}

/// How many projects a pass claims is read under its name and under the one
/// it had before, from the file and from the environment.
#[test]
fn project_concurrency_is_read_under_either_name() {
    let read = |file: &str, environment: &[(&str, &str)]| {
        settings(file, environment)
            .expect("settings")
            .project_concurrency
    };
    assert_eq!(read("", &[]), Some(10));

    for name in ["project_concurrency", "tenant_concurrency"] {
        assert_eq!(read(&format!("{name} = 4"), &[]), Some(4), "{name}");
    }
    for name in ["HASTE_PROJECT_CONCURRENCY", "HASTE_TENANT_CONCURRENCY"] {
        assert_eq!(read("", &[(name, "6")]), Some(6), "{name}");
    }
}

/// Both names at once say two things about one setting, so the worker does
/// not start.
#[test]
fn project_concurrency_under_both_names_is_refused() {
    let error = settings(
        "project_concurrency = 4",
        &[("HASTE_TENANT_CONCURRENCY", "6")],
    )
    .err()
    .expect("refused")
    .to_string();
    assert!(
        error.contains("duplicate field `project_concurrency`"),
        "{error}"
    );
}

/// A search engine whose writes reach the index late: `index` stops before
/// it writes, once it has notified `reached`, until `resume` is notified.
struct Late<Engine> {
    engine: Arc<Engine>,
    pause: Pause,
}

impl<Engine: SearchEngine> SearchEngine for Late<Engine> {
    async fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        self.engine
            .search(fhir_version, tenant, project, search_request, options)
            .await
    }

    async fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        self.engine
            .check_filter(fhir_version, tenant, project, resource_type, filter)
            .await
    }

    async fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        self.pause.reached.notify_one();
        self.pause.resume.notified().await;
        self.engine
            .index(fhir_version, resources, own_parameters)
            .await
    }

    async fn forget_deletes(&self, remembered_for: Duration) -> Result<u64, OperationOutcomeError> {
        self.engine.forget_deletes(remembered_for).await
    }

    async fn migrate(
        &self,
        fhir_version: &SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        self.engine.migrate(fhir_version).await
    }
}

/// A worker's write reaches the search index after its lease has lapsed
/// and the worker that took the project over has indexed further: the
/// delete of the Patient the late write holds a version of. The index
/// remembers the delete and does not write the older version, so the
/// Patient is not brought back; the late worker finds its lease gone when it
/// acknowledges, so the cursor stays where the second worker left it and
/// nothing is parked.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_write_that_lands_after_its_resources_delete_was_indexed_is_not_written(
    pool: PgPool,
) -> sqlx::Result<()> {
    const PATIENT: &str = r#"{"resourceType":"Patient","id":"gone","name":[{"family":"Late"}]}"#;
    project_with_a_search_index(&pool).await?;
    let late = Arc::new(Late {
        engine: pg_engine(&pool),
        pause: Pause::default(),
    });
    let slow = worker(&pool, late.clone(), "worker-a", LEASE_DURATION, 1000, 10);

    write_resource(&pool, "create", PATIENT).await?;
    let batch = {
        let slow = slow.clone();
        tokio::spawn(async move { one_pass(&slow).await })
    };
    late.pause.reached.notified().await;

    lapse(&pool).await?;
    write_resource(&pool, "delete", PATIENT).await?;
    assert_eq!(one_pass(&pg_worker(&pool, "worker-b", 1000)).await, 2);
    assert_eq!(found_by(&pool, "family=Late").await, 0);
    let position = cursor(&pool, PROJECT).await?;

    late.pause.resume.notify_one();
    assert_eq!(batch.await.expect("the pass finished"), 0);

    assert_eq!(found_by(&pool, "family=Late").await, 0);
    assert_eq!(cursor(&pool, PROJECT).await?, position);
    assert_eq!(parked(&pool).await?, 0);
    Ok(())
}

/// Writes a version of Patient `id` that does not decode: its `name` is not
/// a list. Returns its sequence.
async fn write_undecodable(pool: &PgPool, project: &str, id: &str) -> sqlx::Result<i64> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let sequence = sqlx::query_scalar(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         VALUES ($1, $2, 'author', 'Membership', 'r4', 'update'::fhir_method,
             jsonb_build_object(
                 'resourceType', 'Patient',
                 'id', $3::text,
                 'name', 'not a list of names',
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z')))
         RETURNING sequence",
    )
    .bind(TENANT)
    .bind(project)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(sequence)
}

/// The rows parked, in the order they were written, as
/// `(sequence, resource type, method)`.
async fn parked_rows(pool: &PgPool) -> sqlx::Result<Vec<(i64, String, String)>> {
    sqlx::query_as(
        "SELECT r.sequence, f.resource_type, f.fhir_method::text
         FROM failed_search_indexing f
         JOIN resources r USING (tenant, project, version_id)
         WHERE f.error_message LIKE 'The row could not be decoded: %'
         ORDER BY r.sequence",
    )
    .fetch_all(pool)
    .await
}

/// A project holds a row whose body is not a resource of its type and one
/// whose type no release has. Both are parked, the rows around them are
/// indexed and the cursor moves to the batch's last row. Before, such a row
/// failed the read of every batch that held it, and its project was never
/// indexed past it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_row_that_does_not_decode_is_parked_and_the_project_indexed_past_it(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let before = write(&pool, "project-a", "Patient", "before", "create").await?;
    let body = write_undecodable(&pool, "project-a", "body").await?;
    let unknown = write(&pool, "project-a", "NoSuchType", "type", "create").await?;
    let after = write(&pool, "project-a", "Patient", "after", "create").await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 1000, 10);

    assert_eq!(one_pass(&a).await, 4);

    assert_eq!(engine.sequences(), [before, after]);
    assert_eq!(cursor(&pool, "project-a").await?, after);
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(
        parked_rows(&pool).await?,
        [
            (body, "Patient".to_owned(), "update".to_owned()),
            (unknown, "NoSuchType".to_owned(), "create".to_owned()),
        ]
    );
    assert_eq!(parked(&pool).await?, 2);

    // What is recorded of the row holds no part of its body.
    let reasons: Vec<String> =
        sqlx::query_scalar("SELECT error_message FROM failed_search_indexing")
            .fetch_all(&pool)
            .await?;
    assert!(
        reasons.iter().all(|reason| !reason.contains("names")),
        "{reasons:?}"
    );
    assert_eq!(one_pass(&a).await, 0);
    Ok(())
}

/// A chunk that ends in a row that does not decode moves the cursor to that
/// row, and a chunk of nothing but such rows is acknowledged though the
/// search engine is given no row of it. The worker has one run slot, so a
/// pass is one chunk.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_of_rows_that_do_not_decode_is_acknowledged(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let first = write(&pool, "project-a", "Patient", "first", "create").await?;
    let mut undecodable = Vec::new();
    for id in ["one", "two", "three"] {
        undecodable.push(write_undecodable(&pool, "project-a", id).await?);
    }
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 1);

    assert_eq!(one_pass(&a).await, 2);
    assert_eq!(cursor(&pool, "project-a").await?, undecodable[0]);
    assert_eq!(one_pass(&a).await, 2);
    assert_eq!(cursor(&pool, "project-a").await?, undecodable[2]);

    assert_eq!(engine.sequences(), [first]);
    let parked: Vec<i64> = parked_rows(&pool)
        .await?
        .into_iter()
        .map(|(sequence, ..)| sequence)
        .collect();
    assert_eq!(parked, undecodable);
    assert_eq!(one_pass(&a).await, 0);
    Ok(())
}

/// The rows `engine` received of `project`, in the order received.
fn received_of(engine: &RecordingEngine, project: &str) -> Vec<i64> {
    engine
        .received()
        .iter()
        .filter(|row| row.project == project)
        .map(|row| row.sequence)
        .collect()
}

/// A project is indexed to its end while a write of another project the
/// worker holds is still in flight: how fast it is indexed does not depend
/// on the other. Before, a pass read one batch of each project it claimed
/// and waited for every one of them before it read the next.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_project_is_indexed_to_its_end_while_anothers_write_is_in_flight(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a", "project-b"]).await?;
    let held = write(&pool, "project-b", "Patient", "held", "create").await?;
    let rows = write_patients(&pool, "project-a", 7).await?;
    let engine = Arc::new(RecordingEngine::paused_on(|row| {
        row.project.as_ref() == "project-b"
    }));
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 10);
    let pass = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    engine.pause().reached.notified().await;

    // Four chunks of project-a, read one after another.
    cursor_reaches(&pool, "project-a", rows[6]).await?;
    assert_eq!(received_of(&engine, "project-a"), rows);
    assert_eq!(cursor(&pool, "project-b").await?, 0);
    assert_eq!(
        owner(&pool, "project-b").await?.as_deref(),
        Some("worker-a")
    );

    engine.pause().resume.notify_one();
    assert_eq!(pass.await.expect("the pass finished"), 8);
    assert_eq!(cursor(&pool, "project-b").await?, held);
    assert_eq!(owner(&pool, "project-b").await?, None);
    Ok(())
}

/// A run's lanes write at the same time, never more of them at once than
/// the worker's writes allow, and a lane writes one batch at a time: every
/// row reaches the engine once, and every version of a resource in the
/// order written.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn lanes_write_at_once_and_each_resource_in_order(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;

    // Four lanes with writes to spare, then four lanes that share one write.
    for (writes, at_once) in [(16, 2..=4), (1, 1..=1)] {
        let before = all_rows(&pool).await?.len();
        write_rows(&pool, &["project-a"], 0..120).await?;
        let written = all_rows(&pool).await?.split_off(before);

        let engine = Arc::new(RecordingEngine::default());
        let a = worker_with(
            &pool,
            engine.clone(),
            holder("worker-a", LEASE_DURATION),
            Limits {
                lanes: 4,
                writes,
                ..limits(8, 10)
            },
        );
        assert_eq!(one_pass(&a).await, 120);
        assert_eq!(
            cursor(&pool, "project-a").await?,
            written.last().expect("rows").sequence
        );

        let received = engine.received();
        let mut once = received.clone();
        once.sort_by_key(|row| row.sequence);
        assert_eq!(once, written, "every row exactly once");
        let mut last_of: HashMap<&str, i64> = HashMap::new();
        for row in &received {
            if let Some(last) = last_of.insert(&row.id, row.sequence) {
                assert!(last < row.sequence, "{row:?} after sequence {last}");
            }
        }
        let most = engine.most_writing.load(Ordering::SeqCst);
        assert!(at_once.contains(&most), "{most} writes at once of {writes}");
    }
    Ok(())
}

/// The cursor moves to a chunk's last row only once every row of that chunk
/// and of the chunks before it is written. While the first row's write is
/// held, the other lane writes every later row and the cursor stays where
/// it was; a worker that took the project over then would read them all
/// again.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_cursor_stays_below_a_row_not_yet_written(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let slow_lane = run::lane_of("Patient", "slow", 2);
    let others: Vec<String> = (0..)
        .map(|n| format!("p{n}"))
        .filter(|id| run::lane_of("Patient", id, 2) != slow_lane)
        .take(5)
        .collect();
    write(&pool, "project-a", "Patient", "slow", "create").await?;
    let mut rows = Vec::new();
    for id in &others {
        rows.push(write(&pool, "project-a", "Patient", id, "create").await?);
    }

    let engine = Arc::new(RecordingEngine::paused_on(|row| row.id.as_ref() == "slow"));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 2,
            ..limits(2, 10)
        },
    );
    let pass = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    engine.pause().reached.notified().await;

    let deadline = Instant::now() + Duration::from_secs(20);
    while engine.sequences() != rows {
        assert!(Instant::now() < deadline, "{:?}", engine.sequences());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // Time for a cursor that was going to move to have moved.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(cursor(&pool, "project-a").await?, 0);

    engine.pause().resume.notify_one();
    assert_eq!(pass.await.expect("the pass finished"), 6);
    assert_eq!(cursor(&pool, "project-a").await?, rows[4]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    Ok(())
}

/// A chunk of few rows is one write, whatever lanes its rows are of, and a
/// larger chunk is a write for each lane.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_small_chunk_is_written_whole_by_one_lane(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 4,
            small_chunk_rows: 6,
            ..limits(100, 10)
        },
    );

    let small = write_patients(&pool, "project-a", 6).await?;
    assert_eq!(one_pass(&a).await, 6);
    assert_eq!(engine.batches(), [6]);
    assert_eq!(engine.sequences(), small);

    let mut larger = Vec::new();
    for n in 0..40 {
        larger.push(write(&pool, "project-a", "Patient", &format!("q{n}"), "create").await?);
    }
    assert_eq!(one_pass(&a).await, 40);
    let writes = engine.batches().split_off(1);
    assert!(writes.len() > 1, "{writes:?}");
    assert_eq!(writes.iter().sum::<usize>(), 40);
    let mut received = engine.sequences().split_off(6);
    received.sort_unstable();
    assert_eq!(received, larger);
    Ok(())
}

/// The rows that follow a small chunk go to their own lanes only once the
/// small chunk is written: while its write is held none of them reaches the
/// search index, so a later version of a resource of the small chunk is not
/// written before it by another lane.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn rows_go_to_their_lanes_once_the_small_chunk_before_them_is_written(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let first = write(&pool, "project-a", "Patient", "held", "create").await?;

    let engine = Arc::new(RecordingEngine::paused_on(|row| row.id.as_ref() == "held"));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 2,
            small_chunk_rows: 1,
            linger: Duration::from_secs(60),
            ..limits(100, 2)
        },
    );
    let mut runs = JoinSet::new();
    start_runs(&a, &mut runs).await.expect("a claim");
    engine.pause().reached.notified().await;

    // A larger chunk, with rows of both lanes and the held resource's next
    // version.
    let second = write(&pool, "project-a", "Patient", "held", "update").await?;
    let others = write_patients(&pool, "project-a", 8).await?;
    let lanes: std::collections::HashSet<usize> = (0..8)
        .map(|n| run::lane_of("Patient", &format!("p{n}"), 2))
        .collect();
    assert_eq!(lanes.len(), 2, "the rows are of both lanes");
    a.publish(watermark(&pool).await);
    // Time for a row that was going to be written to have been.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(engine.sequences(), Vec::<i64>::new());
    assert_eq!(engine.writing.load(Ordering::SeqCst), 1);

    // The small chunk's write, then the write that holds the next version.
    engine.pause().resume.notify_one();
    engine.pause().reached.notified().await;
    engine.pause().resume.notify_one();
    cursor_reaches(&pool, "project-a", others[7]).await?;

    let mut received = engine.sequences();
    assert_eq!(received[0], first);
    received.sort_unstable();
    assert_eq!(received, [&[first, second][..], &others[..]].concat());
    Ok(())
}

/// The wait between two claims of a worker with no slot left ends when every
/// run has ended, and otherwise at its deadline with the runs still going.
#[tokio::test]
async fn the_wait_for_runs_ends_with_the_last_run_or_at_its_deadline() {
    let mut runs = JoinSet::new();
    runs.spawn(async { Ended::default() });
    runs.spawn(async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        Ended::default()
    });
    let long = tokio::time::Instant::now() + Duration::from_secs(60);
    tokio::time::timeout(Duration::from_secs(20), gather(&mut runs, long))
        .await
        .expect("it returned once both had ended");
    assert!(runs.is_empty());

    runs.spawn(std::future::pending());
    let started = tokio::time::Instant::now();
    gather(&mut runs, started + Duration::from_millis(50)).await;
    assert!(started.elapsed() >= Duration::from_millis(50));
    assert_eq!(runs.len(), 1);
}

/// A run that has caught up keeps its lease for a while if its claim left a
/// run slot free, and indexes the next write to its project without a
/// claim. Once every slot is taken it gives the lease back, and the next
/// claim takes a project that was waiting for the slot.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_run_that_caught_up_waits_for_rows_until_its_slot_is_wanted(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a", "project-b", "project-c"]).await?;
    let first = write(&pool, "project-a", "Patient", "first", "create").await?;
    let engine = Arc::new(RecordingEngine::paused_on(|row| {
        row.project.as_ref() == "project-b"
    }));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            linger: Duration::from_secs(60),
            ..limits(10, 2)
        },
    );
    let mut runs = JoinSet::new();
    let started = start_runs(&a, &mut runs).await.expect("a claim");
    assert_eq!((started.runs, started.slot_may_be_wanted), (1, false));
    cursor_reaches(&pool, "project-a", first).await?;
    let claimed = epoch(&pool, "project-a").await?;

    let second = write(&pool, "project-a", "Patient", "second", "create").await?;
    a.publish(watermark(&pool).await);
    cursor_reaches(&pool, "project-a", second).await?;
    assert_eq!(epoch(&pool, "project-a").await?, claimed, "claimed again");
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-a")
    );

    // The other slot goes to a project whose write does not return: the
    // claim that takes it ends the run that is waiting for rows.
    let held = write(&pool, "project-b", "Patient", "held", "create").await?;
    let started = start_runs(&a, &mut runs).await.expect("a claim");
    assert_eq!((started.runs, started.slot_may_be_wanted), (1, true));
    engine.pause().reached.notified().await;
    let ended = tokio::time::timeout(Duration::from_secs(20), runs.join_next());
    let ended = ended.await.expect("the run ended").expect("a run");
    assert_eq!(rows_acknowledged(ended), 2);
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(
        owner(&pool, "project-b").await?.as_deref(),
        Some("worker-a")
    );

    let waiting = write(&pool, "project-c", "Patient", "waiting", "create").await?;
    let started = start_runs(&a, &mut runs).await.expect("a claim");
    assert_eq!((started.runs, started.slot_may_be_wanted), (1, true));
    cursor_reaches(&pool, "project-c", waiting).await?;

    engine.pause().resume.notify_one();
    cursor_reaches(&pool, "project-b", held).await?;
    assert_eq!(engine.sequences(), [first, second, waiting, held]);
    Ok(())
}

/// With every run slot taken, a run gives its lease back once it has had
/// its turn, and the claim that follows takes the cursor claimed longest
/// ago: two projects that both have rows take turns at one slot, and
/// neither is kept waiting until the other is indexed to its end.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn projects_take_turns_at_a_run_slot(pool: PgPool) -> sqlx::Result<()> {
    let projects = ["project-a", "project-b"];
    create_projects(&pool, &projects).await?;
    let mut last = Vec::new();
    for project in projects {
        last.push(write_patients(&pool, project, 4).await?[3]);
    }
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 1);

    let mut turns = Vec::new();
    for _ in 0..4 {
        assert_eq!(one_pass(&a).await, 2);
        turns.push(engine.received().last().expect("a row").project.clone());
    }
    assert_ne!(turns[0], turns[1], "{turns:?}");
    assert_eq!(turns[..2], turns[2..], "{turns:?}");
    for (project, last) in projects.into_iter().zip(last) {
        assert_eq!(cursor(&pool, project).await?, last);
    }
    assert_eq!(one_pass(&a).await, 0);
    Ok(())
}

/// A run reads no further while it holds more than half its share of the
/// worker's bytes in flight. With room for one row, each row is read once
/// the cursor has moved past the one before it, and written alone. With
/// room to spare the same rows are read at once, and queue for one write.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_run_reads_no_further_than_its_bytes_in_flight(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;

    for bytes_in_flight in [1, u64::MAX] {
        let rows = write_patients(&pool, "project-a", 6).await?;
        let engine = Arc::new(RecordingEngine::default());
        let a = worker_with(
            &pool,
            engine.clone(),
            holder("worker-a", LEASE_DURATION),
            Limits {
                bytes_in_flight,
                ..limits(10, 10)
            },
        );
        assert_eq!(one_pass(&a).await, 6);
        assert_eq!(engine.sequences(), rows);
        assert_eq!(cursor(&pool, "project-a").await?, rows[5]);

        let batches = engine.batches();
        if bytes_in_flight == 1 {
            assert_eq!(batches, [1; 6]);
        } else {
            assert!(batches.len() < 6, "{batches:?}");
        }
    }
    Ok(())
}

/// A worker claims a project when it is written to, indexes what is written
/// to it after that from the watermark it reads at every poll, and has its
/// runs give their leases back when it is told to stop.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_that_stops_gives_its_leases_back(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            linger: Duration::from_secs(60),
            ..limits(10, 10)
        },
    );
    let running = Arc::new(Mutex::new(true));
    let worker = {
        let (a, running) = (a.clone(), running.clone());
        tokio::spawn(async move { start_runs_while(&a, &running, Duration::from_millis(10)).await })
    };

    let first = write(&pool, "project-a", "Patient", "first", "create").await?;
    cursor_reaches(&pool, "project-a", first).await?;
    let claimed = epoch(&pool, "project-a").await?;
    let second = write(&pool, "project-a", "Patient", "second", "create").await?;
    cursor_reaches(&pool, "project-a", second).await?;
    assert_eq!(epoch(&pool, "project-a").await?, claimed, "claimed again");
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-a")
    );

    *running.lock().await = false;
    tokio::time::timeout(Duration::from_secs(20), worker)
        .await
        .expect("the worker stops")
        .expect("the worker finished");
    assert_eq!(owner(&pool, "project-a").await?, None);
    assert_eq!(cursor(&pool, "project-a").await?, second);
    assert_eq!(engine.sequences(), [first, second]);
    assert!(a.held_leases.held().is_empty());
    Ok(())
}

/// A worker writes to the Postgres search index on all of its pool's
/// connections but one unless it is told how many writes to make at once,
/// and no setting is less than one.
#[test]
fn the_limits_come_from_the_settings() {
    let defaults = WorkerEnvironment::default().limits();
    assert_eq!(
        (defaults.batch_size, defaults.runs, defaults.lanes),
        (1000, 10, 8)
    );
    assert_eq!(defaults.small_chunk_rows, 125);
    assert_eq!(defaults.writes, 19);
    assert_eq!(defaults.bytes_in_flight, 64 * 1024 * 1024);
    // No run splits a project unless it is told how far behind one is.
    assert_eq!(defaults.split_lag_rows, None);
    assert_eq!(defaults.quiet_before_merge, Duration::from_mins(5));

    let elasticsearch = WorkerEnvironment {
        search: SearchConfig::Elasticsearch(ElasticsearchConfig::default()),
        ..WorkerEnvironment::default()
    };
    assert_eq!(elasticsearch.limits().writes, 16);

    let set = WorkerEnvironment {
        max_concurrent_limit: Some(0),
        project_concurrency: Some(0),
        lanes_per_run: Some(0),
        write_concurrency: Some(3),
        max_bytes_in_flight: Some(0),
        split_lag_rows: Some(0),
        ..WorkerEnvironment::default()
    }
    .limits();
    assert_eq!(set.split_lag_rows, Some(1));
    assert_eq!((set.batch_size, set.runs, set.lanes), (1, 1, 1));
    assert_eq!(set.small_chunk_rows, 1);
    assert_eq!((set.writes, set.bytes_in_flight), (3, 1));
}

/// The settings of a run are read from the file and from the environment.
#[test]
fn the_settings_of_a_run_are_read() {
    let file = "lanes_per_run = 2\nwrite_concurrency = 5\nmax_bytes_in_flight = 1048576\n\
                extract_threads = 3\nsplit_lag_rows = 50000";
    let read = settings(file, &[]).expect("settings");
    assert_eq!(read.extract_threads, Some(3));
    let limits = read.limits();
    assert_eq!(limits.split_lag_rows, Some(50_000));
    assert_eq!(
        (limits.lanes, limits.writes, limits.bytes_in_flight),
        (2, 5, 1_048_576)
    );

    let environment = [
        ("HASTE_LANES_PER_RUN", "12"),
        ("HASTE_WRITE_CONCURRENCY", "7"),
        ("HASTE_MAX_BYTES_IN_FLIGHT", "4096"),
        ("HASTE_EXTRACT_THREADS", "6"),
        ("HASTE_SPLIT_LAG_ROWS", "200000"),
    ];
    let read = settings(file, &environment).expect("settings");
    assert_eq!(read.extract_threads, Some(6));
    let limits = read.limits();
    assert_eq!(limits.split_lag_rows, Some(200_000));
    assert_eq!(
        (limits.lanes, limits.writes, limits.bytes_in_flight),
        (12, 7, 4096)
    );
}

/// Waits for one of `runs` to end, for as long as a test may take, and
/// returns the rows it acknowledged.
async fn a_run_ends(runs: &mut JoinSet<Ended>) -> usize {
    let ended = tokio::time::timeout(Duration::from_secs(20), runs.join_next())
        .await
        .expect("the run ended")
        .expect("a run");
    rows_acknowledged(ended)
}

/// What a run that a write stopped leaves of `project`: the cursor at
/// `position`, below the rows not written, and the lease kept until it
/// lapses, which the worker no longer renews. Its slot is free.
async fn assert_stopped_where_it_stood<Engine>(
    pool: &PgPool,
    worker: &Indexing<Engine>,
    project: &str,
    position: i64,
) -> sqlx::Result<()> {
    assert_eq!(cursor(pool, project).await?, position);
    assert_eq!(
        owner(pool, project).await?.as_deref(),
        Some(worker.holder.owner.as_str())
    );
    assert!(worker.held_leases.held().is_empty());
    assert_eq!(worker.slots.available_permits(), worker.limits.runs);
    Ok(())
}

/// A run ends when a write fails, or its lane panics, while the reader
/// waits for the cursor to move past a small chunk before it sends a larger
/// one to its lanes. The cursor stays below the rows not written, and the
/// next run writes them. A lane that panicked there used to leave the
/// reader waiting: the run kept its lease and its slot for as long as the
/// worker ran.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_run_ends_when_a_write_goes_wrong_while_its_reader_waits_for_a_small_chunk(
    pool: PgPool,
) -> sqlx::Result<()> {
    for (project, how) in [("project-a", Wrong::Fails), ("project-b", Wrong::Panics)] {
        create_projects(&pool, &[project]).await?;
        let held = write(&pool, project, "Patient", "held", "create").await?;
        let engine = Arc::new(RecordingEngine::paused_on(|row| row.id.as_ref() == "held"));
        let a = worker_with(
            &pool,
            engine.clone(),
            holder("worker-a", LEASE_DURATION),
            Limits {
                lanes: 2,
                small_chunk_rows: 1,
                linger: Duration::from_secs(60),
                ..limits(100, 2)
            },
        );
        let mut runs = JoinSet::new();
        start_runs(&a, &mut runs).await.expect("a claim");
        engine.pause().reached.notified().await;

        // A larger chunk: the reader reads it and waits.
        let others = write_patients(&pool, project, 8).await?;
        a.publish(watermark(&pool).await);
        tokio::time::sleep(Duration::from_millis(200)).await;

        engine.goes_wrong(how);
        engine.pause().resume.notify_one();
        assert_eq!(a_run_ends(&mut runs).await, 0, "{how:?}");
        assert_stopped_where_it_stood(&pool, &a, project, 0).await?;
        assert!(engine.received().is_empty(), "{how:?}");

        lapse(&pool).await?;
        let b = worker(
            &pool,
            Arc::new(engine.sharing()),
            "worker-b",
            LEASE_DURATION,
            100,
            2,
        );
        assert_eq!(one_pass(&b).await, 9, "{how:?}");
        assert_eq!(engine.sequences(), [&[held][..], &others[..]].concat());
        assert_eq!(cursor(&pool, project).await?, others[7]);
    }
    Ok(())
}

/// The same while the reader waits for room among the worker's bytes in
/// flight.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_run_ends_when_a_write_goes_wrong_while_its_reader_waits_for_room(
    pool: PgPool,
) -> sqlx::Result<()> {
    for (project, how) in [("project-a", Wrong::Fails), ("project-b", Wrong::Panics)] {
        create_projects(&pool, &[project]).await?;
        let rows = write_patients(&pool, project, 6).await?;
        let engine = Arc::new(RecordingEngine::default());
        let a = worker_with(
            &pool,
            engine.clone(),
            holder("worker-a", LEASE_DURATION),
            Limits {
                bytes_in_flight: 1,
                ..limits(10, 10)
            },
        );

        engine.goes_wrong(how);
        let mut runs = JoinSet::new();
        start_runs(&a, &mut runs).await.expect("a claim");
        assert_eq!(a_run_ends(&mut runs).await, 0, "{how:?}");
        assert_stopped_where_it_stood(&pool, &a, project, 0).await?;
        assert!(engine.received().is_empty(), "{how:?}");

        lapse(&pool).await?;
        assert_eq!(one_pass(&a).await, 6, "{how:?}");
        assert_eq!(engine.sequences(), rows);
        assert_eq!(cursor(&pool, project).await?, rows[5]);
        assert_eq!(owner(&pool, project).await?, None);
    }
    Ok(())
}

/// A lane that panics ends its run whatever the run's other tasks are
/// waiting for: here the other lane, in a write that does not return, and
/// the reader, with a share for that lane, whose queue is full. That write
/// is dropped with the run, and its permit is free.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_lane_that_panics_ends_a_run_whose_other_tasks_are_waiting(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let ids = |resource_type: &'static str, lane: usize| {
        (0..)
            .map(|n| format!("p{n}"))
            .filter(move |id| run::lane_of(resource_type, id, 2) == lane)
    };
    // A Practitioner of each lane, whose writes stop, then Patients of the
    // second lane.
    for lane in 0..2 {
        let id = ids("Practitioner", lane).next().expect("an id");
        write(&pool, "project-a", "Practitioner", &id, "create").await?;
    }
    for id in ids("Patient", 1).take(4) {
        write(&pool, "project-a", "Patient", &id, "create").await?;
    }
    let engine = Arc::new(RecordingEngine::paused_on(|row| {
        row.resource_type.as_ref() == "Practitioner"
    }));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 2,
            ..limits(1, 10)
        },
    );
    let mut runs = JoinSet::new();
    start_runs(&a, &mut runs).await.expect("a claim");

    // Both lanes are writing. The second lane's queue then fills, and the
    // reader waits with its next share.
    let deadline = Instant::now() + Duration::from_secs(20);
    while engine.writing.load(Ordering::SeqCst) < 2 {
        assert!(Instant::now() < deadline, "the lanes are not both writing");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;

    // One write goes on, and panics. The other never does.
    engine.goes_wrong(Wrong::Panics);
    engine.pause().resume.notify_one();
    assert_eq!(a_run_ends(&mut runs).await, 0);
    assert_stopped_where_it_stood(&pool, &a, "project-a", 0).await?;
    assert!(engine.received().is_empty());
    holds_nothing(&a).await;
    assert_eq!(engine.writing.load(Ordering::SeqCst), 0);
    Ok(())
}

/// A lane that panics ends its run at once when the reader has caught up
/// and is waiting for rows, not when that wait is over.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_lane_that_panics_ends_a_run_that_is_waiting_for_rows(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    write_patients(&pool, "project-a", 3).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            linger: Duration::from_secs(60),
            ..limits(10, 10)
        },
    );

    engine.goes_wrong(Wrong::Panics);
    let mut runs = JoinSet::new();
    start_runs(&a, &mut runs).await.expect("a claim");
    assert_eq!(a_run_ends(&mut runs).await, 0);
    assert_stopped_where_it_stood(&pool, &a, "project-a", 0).await
}

/// A lane that cannot write says so before it stops, as one whose write
/// failed does: the run ends, though its reader waits for the cursor to
/// move past the rows that lane holds.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_lane_that_cannot_write_ends_its_run(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    write_patients(&pool, "project-a", 6).await?;
    let a = worker_with(
        &pool,
        Arc::new(RecordingEngine::default()),
        holder("worker-a", LEASE_DURATION),
        Limits {
            bytes_in_flight: 1,
            ..limits(10, 10)
        },
    );
    a.write_permits.close();

    let mut runs = JoinSet::new();
    start_runs(&a, &mut runs).await.expect("a claim");
    assert_eq!(a_run_ends(&mut runs).await, 0);
    assert_stopped_where_it_stood(&pool, &a, "project-a", 0).await
}

/// A worker goes on after a lane of one of its runs panics. The write
/// permit that lane held, the only one here, is free for the worker's other
/// project; the project is indexed once its lease has lapsed; and the
/// worker stops when it is told to.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_indexes_on_after_a_lane_panics(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a", "project-b"]).await?;
    let engine = Arc::new(RecordingEngine::default());
    engine.goes_wrong(Wrong::Panics);
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", Duration::from_millis(300)),
        Limits {
            writes: 1,
            bytes_in_flight: 1,
            ..limits(10, 2)
        },
    );
    let running = Arc::new(Mutex::new(true));
    let working = tokio::spawn(work(a.clone(), running.clone(), Duration::from_millis(10)));

    let first = write_patients(&pool, "project-a", 3).await?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while engine.panic_write.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "no write has panicked");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let other = write_patients(&pool, "project-b", 3).await?;
    cursor_reaches(&pool, "project-b", other[2]).await?;
    cursor_reaches(&pool, "project-a", first[2]).await?;

    *running.lock().await = false;
    tokio::time::timeout(Duration::from_secs(20), working)
        .await
        .expect("the worker stops")
        .expect("the worker finished");
    let mut received = engine.sequences();
    received.sort_unstable();
    received.dedup();
    assert_eq!(received, [first, other].concat());
    holds_nothing(&a).await;
    Ok(())
}

/// A chunk with no row to write, here of rows that do not decode, is passed
/// without a lane. The larger chunk after it, which waits for the cursor to
/// move past it before its rows go to their lanes, is not left waiting.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn rows_go_to_their_lanes_after_a_chunk_that_no_lane_writes(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    for n in 0..3 {
        write_undecodable(&pool, "project-a", &format!("bad{n}")).await?;
    }
    let rows = write_patients(&pool, "project-a", 6).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 3,
            small_chunk_rows: 2,
            ..limits(3, 10)
        },
    );

    let acknowledged = tokio::time::timeout(Duration::from_secs(20), one_pass(&a));
    assert_eq!(acknowledged.await.expect("the run ended"), 9);
    let mut received = engine.sequences();
    received.sort_unstable();
    assert_eq!(received, rows);
    assert_eq!(parked(&pool).await?, 3);
    assert_eq!(cursor(&pool, "project-a").await?, rows[5]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    Ok(())
}

/// Small chunks that follow each other all go to the first lane, in the
/// order read, however many queue behind a write that is slow: the reader
/// waits with the next for room in that lane's queue.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn small_chunks_queue_for_the_first_lane_in_order(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let held = write(&pool, "project-a", "Patient", "held", "create").await?;
    let rows = write_patients(&pool, "project-a", 8).await?;
    let engine = Arc::new(RecordingEngine::paused_on(|row| row.id.as_ref() == "held"));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 2,
            small_chunk_rows: 1,
            ..limits(1, 10)
        },
    );
    let pass = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    engine.pause().reached.notified().await;
    // Time for a row that was going to be written to have been.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(engine.sequences(), Vec::<i64>::new());
    assert_eq!(engine.writing.load(Ordering::SeqCst), 1);

    engine.pause().resume.notify_one();
    let acknowledged = tokio::time::timeout(Duration::from_secs(20), pass);
    let acknowledged = acknowledged.await.expect("the run ended");
    assert_eq!(acknowledged.expect("the pass finished"), 9);
    assert_eq!(engine.sequences(), [&[held][..], &rows[..]].concat());
    assert_eq!(engine.batches(), [1; 9]);
    assert_eq!(cursor(&pool, "project-a").await?, rows[7]);
    Ok(())
}

/// Waits, for as long as a test may take, until `runs` of the worker's runs
/// are reading.
async fn reading_reaches<Engine>(worker: &Indexing<Engine>, runs: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while worker.reading.load(Ordering::SeqCst) != runs {
        assert!(Instant::now() < deadline, "{runs} run(s) are not reading");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// A worker told to stop while a run's reader waits for a small chunk's
/// write stops once that write returns. The rows the reader had read by
/// then are written and acknowledged, and the lease is given back.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_stops_once_the_write_its_reader_waits_for_returns(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let engine = Arc::new(RecordingEngine::paused_on(|row| row.id.as_ref() == "held"));
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 2,
            small_chunk_rows: 1,
            linger: Duration::from_secs(60),
            ..limits(100, 2)
        },
    );
    let running = Arc::new(Mutex::new(true));
    let mut worker = {
        let (a, running) = (a.clone(), running.clone());
        tokio::spawn(async move { start_runs_while(&a, &running, Duration::from_millis(10)).await })
    };

    let held = write(&pool, "project-a", "Patient", "held", "create").await?;
    engine.pause().reached.notified().await;
    // A larger chunk, written at once so that the reader reads it whole,
    // once it has caught up and the worker's next look has told it of the
    // rows. A reader that has begun to read is not stopped before it waits.
    reading_reaches(&a, 0).await;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let mut others = Vec::new();
    for n in 0..8 {
        others.push(insert(&mut *tx, "project-a", "Patient", &format!("p{n}"), "create").await?);
    }
    tx.commit().await?;
    reading_reaches(&a, 1).await;

    *running.lock().await = false;
    let stopped = tokio::time::timeout(Duration::from_millis(300), &mut worker).await;
    assert!(
        stopped.is_err(),
        "the worker stopped with a write in flight"
    );

    engine.pause().resume.notify_one();
    tokio::time::timeout(Duration::from_secs(20), worker)
        .await
        .expect("the worker stops")
        .expect("the worker finished");
    let mut received = engine.sequences();
    assert_eq!(received[0], held);
    received.sort_unstable();
    assert_eq!(received, [&[held][..], &others[..]].concat());
    assert_eq!(cursor(&pool, "project-a").await?, others[7]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    holds_nothing(&a).await;
    Ok(())
}

/// Decides, by a sequence that is the same every time, which calls to
/// `index` of a [`Faulty`] engine take longer and, if `failing`, which fail
/// or panic, for as long as it is on.
struct Faults {
    on: AtomicBool,
    failing: bool,
    state: AtomicU64,
}

/// What a [`Faulty`] engine does with one call to `index`.
#[derive(Clone, Copy)]
enum Fault {
    None,
    /// It takes this much longer to start writing.
    Slow(Duration),
    /// It fails, or panics, and has written nothing.
    FailsUnwritten,
    PanicsUnwritten,
    /// It writes, and then fails or panics: the rows are in the index, and
    /// the worker is not told.
    FailsWritten,
    PanicsWritten,
}

impl Faults {
    fn new(failing: bool) -> Arc<Self> {
        Arc::new(Self {
            on: AtomicBool::new(true),
            failing,
            state: AtomicU64::new(1),
        })
    }

    /// The next of the sequence: `SplitMix64`.
    fn next(&self) -> u64 {
        const STEP: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut z = self
            .state
            .fetch_add(STEP, Ordering::Relaxed)
            .wrapping_add(STEP);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn fault(&self) -> Fault {
        if !self.on.load(Ordering::SeqCst) {
            return Fault::None;
        }
        match (self.next() % 100, self.failing) {
            (0..4, true) => Fault::PanicsUnwritten,
            (4..8, true) => Fault::PanicsWritten,
            (8..12, true) => Fault::FailsUnwritten,
            (12..16, true) => Fault::FailsWritten,
            (0..40, _) => Fault::Slow(Duration::from_millis(self.next() % 12)),
            _ => Fault::None,
        }
    }
}

/// A search engine whose writes go wrong as its [`Faults`] say.
struct Faulty<Engine> {
    engine: Arc<Engine>,
    faults: Arc<Faults>,
}

impl<Engine: SearchEngine> SearchEngine for Faulty<Engine> {
    async fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        self.engine
            .search(fhir_version, tenant, project, search_request, options)
            .await
    }

    async fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        self.engine
            .check_filter(fhir_version, tenant, project, resource_type, filter)
            .await
    }

    async fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        let fault = self.faults.fault();
        match fault {
            Fault::Slow(longer) => tokio::time::sleep(longer).await,
            Fault::FailsUnwritten => return Err(failure()),
            Fault::PanicsUnwritten => panic!("the write panics before it writes"),
            Fault::None | Fault::FailsWritten | Fault::PanicsWritten => {}
        }
        let outcome = self
            .engine
            .index(fhir_version, resources, own_parameters)
            .await?;
        match fault {
            Fault::FailsWritten => Err(failure()),
            Fault::PanicsWritten => panic!("the write panics once it has written"),
            _ => Ok(outcome),
        }
    }

    async fn forget_deletes(&self, remembered_for: Duration) -> Result<u64, OperationOutcomeError> {
        self.engine.forget_deletes(remembered_for).await
    }

    async fn migrate(
        &self,
        fhir_version: &SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        self.engine.migrate(fhir_version).await
    }
}

/// Runs `test` to its end on a runtime of four threads, where the tasks of
/// a run are on several threads at once, as they are in a server.
async fn on_four_threads<T: Send + 'static>(test: impl Future<Output = T> + Send + 'static) -> T {
    let (done, result) = oneshot::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("a runtime");
        let _ = done.send(runtime.block_on(test));
    });
    result.await.expect("the test ran to its end")
}

/// Limits under which a run's reader keeps waiting, for its lanes and for
/// its cursor: lanes that share few writes, small chunks, and room for a
/// few rows in flight. The first of three workers has a run slot to spare
/// whatever it claims of four projects, so its runs wait for rows; the
/// third has one slot, so its runs take turns.
fn tight_limits(worker: usize) -> Limits {
    Limits {
        batch_size: 5,
        runs: [5, 2, 1][worker % 3],
        lanes: [3, 3, 2][worker % 3],
        small_chunk_rows: 2,
        writes: 3,
        bytes_in_flight: 2_000,
        linger: Duration::from_millis(50),
        turn: Duration::from_millis(10),
        split_lag_rows: None,
        quiet_before_merge: Duration::from_mins(5),
    }
}

/// Waits, for as long as a test may take, until the worker holds nothing
/// its runs took: a lease, a run slot, a write permit, a count among the
/// runs reading, or any of its bytes in flight.
async fn holds_nothing<Engine>(worker: &Indexing<Engine>) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let held = (
            worker.held_leases.held().len(),
            worker.limits.runs - worker.slots.available_permits(),
            worker.limits.writes - worker.write_permits.available_permits(),
            worker.reading.load(Ordering::SeqCst),
            bytes_held(worker),
        );
        if held == (0, 0, 0, 0, 0) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "leases, run slots, write permits, runs reading and bytes still held: {held:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Runs `workers`, each all of a running worker ([`work`]), while `writes`
/// writes to their projects and then until every cursor is at the end of
/// its project, and tells them to stop. `faults` is turned off once
/// `writes` is done. With `lapsing`, every lease held is ended every few
/// milliseconds until then as well, so that workers take projects from each
/// other mid-run. Without it a project is taken only once its lease has run
/// out: a run left waiting, whose lease is renewed, keeps its project from
/// being indexed at all.
///
/// Whatever went wrong meanwhile, nothing is left waiting: every cursor
/// reaches the end of its project and none ever goes back, every worker
/// stops, and none then holds anything its runs took.
async fn index_while_written_to<Engine: SearchEngine + 'static>(
    pool: &PgPool,
    workers: &[Arc<Indexing<Engine>>],
    faults: &Faults,
    lapsing: bool,
    writes: impl Future<Output = sqlx::Result<()>>,
) -> sqlx::Result<()> {
    let running = Arc::new(Mutex::new(true));
    let mut working = JoinSet::new();
    for worker in workers {
        working.spawn(work(
            worker.clone(),
            running.clone(),
            Duration::from_millis(5),
        ));
    }
    let watching = tokio::spawn(cursors_never_go_back(pool.clone()));
    let lapses = lapsing.then(|| {
        let pool = pool.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(25)).await;
                lapse_unlocked(&pool).await.expect("leases lapse");
            }
        })
    });

    writes.await?;
    faults.on.store(false, Ordering::SeqCst);
    if let Some(lapses) = lapses {
        lapses.abort();
    }

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let behind = cursors_behind(pool).await?;
        if behind == 0 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{behind} cursor(s) are not at the end of their projects"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    *running.lock().await = false;
    tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(joined) = working.join_next().await {
            joined.expect("the worker finished");
        }
    })
    .await
    .expect("the workers stop");
    assert!(!watching.is_finished(), "a cursor went back");
    watching.abort();
    for worker in workers {
        holds_nothing(worker).await;
    }
    Ok(())
}

/// Three running workers whose runs have lanes index four projects while
/// they are written to, on four threads, and returns the rows their engines
/// received and the rows written. Some writes to the search index take
/// longer than others. With `failing`, some fail and some panic as well
/// (see [`Faults`]), and a lease lasts a fraction of a second; `lapsing` is
/// [`index_while_written_to`]'s.
async fn index_with_lanes(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
    failing: bool,
    lapsing: bool,
) -> sqlx::Result<(Vec<Received>, Vec<Received>)> {
    on_four_threads(async move {
        let pool = pool_options
            .max_connections(20)
            .connect_with(connect_options)
            .await?;
        let projects = ["project-a", "project-b", "project-c", "project-d"];
        create_projects(&pool, &projects).await?;
        // A backlog, then writes while the workers run.
        write_rows(&pool, &projects, 0..80).await?;

        let (engine, faults) = (RecordingEngine::default(), Faults::new(failing));
        let lease = if failing {
            Duration::from_millis(200)
        } else {
            LEASE_DURATION
        };
        let engines: Vec<Arc<RecordingEngine>> =
            (0..3).map(|_| Arc::new(engine.sharing())).collect();
        let workers: Vec<_> = engines
            .iter()
            .enumerate()
            .map(|(n, engine)| {
                worker_with(
                    &pool,
                    Arc::new(Faulty {
                        engine: engine.clone(),
                        faults: faults.clone(),
                    }),
                    holder(&format!("worker-{n}"), lease),
                    tight_limits(n),
                )
            })
            .collect();

        // To one project after another, a row, which is a small chunk, and
        // then several at once, which is a larger one: versions of a few
        // patients, so that a patient's next version is often read while
        // the one before it is being written. A longer gap now and then
        // has the runs that are waiting for rows end.
        let writes = async {
            let mut rows = 80..;
            for round in 0..60 {
                let project = projects[round % projects.len()];
                for burst in [1, 6] {
                    for n in rows.by_ref().take(burst) {
                        let method = if n % 13 == 12 { "delete" } else { "update" };
                        write(&pool, project, "Patient", &format!("p{}", n % 5), method).await?;
                    }
                    tokio::time::sleep(Duration::from_millis(3)).await;
                }
                if round % 20 == 19 {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            }
            Ok(())
        };
        index_while_written_to(&pool, &workers, &faults, lapsing, writes).await?;

        for engine in &engines {
            assert_eq!(engine.writing.load(Ordering::SeqCst), 0);
        }
        assert_eq!(parked(&pool).await?, 0);
        Ok((engine.received(), all_rows(&pool).await?))
    })
    .await
}

/// Running workers whose runs have lanes hand every row to the search index
/// once, and every version of a resource in the order written, while their
/// projects are written to: small chunks go to one lane and larger ones to
/// each row's own, with room for a few rows in flight.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn running_workers_with_lanes_index_every_row_once_in_order(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, mut all) = index_with_lanes(pool_options, connect_options, false, false).await?;

    let mut once = received.clone();
    once.sort();
    all.sort();
    assert_eq!(once, all, "every row exactly once");

    let mut last_of: HashMap<(&str, &str), i64> = HashMap::new();
    for row in &received {
        if let Some(last) = last_of.insert((&row.project, &row.id), row.sequence) {
            assert!(last < row.sequence, "{row:?} after sequence {last}");
        }
    }
    Ok(())
}

/// The same while writes fail and lanes panic, before they write and once
/// they have: no row is missed, and no run is left waiting, which would
/// keep its project from being indexed to its end.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn workers_whose_writes_fail_and_lanes_panic_still_index_every_row(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_with_lanes(pool_options, connect_options, true, false).await?;

    let received: HashSet<Received> = received.into_iter().collect();
    let all: HashSet<Received> = all.into_iter().collect();
    assert_eq!(received, all, "every row at least once");
    Ok(())
}

/// The same while leases lapse as well, so that workers take projects from
/// each other mid-run and a row reaches the search index from two of them.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn workers_whose_writes_fail_and_leases_lapse_still_index_every_row(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_with_lanes(pool_options, connect_options, true, true).await?;

    let received: HashSet<Received> = received.into_iter().collect();
    let all: HashSet<Received> = all.into_iter().collect();
    assert_eq!(received, all, "every row at least once");
    Ok(())
}

/// Three running workers index one project into the PG search index while
/// its Patients are updated, deleted and written again, as writes fail and
/// lanes panic, before they write and once they have, and leases lapse. Rows
/// then reach the index twice, late, and from two workers at once. The
/// index ends as the repository is: it holds the last version of every
/// Patient that was not deleted last, and nothing else.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_search_index_ends_as_the_repository_is_whatever_went_wrong(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    on_four_threads(async move {
        let pool = pool_options
            .max_connections(20)
            .connect_with(connect_options)
            .await?;
        project_with_a_search_index(&pool).await?;
        let faults = Faults::new(true);
        let workers: Vec<_> = (0..3)
            .map(|n| {
                worker_with(
                    &pool,
                    Arc::new(Faulty {
                        engine: pg_engine(&pool),
                        faults: faults.clone(),
                    }),
                    holder(&format!("worker-{n}"), Duration::from_millis(200)),
                    tight_limits(n),
                )
            })
            .collect();

        let writes = async {
            for n in 0..300 {
                let patient = format!(
                    r#"{{"resourceType":"Patient","id":"p{}","name":[{{"family":"v{n}"}}]}}"#,
                    n % 17
                );
                let method = if n % 13 == 12 { "delete" } else { "update" };
                write_resource(&pool, method, &patient).await?;
                // A few rows spaced out, then a few at once.
                if n % 7 < 3 {
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            }
            Ok(())
        };
        index_while_written_to(&pool, &workers, &faults, true, writes).await?;

        let last: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, version_id FROM (
                 SELECT DISTINCT ON (id) id, version_id, fhir_method FROM resources
                 WHERE tenant = $1 AND project = $2 AND resource_type = 'Patient'
                 ORDER BY id, sequence DESC) last
             WHERE fhir_method <> 'delete'
             ORDER BY id",
        )
        .bind(TENANT)
        .bind(PROJECT)
        .fetch_all(&pool)
        .await?;
        let mut found: Vec<(String, String)> = patients_found_by(&pool, "_count=100")
            .await
            .into_iter()
            .map(|entry| {
                (
                    entry.id.as_ref().to_owned(),
                    entry.version_id.as_ref().to_owned(),
                )
            })
            .collect();
        found.sort();
        assert!(last.len() > 10, "{last:?}");
        assert_eq!(found, last);
        assert_eq!(parked(&pool).await?, 0);
        Ok(())
    })
    .await
}

/// A move of the cursor parks however many rows failed while the move
/// before it was under way. Here the first move waits, and by the time it
/// is done the reader has read the rest of 12,000 rows that do not decode:
/// more than one statement takes parameters for. The second move parks
/// them all, and the run ends at the end of the project.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_cursor_moves_past_any_number_of_rows_that_failed(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    sqlx::query(
        "INSERT INTO resources (tenant, project, author_id, author_type, fhir_version, fhir_method, resource)
         SELECT $1, 'project-a', 'author', 'Membership', 'r4', 'update',
             jsonb_build_object(
                 'resourceType', 'Patient',
                 'id', 'bad' || n,
                 'name', 'not a list of names',
                 'meta', jsonb_build_object(
                     'versionId', gen_random_uuid()::text,
                     'lastUpdated', '2026-01-01T00:00:00Z'))
         FROM generate_series(1, 12000) AS n",
    )
    .bind(TENANT)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    // Parking a row looks its resource up, slowly without statistics of the
    // rows just written.
    sqlx::query("ANALYZE resources").execute(&pool).await?;
    let last = all_rows(&pool).await?.last().expect("rows").sequence;
    let a = worker(
        &pool,
        Arc::new(RecordingEngine::default()),
        "worker-a",
        LEASE_DURATION,
        1000,
        10,
    );

    // The first move waits for this to end before it parks its rows.
    let mut parking = pool.begin().await?;
    sqlx::query("LOCK TABLE failed_search_indexing IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *parking)
        .await?;
    let mut runs = JoinSet::new();
    start_runs(&a, &mut runs).await.expect("a claim");
    let deadline = Instant::now() + Duration::from_secs(20);
    while sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM pg_locks l JOIN pg_database d ON d.oid = l.database
         WHERE NOT l.granted AND d.datname = current_database()",
    )
    .fetch_one(&pool)
    .await?
        == 0
    {
        assert!(
            Instant::now() < deadline,
            "no move of the cursor is waiting"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    reading_reaches(&a, 0).await;
    parking.rollback().await?;

    assert_eq!(a_run_ends(&mut runs).await, 12_000);
    assert_eq!(cursor(&pool, "project-a").await?, last);
    assert_eq!(parked(&pool).await?, 12_000);
    assert_eq!(owner(&pool, "project-a").await?, None);
    Ok(())
}

/// The bytes the worker's runs hold between them.
fn bytes_held<Engine>(worker: &Indexing<Engine>) -> u64 {
    worker.bytes_in_flight.held.load(Ordering::SeqCst)
}

/// Waits until the worker's runs have held the same bytes, and some, for a
/// while: every reader is then waiting. Returns the bytes.
async fn bytes_held_settle<Engine>(worker: &Indexing<Engine>) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut held, mut since) = (0, Instant::now());
    loop {
        let now = bytes_held(worker);
        if now != held {
            (held, since) = (now, Instant::now());
        } else if held > 0 && since.elapsed() > Duration::from_millis(300) {
            return held;
        }
        assert!(Instant::now() < deadline, "the bytes held keep changing");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// Writes `count` patients to the project in one transaction, and returns
/// the sequence of the last.
async fn write_patients_at_once(pool: &PgPool, project: &str, count: usize) -> sqlx::Result<i64> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let mut last = 0;
    for n in 0..count {
        last = insert(&mut *tx, project, "Patient", &format!("p{n}"), "create").await?;
    }
    tx.commit().await?;
    Ok(last)
}

/// The bytes of the largest row, as a read counts them.
async fn largest_row(pool: &PgPool) -> sqlx::Result<u64> {
    let bytes: i32 = sqlx::query_scalar("SELECT max(pg_column_size(resource)) FROM resources")
        .fetch_one(pool)
        .await?;
    Ok(u64::try_from(bytes).expect("a size"))
}

/// A worker whose runs share `rows` rows' bytes in flight, with a run slot
/// to spare for `projects` projects so that no run gives its turn up, and
/// lanes that queue more than a run may hold.
fn worker_holding<Engine>(
    pool: &PgPool,
    engine: Arc<Engine>,
    projects: usize,
    bytes_in_flight: u64,
) -> Arc<Indexing<Engine>> {
    worker_with(
        pool,
        engine,
        holder("worker-a", LEASE_DURATION),
        Limits {
            lanes: 4,
            bytes_in_flight,
            turn: Duration::from_secs(60),
            split_lag_rows: None,
            quiet_before_merge: Duration::from_mins(5),
            ..limits(1000, projects + 1)
        },
    )
}

/// Has every write of a paused engine go on, for as long as it is polled.
async fn resume_writes(engine: Arc<RecordingEngine>) {
    loop {
        engine.pause().resume.notify_waiters();
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// Watches the bytes the worker's runs hold between them for as long as it
/// is polled, and panics once they are more than `most`.
async fn bytes_held_stay_within<Engine>(worker: Arc<Indexing<Engine>>, most: u64) {
    loop {
        let held = bytes_held(&worker);
        assert!(held <= most, "the runs hold {held} bytes, more than {most}");
        tokio::task::yield_now().await;
    }
}

/// A worker's runs hold no more than its bytes in flight between them, and
/// a row for each read being made. A project indexed alone holds what one
/// run may. The projects claimed while it still holds that take what it
/// left, whatever their own shares are. They used to read their shares on
/// top of it, each a larger share than the next: five runs held more than
/// twice the worker's bytes in flight.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_workers_runs_hold_no_more_than_its_bytes_in_flight(pool: PgPool) -> sqlx::Result<()> {
    let projects = [
        "project-a",
        "project-b",
        "project-c",
        "project-d",
        "project-e",
    ];
    create_projects(&pool, &projects).await?;
    let mut last = vec![write_patients_at_once(&pool, projects[0], 150).await?];
    let row = largest_row(&pool).await?;
    let most = 100 * row;
    // What the runs may pass it by: a row for each read being made.
    let at_most = most + projects.len() as u64 * row;

    // No write returns: what a run has read, it holds.
    let engine = Arc::new(RecordingEngine::paused());
    let a = worker_holding(&pool, engine.clone(), projects.len(), most);
    let running = Arc::new(Mutex::new(true));
    let worker = {
        let (a, running) = (a.clone(), running.clone());
        tokio::spawn(async move { start_runs_while(&a, &running, Duration::from_millis(10)).await })
    };

    let alone = bytes_held_settle(&a).await;
    assert!(
        (most / 2..=most + row).contains(&alone),
        "alone, a run holds {alone} of {most} bytes"
    );
    assert_eq!(a.held_leases.held().len(), 1);

    for project in &projects[1..] {
        last.push(write_patients_at_once(&pool, project, 60).await?);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while a.held_leases.held().len() < projects.len() {
        assert!(Instant::now() < deadline, "not every project is claimed");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let together = bytes_held_settle(&a).await;
    assert!(
        (most * 9 / 10..=at_most).contains(&together),
        "five runs hold {together} bytes, of {most} and at most {at_most}"
    );

    // And no more while the writes go on, to the end of every project.
    let watching = tokio::spawn(bytes_held_stay_within(a.clone(), at_most));
    let resuming = tokio::spawn(resume_writes(engine.clone()));
    for (project, last) in projects.into_iter().zip(last) {
        cursor_reaches(&pool, project, last).await?;
    }
    *running.lock().await = false;
    tokio::time::timeout(Duration::from_secs(20), worker)
        .await
        .expect("the worker stops")
        .expect("the worker finished");
    assert!(!watching.is_finished(), "{:?}", watching.await);
    watching.abort();
    resuming.abort();

    let mut received = engine.received();
    received.sort_by_key(|row| row.sequence);
    assert_eq!(received, all_rows(&pool).await?);
    holds_nothing(&a).await;
    Ok(())
}

/// Projects whose writes never return do not keep the others from being
/// indexed, though they hold most of the worker's bytes in flight and leave
/// less than a run's share: a run that holds nothing reads with whatever
/// is left, and waits for no other run. The worker still holds no more
/// than its bytes in flight and a row for each read being made.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn projects_are_indexed_while_others_hold_the_bytes_in_flight(
    pool: PgPool,
) -> sqlx::Result<()> {
    let stopped = ["project-a", "project-b", "project-c"];
    let others = ["project-d", "project-e", "project-f"];
    let projects = [&stopped[..], &others[..]].concat();
    create_projects(&pool, &projects).await?;
    let mut last_stopped = vec![write_patients_at_once(&pool, stopped[0], 150).await?];
    let row = largest_row(&pool).await?;
    let most = 100 * row;
    let at_most = most + projects.len() as u64 * row;

    let engine = Arc::new(RecordingEngine::paused_on(|row| {
        matches!(
            row.project.as_ref(),
            "project-a" | "project-b" | "project-c"
        )
    }));
    let a = worker_holding(&pool, engine.clone(), projects.len(), most);
    let watching = tokio::spawn(bytes_held_stay_within(a.clone(), at_most));
    let running = Arc::new(Mutex::new(true));
    let worker = {
        let (a, running) = (a.clone(), running.clone());
        tokio::spawn(async move { start_runs_while(&a, &running, Duration::from_millis(10)).await })
    };

    // One after the other: each reads until it holds more than half its
    // share, which is less the more of them read, or the worker has less
    // left than the rest of it.
    let mut held = bytes_held_settle(&a).await;
    for (claimed, project) in stopped.into_iter().enumerate().skip(1) {
        last_stopped.push(write_patients_at_once(&pool, project, 150).await?);
        let deadline = Instant::now() + Duration::from_secs(20);
        while a.held_leases.held().len() <= claimed {
            assert!(Instant::now() < deadline, "{project} is not claimed");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let before = held;
        while held == before {
            assert!(Instant::now() < deadline, "{project} is not read");
            held = bytes_held_settle(&a).await;
        }
    }
    let share = most / projects.len() as u64;
    assert!(
        most - held < share,
        "three runs hold {held} of {most} bytes, which leaves a run its share, {share}"
    );

    let mut last = Vec::new();
    for project in others {
        last.push(write_patients_at_once(&pool, project, 40).await?);
    }
    for (project, last) in others.into_iter().zip(last) {
        cursor_reaches(&pool, project, last).await?;
    }
    for project in stopped {
        assert_eq!(cursor(&pool, project).await?, 0);
    }
    assert!(bytes_held(&a) >= held);

    let resuming = tokio::spawn(resume_writes(engine.clone()));
    for (project, last) in stopped.into_iter().zip(last_stopped) {
        cursor_reaches(&pool, project, last).await?;
    }
    *running.lock().await = false;
    tokio::time::timeout(Duration::from_secs(20), worker)
        .await
        .expect("the worker stops")
        .expect("the worker finished");
    assert!(!watching.is_finished(), "{:?}", watching.await);
    watching.abort();
    resuming.abort();

    let mut received = engine.received();
    received.sort_by_key(|row| row.sequence);
    assert_eq!(received, all_rows(&pool).await?);
    holds_nothing(&a).await;
    Ok(())
}

/// A count of the bytes in flight that is too high, and stays so, slows a
/// worker and does not stop it: no run waits for bytes that only another
/// run can give back. Each row is then read once the one before it is
/// acknowledged, and written alone.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_project_is_indexed_whatever_the_worker_takes_the_others_to_hold(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 6).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        Limits {
            bytes_in_flight: 1_000_000,
            ..limits(10, 10)
        },
    );
    a.bytes_in_flight.held.store(5_000_000, Ordering::SeqCst);

    let pass = tokio::time::timeout(Duration::from_secs(20), one_pass(&a));
    assert_eq!(pass.await.expect("the pass ended"), 6);
    assert_eq!(engine.sequences(), rows);
    assert_eq!(engine.batches(), [1; 6]);
    assert_eq!(cursor(&pool, "project-a").await?, rows[5]);
    assert_eq!(bytes_held(&a), 5_000_000);
    Ok(())
}

/// Splits the project's cursor into its slots': whether it did.
async fn split_project(pool: &PgPool, project: &str) -> bool {
    let repo = PGConnection::pool(pool.clone());
    feed_cursor::split(&repo, CONSUMER, &tenant(), &project_id(project))
        .await
        .expect("a split")
}

/// Merges the project's slots' cursors into its own: whether it did.
async fn merge_project(pool: &PgPool, project: &str) -> bool {
    let repo = PGConnection::pool(pool.clone());
    feed_cursor::merge(&repo, CONSUMER, &tenant(), &project_id(project))
        .await
        .expect("a merge")
}

async fn is_split(pool: &PgPool, project: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT split FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

/// The cursors of the project's slots, in slot order: `(slot, position,
/// owner)`.
async fn slot_cursors(
    pool: &PgPool,
    project: &str,
) -> sqlx::Result<Vec<(i16, i64, Option<String>)>> {
    sqlx::query_as(
        "SELECT slot, position, owner FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot >= 0
         ORDER BY slot",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_all(pool)
    .await
}

/// Has the worker make passes until no cursor has a row above it.
async fn index_to_the_end<Engine: SearchEngine + 'static>(
    pool: &PgPool,
    worker: &Arc<Indexing<Engine>>,
) -> sqlx::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while cursors_behind(pool).await? > 0 {
        one_pass(worker).await;
        assert!(Instant::now() < deadline, "the worker did not catch up");
    }
    Ok(())
}

/// A split project is indexed through its slots' cursors, from where its
/// own cursor stood: every row above it reaches the search index once, each
/// resource's versions in the order written, and each slot's cursor is left
/// at the watermark, where no row of another slot has it claimed again. The
/// project's own cursor is not claimed while the project is split. Merged,
/// the project is indexed through its own cursor again. A project that is
/// split is not split again, and only one that is split is merged.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_split_project_is_indexed_through_its_slots(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a", "project-b"]).await?;
    assert!(!split_project(&pool, "project-z").await);
    assert!(!merge_project(&pool, "project-a").await);

    // The project's own run indexes its first ten rows.
    write_rows(&pool, &["project-a"], 0..40).await?;
    let engine = Arc::new(RecordingEngine::default());
    let one_run = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 10, 1);
    assert_eq!(one_pass(&one_run).await, 10);
    let stood = cursor(&pool, "project-a").await?;
    assert_eq!(engine.sequences().last(), Some(&stood));

    assert!(split_project(&pool, "project-a").await);
    assert!(!split_project(&pool, "project-a").await);
    assert!(is_split(&pool, "project-a").await?);
    assert!(!is_split(&pool, "project-b").await?);
    let split_at = epoch(&pool, "project-a").await?;
    let slots = slot_cursors(&pool, "project-a").await?;
    let expected: Vec<(i16, i64, Option<String>)> =
        (0..SLOTS).map(|slot| (slot, stood, None)).collect();
    assert_eq!(slots, expected);
    assert_eq!(slot_cursors(&pool, "project-b").await?, vec![]);

    // The slots are indexed, four runs at a time, while the other project
    // is through its own cursor.
    write_rows(&pool, &["project-a", "project-b"], 40..120).await?;
    let runs = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 10, 4);
    index_to_the_end(&pool, &runs).await?;
    assert_every_row_once_in_order(&engine.received(), all_rows(&pool).await?);

    let safe = watermark(&pool).await;
    let expected: Vec<(i16, i64, Option<String>)> =
        (0..SLOTS).map(|slot| (slot, safe, None)).collect();
    assert_eq!(slot_cursors(&pool, "project-a").await?, expected);
    // The project's own cursor was left as the split left it.
    assert_eq!(cursor(&pool, "project-a").await?, stood);
    assert_eq!(epoch(&pool, "project-a").await?, split_at);
    assert_eq!(owner(&pool, "project-a").await?, None);
    // No cursor has anything to read: a pass claims none.
    let claims = "SELECT max(epoch) FROM feed_cursors";
    let last_claim: i64 = sqlx::query_scalar(claims).fetch_one(&pool).await?;
    assert_eq!(one_pass(&runs).await, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(claims)
            .fetch_one(&pool)
            .await?,
        last_claim
    );

    // One more row has every slot's cursor claimed again. A run that finds
    // no row in its slot still moves its cursor, which is what has the
    // worker look for the slot that holds the row without a wait.
    write_rows(&pool, &["project-a"], 120..121).await?;
    let mut claimed = JoinSet::new();
    let started = start_runs(&runs, &mut claimed).await.expect("a claim");
    assert_eq!((started.runs, started.slot_may_be_wanted), (4, true));
    let ends: Vec<Ended> = claimed.join_all().await;
    assert!(ends.iter().all(|ended| ended.moved));
    assert!(ends.iter().map(|ended| ended.rows).sum::<usize>() <= 1);
    index_to_the_end(&pool, &runs).await?;
    let safe = watermark(&pool).await;

    // Merged, the project has its one cursor again, at the lowest position
    // of its slots, and is indexed through it.
    assert!(merge_project(&pool, "project-a").await);
    assert!(!merge_project(&pool, "project-a").await);
    assert!(!is_split(&pool, "project-a").await?);
    assert_eq!(slot_cursors(&pool, "project-a").await?, vec![]);
    assert_eq!(cursor(&pool, "project-a").await?, safe);
    write_rows(&pool, &["project-a"], 121..131).await?;
    assert_eq!(one_pass(&one_run).await, 10);
    assert_every_row_once_in_order(&engine.received(), all_rows(&pool).await?);
    assert_eq!(cursor(&pool, "project-a").await?, watermark(&pool).await);
    Ok(())
}

/// A split ends the lease on the project's cursor, and a merge the leases
/// on its slots': a run under one moves no cursor, and what it had read is
/// indexed again through the cursors that took its cursor's place. A merged
/// project goes on from the lowest position its slots reached.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_split_and_a_merge_end_the_leases_they_replace(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 6).await?;

    // Worker A claims the project's cursor, reads a batch and stops
    // indexing it. The project is split meanwhile.
    let slow = Arc::new(RecordingEngine::paused());
    let a = worker(&pool, slow.clone(), "worker-a", LEASE_DURATION, 2, 1);
    let first = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    slow.pause().reached.notified().await;
    assert_eq!(
        owner(&pool, "project-a").await?.as_deref(),
        Some("worker-a")
    );
    assert!(split_project(&pool, "project-a").await);
    assert_eq!(owner(&pool, "project-a").await?, None);

    // A writes its batch and finds its lease gone: no cursor moves.
    slow.pause().resume.notify_one();
    assert_eq!(first.await.expect("worker A finishes"), 0);
    assert_eq!(slow.sequences(), rows[..2]);
    assert_eq!(cursor(&pool, "project-a").await?, 0);
    let unmoved: Vec<(i16, i64, Option<String>)> = (0..SLOTS).map(|slot| (slot, 0, None)).collect();
    assert_eq!(slot_cursors(&pool, "project-a").await?, unmoved);

    // The slots are indexed from where the project's cursor stood, A's
    // batch among them.
    let fast = Arc::new(RecordingEngine::default());
    let b = worker(&pool, fast.clone(), "worker-b", LEASE_DURATION, 10, 4);
    index_to_the_end(&pool, &b).await?;
    let mut indexed = fast.sequences();
    indexed.sort_unstable();
    assert_eq!(indexed, rows);
    let reached = watermark(&pool).await;

    // A worker holds every slot's lease and moves every cursor but one to
    // the end of the rows written since. The project is merged meanwhile.
    let more = write_patients(&pool, "project-a", 6).await?;
    let repo = PGConnection::pool(pool.clone());
    let safe_sequence = watermark(&pool).await;
    let holder = holder("worker-c", LEASE_DURATION);
    let held = holder
        .claim(&repo, safe_sequence, 100)
        .await
        .expect("claimed");
    assert_eq!(held.len(), usize::from(SLOTS.unsigned_abs()));
    assert!(held.iter().all(|lease| lease.slot().is_some()));
    assert!(held.iter().all(|lease| lease.position == reached));
    for lease in &held[1..] {
        assert!(
            holder
                .acknowledge(&repo, lease, safe_sequence, &[])
                .await
                .expect("an acknowledgement")
        );
    }
    assert!(merge_project(&pool, "project-a").await);
    assert_eq!(cursor(&pool, "project-a").await?, reached);
    assert_eq!(owner(&pool, "project-a").await?, None);

    // The lease on the slot that was left acknowledges and renews nothing.
    assert!(
        !holder
            .acknowledge(&repo, &held[0], safe_sequence, &[])
            .await
            .expect("an acknowledgement")
    );
    let lost = [(tenant(), project_id("project-a"), held[0].epoch)];
    assert_eq!(
        holder.renew(&repo, &lost).await.expect("a renewal"),
        Vec::<i64>::new()
    );
    assert_eq!(cursor(&pool, "project-a").await?, reached);

    // The project's own cursor indexes the rows above that position.
    index_to_the_end(&pool, &b).await?;
    assert_eq!(fast.sequences()[rows.len()..], more);
    assert_eq!(cursor(&pool, "project-a").await?, more[5]);
    Ok(())
}

/// Several workers index a split project at once, and two that are not
/// split, while they are written to: every row reaches the search index
/// once, and every version of a resource in the order written.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn concurrent_workers_index_every_row_of_a_split_project_once_in_order(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_concurrently(pool_options, connect_options, false, true).await?;
    assert_every_row_once_in_order(&received, all);
    Ok(())
}

/// The same with leases that keep lapsing mid-batch: no row of a split
/// project is missed.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn workers_whose_leases_lapse_still_index_every_row_of_a_split_project(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_concurrently(pool_options, connect_options, true, true).await?;

    let received: HashSet<Received> = received.into_iter().collect();
    let all: HashSet<Received> = all.into_iter().collect();
    assert_eq!(received, all, "every row at least once");
    Ok(())
}

/// A slot's rows are indexed with the project's parameters as of the
/// watermark, whichever slot the parameter's own row is in: a worker that
/// held the project's parameters from before one was written indexes every
/// slot with it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_slot_is_indexed_with_a_parameter_written_to_another_slot(
    pool: PgPool,
) -> sqlx::Result<()> {
    project_with_a_search_index(&pool).await?;
    assert!(split_project(&pool, PROJECT).await);
    let a = worker(&pool, pg_engine(&pool), "worker-a", LEASE_DURATION, 100, 4);

    // The worker indexes every slot before the parameter is written.
    for n in 0..64 {
        write_resource(
            &pool,
            "create",
            &format!(r#"{{"resourceType":"Patient","id":"q{n}"}}"#),
        )
        .await?;
    }
    index_to_the_end(&pool, &a).await?;

    write_resource(&pool, "create", NICKNAME).await?;
    for n in 0..40 {
        write_resource(&pool, "create", &nicknamed(&format!("p{n}"))).await?;
    }
    index_to_the_end(&pool, &a).await?;
    assert_eq!(found_by_nickname(&pool).await, 40);
    assert_eq!(parked(&pool).await?, 0);
    Ok(())
}

/// How a worker has Elasticsearch refresh is read from the file and from the
/// environment. Unset, a bulk request does not wait for a refresh and the
/// index keeps its interval.
#[test]
fn the_elasticsearch_refresh_settings_are_read() {
    let refresh = |file: &str, environment: &[(&str, &str)]| match settings(file, environment)
        .expect("settings")
        .search
    {
        SearchConfig::Elasticsearch(elasticsearch) => {
            (elasticsearch.refresh_policy, elasticsearch.refresh_interval)
        }
        SearchConfig::Postgres(_) => panic!("the search backend is not Elasticsearch"),
    };
    let elasticsearch = "[search]\nbackend = \"elasticsearch\"\nurl = \"http://localhost:9200\"\nusername = \"\"\npassword = \"\"\n";
    assert_eq!(refresh(elasticsearch, &[]), (RefreshPolicy::None, None));

    let file =
        format!("{elasticsearch}refresh_policy = \"wait_until\"\nrefresh_interval = \"200ms\"");
    assert_eq!(
        refresh(&file, &[]),
        (RefreshPolicy::WaitUntil, Some("200ms".to_owned()))
    );

    // A `.` in a variable's name goes into a table, as figment reads it.
    let environment = [
        ("HASTE_SEARCH.REFRESH_POLICY", "immediate"),
        ("HASTE_SEARCH.REFRESH_INTERVAL", "5s"),
    ];
    assert_eq!(
        refresh(&file, &environment),
        (RefreshPolicy::Immediate, Some("5s".to_owned()))
    );
}

/// [`limits`]`(batch_size, runs)` of a worker whose runs split a project
/// that has `rows` rows or more still to read.
fn splitting_limits(batch_size: u64, runs: usize, rows: u64) -> Limits {
    Limits {
        split_lag_rows: Some(rows),
        ..limits(batch_size, runs)
    }
}

/// Whether the project is one that a worker merges once it is quiet.
async fn merges_when_quiet(pool: &PgPool, project: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT merges_when_quiet FROM feed_cursors
         WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

/// Merges the projects that a run split and that have been quiet for
/// `quiet_for`: which.
async fn merge_quiet(pool: &PgPool, quiet_for: Duration) -> Vec<String> {
    let repo = PGConnection::pool(pool.clone());
    feed_cursor::merge_quiet(&repo, CONSUMER, quiet_for)
        .await
        .expect("a merge")
        .into_iter()
        .map(|(_, project)| project.as_ref().to_owned())
        .collect()
}

/// The sequences of the project's rows, in order.
async fn sequences_of(pool: &PgPool, project: &str) -> sqlx::Result<Vec<i64>> {
    Ok(all_rows(pool)
        .await?
        .into_iter()
        .filter(|row| row.project == project)
        .map(|row| row.sequence)
        .collect())
}

/// A run that has read a chunk and has `split_lag_rows` rows or more of its
/// project still to read up to the watermark splits the project as it ends:
/// each slot's cursor starts where the run's cursor stood, past the rows it
/// wrote, so every row reaches the search index once, and the project is
/// marked as one to merge once it is quiet. A project with fewer rows to
/// read is not split, and a slot's run splits nothing however many rows it
/// has to read. A project that the command split is not marked, and one that
/// the command merges is no longer.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_run_splits_a_project_that_is_far_behind(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a", "project-b"]).await?;
    write_rows(&pool, &["project-a"], 0..40).await?;
    write_rows(&pool, &["project-b"], 40..79).await?;
    let a = sequences_of(&pool, "project-a").await?;
    let b = sequences_of(&pool, "project-b").await?;
    assert_eq!((a.len(), b.len()), (40, 39));

    // Past a chunk of four rows, the first project has 36 rows to read: its
    // own, up to the watermark.
    let repo = PGConnection::pool(pool.clone());
    let project = project_id("project-a");
    for (watermark, rows, behind) in [
        (b[38], 36, true),
        (b[38], 37, false),
        (a[39], 36, true),
        (a[38], 36, false),
        (a[38], 35, true),
    ] {
        assert_eq!(
            feed_cursor::is_behind_by(&repo, &tenant(), &project, a[3], watermark, rows)
                .await
                .expect("a count"),
            behind,
            "{rows} rows up to {watermark}"
        );
    }

    // The first project's run reads a chunk, finds 36 rows left and splits
    // it. The second's finds 35 left and reads on.
    let engine = Arc::new(RecordingEngine::default());
    let splitting = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        splitting_limits(4, 2, 36),
    );
    one_pass(&splitting).await;
    assert!(is_split(&pool, "project-a").await?);
    assert!(merges_when_quiet(&pool, "project-a").await?);
    assert_eq!(received_of(&engine, "project-a"), a[..4]);
    assert_eq!(cursor(&pool, "project-a").await?, a[3]);
    assert_eq!(owner(&pool, "project-a").await?, None);
    let expected: Vec<(i16, i64, Option<String>)> =
        (0..SLOTS).map(|slot| (slot, a[3], None)).collect();
    assert_eq!(slot_cursors(&pool, "project-a").await?, expected);
    assert!(!is_split(&pool, "project-b").await?);
    assert!(!merges_when_quiet(&pool, "project-b").await?);
    assert_eq!(slot_cursors(&pool, "project-b").await?, vec![]);

    // The rest is indexed through the slots, with as many rows again.
    // Seventeen patients are in sixteen slots, so one slot had four rows or
    // more when the project was split: its run reads a whole chunk with
    // more than 36 rows of the project above it, and splits nothing.
    write_rows(&pool, &["project-a"], 79..160).await?;
    index_to_the_end(&pool, &splitting).await?;
    assert_every_row_once_in_order(&engine.received(), all_rows(&pool).await?);
    assert!(is_split(&pool, "project-a").await?);
    assert_eq!(cursor(&pool, "project-a").await?, a[3]);
    assert!(!is_split(&pool, "project-b").await?);

    // The command's split takes the mark off, which the merge of a version
    // before this one leaves on.
    sqlx::query("UPDATE feed_cursors SET merges_when_quiet = TRUE WHERE project = 'project-b'")
        .execute(&pool)
        .await?;
    assert!(split_project(&pool, "project-b").await);
    assert!(!merges_when_quiet(&pool, "project-b").await?);
    assert!(merge_project(&pool, "project-a").await);
    assert!(!merges_when_quiet(&pool, "project-a").await?);
    Ok(())
}

/// A project that a run split is merged by [`feed_cursor::merge_quiet`]
/// once it has no row left to read, none of its slots is leased and none
/// was claimed for the time given, and is then indexed through its own
/// cursor from the lowest position its slots reached. A project that the
/// command split stays split.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_project_that_a_run_split_is_merged_once_it_is_quiet(pool: PgPool) -> sqlx::Result<()> {
    let none = Vec::<String>::new();
    create_projects(&pool, &["project-a", "project-b"]).await?;
    write_rows(&pool, &["project-a"], 0..40).await?;
    write_rows(&pool, &["project-b"], 40..60).await?;
    assert!(split_project(&pool, "project-b").await);

    let engine = Arc::new(RecordingEngine::default());
    let splitting = worker_with(
        &pool,
        engine.clone(),
        holder("worker-a", LEASE_DURATION),
        splitting_limits(4, 1, 30),
    );
    // One run slot, so the pass that splits the project claims no slot of
    // it: it has rows to read, and is not merged.
    while !is_split(&pool, "project-a").await? {
        one_pass(&splitting).await;
    }
    assert_eq!(merge_quiet(&pool, Duration::ZERO).await, none);

    // Caught up, its slots were claimed within the hour.
    index_to_the_end(&pool, &splitting).await?;
    assert_eq!(merge_quiet(&pool, Duration::from_hours(1)).await, none);

    // Nor is it merged while a slot is leased.
    sqlx::query(
        "UPDATE feed_cursors
         SET owner = 'worker-z', lease_expires_at = now() + interval '60 seconds'
         WHERE tenant = $1 AND project = 'project-a' AND consumer = $2 AND slot = 3",
    )
    .bind(TENANT)
    .bind(CONSUMER)
    .execute(&pool)
    .await?;
    assert_eq!(merge_quiet(&pool, Duration::ZERO).await, none);
    lapse(&pool).await?;

    let lowest = slot_cursors(&pool, "project-a")
        .await?
        .iter()
        .map(|(_, position, _)| *position)
        .min();
    let split_at = epoch(&pool, "project-a").await?;
    assert_eq!(merge_quiet(&pool, Duration::ZERO).await, ["project-a"]);
    assert!(!is_split(&pool, "project-a").await?);
    assert!(!merges_when_quiet(&pool, "project-a").await?);
    assert_eq!(slot_cursors(&pool, "project-a").await?, vec![]);
    assert_eq!(Some(cursor(&pool, "project-a").await?), lowest);
    assert!(epoch(&pool, "project-a").await? > split_at);

    // The project the command split is as quiet, and is left split.
    assert!(is_split(&pool, "project-b").await?);
    assert_eq!(slot_cursors(&pool, "project-b").await?.len(), 16);
    assert_eq!(merge_quiet(&pool, Duration::ZERO).await, none);

    // Fewer rows than a run splits a project for are indexed through the
    // project's own cursor.
    write_rows(&pool, &["project-a"], 60..80).await?;
    index_to_the_end(&pool, &splitting).await?;
    assert_every_row_once_in_order(&engine.received(), all_rows(&pool).await?);
    assert!(!is_split(&pool, "project-a").await?);
    assert_eq!(
        Some(cursor(&pool, "project-a").await?),
        sequences_of(&pool, "project-a").await?.last().copied()
    );
    Ok(())
}

/// Waits until the project is split, or is no longer, for as long as a test
/// may take.
async fn split_becomes(pool: &PgPool, project: &str, split: bool) -> sqlx::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while is_split(pool, project).await? != split {
        assert!(
            Instant::now() < deadline,
            "{project} is still {}",
            if split { "not split" } else { "split" }
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    Ok(())
}

/// A project under a sudden import is split and merged with no operator.
/// Three running workers index two projects that are written to a few rows
/// at a time. Three hundred rows are then written to one at once: a run
/// splits it, it is indexed through its slots while more is written to
/// it, and half a second after the last write a worker merges it. Every row
/// reaches the search index once, each resource's versions in the order
/// written, and the other project is never split.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_project_under_a_sudden_import_is_split_and_merged_with_no_operator(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    on_four_threads(async move {
        let pool = pool_options
            .max_connections(20)
            .connect_with(connect_options)
            .await?;
        let projects = ["project-a", "project-b"];
        create_projects(&pool, &projects).await?;

        let (engine, faults) = (RecordingEngine::default(), Faults::new(false));
        let workers: Vec<_> = (0..3)
            .map(|n| {
                worker_with(
                    &pool,
                    Arc::new(Faulty {
                        engine: Arc::new(engine.sharing()),
                        faults: faults.clone(),
                    }),
                    holder(&format!("worker-{n}"), LEASE_DURATION),
                    Limits {
                        split_lag_rows: Some(50),
                        quiet_before_merge: Duration::from_millis(500),
                        ..tight_limits(n)
                    },
                )
            })
            .collect();

        let other_was_split = Arc::new(AtomicBool::new(false));
        let watching = {
            let (pool, other_was_split) = (pool.clone(), other_was_split.clone());
            tokio::spawn(async move {
                loop {
                    if is_split(&pool, "project-b").await.expect("a cursor") {
                        other_was_split.store(true, Ordering::SeqCst);
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
        };
        let writes = async {
            write_rows(&pool, &projects, 0..30).await?;
            assert!(!is_split(&pool, "project-a").await?);

            write_patients_at_once(&pool, "project-a", 300).await?;
            split_becomes(&pool, "project-a", true).await?;
            assert!(merges_when_quiet(&pool, "project-a").await?);
            write_rows(&pool, &projects, 30..90).await?;

            split_becomes(&pool, "project-a", false).await?;
            write_rows(&pool, &projects, 90..120).await?;
            Ok(())
        };
        index_while_written_to(&pool, &workers, &faults, false, writes).await?;
        watching.abort();

        assert_every_row_once_in_order(&engine.received(), all_rows(&pool).await?);
        assert_eq!(parked(&pool).await?, 0);
        assert!(!other_was_split.load(Ordering::SeqCst));
        for project in projects {
            assert!(!is_split(&pool, project).await?);
            assert!(!merges_when_quiet(&pool, project).await?);
            assert_eq!(slot_cursors(&pool, project).await?, vec![]);
            assert_eq!(
                Some(cursor(&pool, project).await?),
                sequences_of(&pool, project).await?.last().copied()
            );
        }
        Ok(())
    })
    .await
}
