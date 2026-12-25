use super::*;
use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_search::{
    AnyOf, IndexFailure, SearchOptions, SearchReturn,
    memory::SearchParametersIndex,
    pg_search::{PgSearchEngine, search_parameter_resolver::PgIndexSearch},
    project_parameters::ProjectParameterResolver,
};
use haste_fhirpath::FPEngine;
use haste_repository::types::{SearchIndexBackend, SupportedFHIRVersions};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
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

/// A worker named `owner` that indexes into `engine`.
fn worker<Engine>(
    pool: &PgPool,
    engine: Arc<Engine>,
    owner: &str,
    lease_duration: Duration,
    batch_size: u64,
    concurrency: i64,
) -> Arc<Indexing<Engine>> {
    Arc::new(Indexing {
        repo: Arc::new(PGConnection::pool(pool.clone())),
        engine,
        parameters: ParametersByProject::default(),
        holder: holder(owner, lease_duration),
        held_leases: Arc::default(),
        batch_size,
        concurrency,
    })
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
/// write, to report the first row of every batch as failed, and to stop in
/// `index` until told to go on.
#[derive(Default)]
struct RecordingEngine {
    log: Arc<std::sync::Mutex<Vec<Received>>>,
    fail_write: AtomicBool,
    fail_first_row: bool,
    pause: Option<Pause>,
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
        if let Some(pause) = &self.pause {
            pause.reached.notify_one();
            pause.resume.notified().await;
        }
        // Long enough for the other workers' batches to overlap this one.
        tokio::time::sleep(Duration::from_millis(2)).await;
        if self.fail_write.swap(false, Ordering::SeqCst) {
            return Err(failure());
        }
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
        "SELECT position FROM feed_cursors WHERE tenant = $1 AND project = $2 AND consumer = $3",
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
        "SELECT owner FROM feed_cursors WHERE tenant = $1 AND project = $2 AND consumer = $3",
    )
    .bind(TENANT)
    .bind(project)
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

async fn epoch(pool: &PgPool, project: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT epoch FROM feed_cursors WHERE tenant = $1 AND project = $2 AND consumer = $3",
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

/// Gives the project's cursor to `owner` for a minute, as a claim by that
/// worker would once the lease on it had lapsed.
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

/// How many cursors have rows of their project still to read.
async fn cursors_behind(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM feed_cursors c
         WHERE c.consumer = $1
         AND c.position <
             COALESCE((SELECT max(r.sequence) FROM resources r
                 WHERE r.tenant = c.tenant AND r.project = c.project), 0)",
    )
    .bind(CONSUMER)
    .fetch_one(pool)
    .await
}

async fn one_pass<Engine: SearchEngine + 'static>(worker: &Arc<Indexing<Engine>>) -> usize {
    pass(worker).await.expect("a pass")
}

/// A batch moves its cursor to its last row and ends its lease. A cursor
/// leased to another worker, or that another worker is claiming, is left
/// alone, and a pass with nothing to read claims nothing.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_moves_its_cursor_and_ends_its_lease(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 5).await?;
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 10);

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

/// A worker whose lease lapsed mid-batch, and whose cursor another worker
/// has claimed since, acknowledges nothing: the cursor stays where the other
/// worker put it and none of the batch's failures are parked. Nor does the
/// old lease renew or release the cursor, even for the same worker.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_worker_whose_lease_lapsed_acknowledges_nothing(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let rows = write_patients(&pool, "project-a", 6).await?;

    // Worker A claims the cursor, reads a batch and stops indexing it.
    let slow = Arc::new(RecordingEngine {
        fail_first_row: true,
        ..RecordingEngine::paused()
    });
    let a = worker(&pool, slow.clone(), "worker-a", LEASE_DURATION, 2, 10);
    let first = {
        let a = a.clone();
        tokio::spawn(async move { one_pass(&a).await })
    };
    slow.pause().reached.notified().await;

    // A's lease lapses, and worker B indexes that batch and the next.
    lapse(&pool).await?;
    let fast = Arc::new(RecordingEngine::default());
    let b = worker(&pool, fast.clone(), "worker-b", LEASE_DURATION, 2, 10);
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

/// A batch that fails before anything reaches the search index gives its
/// lease back, so the project can be retried at once. One that fails in the
/// write keeps it until it lapses, leaving a write the search backend may
/// still be making time to land before another worker writes the project.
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
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 10);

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

/// Runs three workers over three projects while they are written to, until
/// every cursor has reached the end of its project, and returns the rows
/// the workers' engines received and the rows written. With `lapsing`,
/// every lease held is ended every few milliseconds, so that workers keep
/// taking projects from each other mid-batch.
async fn index_concurrently(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
    lapsing: bool,
) -> sqlx::Result<(Vec<Received>, Vec<Received>)> {
    let pool = pool_options
        .max_connections(20)
        .connect_with(connect_options)
        .await?;
    let projects = ["project-a", "project-b", "project-c"];
    create_projects(&pool, &projects).await?;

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

    // A cursor only ever moves forward, whoever moves it.
    let watching = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut last: HashMap<String, i64> = HashMap::new();
            loop {
                let positions: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT project, position FROM feed_cursors WHERE consumer = $1",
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
        })
    };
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
    let (received, mut all) = index_concurrently(pool_options, connect_options, false).await?;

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

/// The same with leases that keep lapsing mid-batch. A batch may then reach
/// the search index from two workers, which the index has to tell apart, but
/// no row is missed, only the lease that holds a cursor moves it, and every
/// cursor reaches the end of its project.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn workers_whose_leases_lapse_still_index_every_row(
    pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) -> sqlx::Result<()> {
    let (received, all) = index_concurrently(pool_options, connect_options, true).await?;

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

/// One process that indexes into the PG search index, `batch_size` rows of
/// a project at a time.
fn pg_worker(pool: &PgPool, owner: &str, batch_size: u64) -> Arc<Indexing<SearchEngineBackend>> {
    worker(pool, pg_engine(pool), owner, LEASE_DURATION, batch_size, 10)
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
        .len()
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
/// then the environment over it.
fn settings() -> Result<WorkerEnvironment, figment::Error> {
    use figment::providers::{Env, Format as _, Toml};
    figment::Figment::new()
        .merge(Toml::file("haste.toml"))
        .merge(Env::prefixed("HASTE_"))
        .extract()
}

/// How many projects a pass claims is read under its name and under the one
/// it had before, from the file and from the environment.
#[test]
fn project_concurrency_is_read_under_either_name() {
    figment::Jail::expect_with(|jail| {
        jail.clear_env();
        assert_eq!(settings()?.project_concurrency, Some(10));

        for name in ["project_concurrency", "tenant_concurrency"] {
            jail.create_file("haste.toml", &format!("{name} = 4"))?;
            assert_eq!(settings()?.project_concurrency, Some(4), "{name}");
        }
        jail.create_file("haste.toml", "")?;

        for name in ["HASTE_PROJECT_CONCURRENCY", "HASTE_TENANT_CONCURRENCY"] {
            jail.clear_env();
            jail.set_env(name, 6);
            assert_eq!(settings()?.project_concurrency, Some(6), "{name}");
        }
        Ok(())
    });
}

/// Both names at once say two things about one setting, so the worker does
/// not start.
#[test]
fn project_concurrency_under_both_names_is_refused() {
    figment::Jail::expect_with(|jail| {
        jail.clear_env();
        jail.create_file("haste.toml", "project_concurrency = 4")?;
        jail.set_env("HASTE_TENANT_CONCURRENCY", 6);
        let error = settings().err().expect("refused").to_string();
        assert!(
            error.contains("duplicate field `project_concurrency`"),
            "{error}"
        );
        Ok(())
    });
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

/// A batch that ends in a row that does not decode moves the cursor to
/// that row, and a batch of nothing but such rows is acknowledged though
/// the search engine is given no row of it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_of_rows_that_do_not_decode_is_acknowledged(pool: PgPool) -> sqlx::Result<()> {
    create_projects(&pool, &["project-a"]).await?;
    let first = write(&pool, "project-a", "Patient", "first", "create").await?;
    let mut undecodable = Vec::new();
    for id in ["one", "two", "three"] {
        undecodable.push(write_undecodable(&pool, "project-a", id).await?);
    }
    let engine = Arc::new(RecordingEngine::default());
    let a = worker(&pool, engine.clone(), "worker-a", LEASE_DURATION, 2, 10);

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
