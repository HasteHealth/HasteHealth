//! Writes outside a transaction and the watermark a sequence consumer reads.
//!
//! Such a write registers with the sequence guard and inserts its row in one
//! statement. A consumer (the search indexer) holds a position in
//! `resources.sequence`, reads `max_safe_sequence` and then the rows up to
//! it, and never goes back, so a row that commits at or below a watermark
//! already handed out is never seen. These tests check that no write can do
//! that.
//!
//! Requires a reachable Postgres instance, see `version_read.rs`.

use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, TenantId, UserRole,
    claims::{SubscriptionTier, UserTokenClaims},
    scopes::Scopes,
};
use haste_repository::{
    fhir::FHIRRepository,
    pg::{BEGIN_REGISTERED, PGConnection},
    sequence::{ReadLimit, ResourceSequential, sequence_of},
    types::SupportedFHIRVersions,
};
use sqlx::PgPool;
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const TENANT: &str = "tenant";

fn tenant() -> TenantId {
    TenantId::new(TENANT.to_string()).unwrap()
}

fn project(id: &str) -> ProjectId {
    ProjectId::new(id.to_string()).unwrap()
}

fn claims() -> UserTokenClaims {
    UserTokenClaims {
        sub: AuthorId::new("tester".to_string()),
        exp: 0,
        aud: "test".to_string(),
        user_role: UserRole::Member,
        project: None,
        tenant: tenant(),
        subscription_tier: SubscriptionTier::Free,
        scope: Scopes(vec![]),
        fhir_user: None,
        patient: None,
        encounter: None,
        client_id: None,
        user_id: AuthorId::new("tester".to_string()),
        resource_type: AuthorKind::Membership,
        membership: None,
        fhir_version: SupportedFHIRVersions::R4,
    }
}

fn patient() -> Resource {
    FHIRRelease::R4
        .parse(AnyResourceType::Patient, br#"{"resourceType":"Patient"}"#)
        .unwrap()
}

async fn seed(pool: &PgPool, projects: &[&str]) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(TENANT)
        .execute(pool)
        .await?;
    for project in projects {
        sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4')")
            .bind(TENANT)
            .bind(project)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// The last value `resources_sequence_seq` handed out.
async fn last_sequence_value(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(pg_sequence_last_value('resources_sequence_seq'), 0)")
        .fetch_one(pool)
        .await
}

/// The sequences a consumer at `position` reads from `project` up to `safe`.
async fn consumed(repo: &PGConnection, project: &ProjectId, position: i64, safe: i64) -> Vec<i64> {
    repo.get_sequence(
        &tenant(),
        project,
        None,
        position.cast_unsigned(),
        safe,
        ReadLimit::rows(100),
    )
    .await
    .unwrap()
    .rows
    .iter()
    .map(sequence_of)
    .collect()
}

/// A write is stopped after its row took a sequence value and before it
/// commits (its foreign key check waits on a lock this test holds). Until it
/// commits, its registration is in `pg_locks` below its row, the watermark
/// stays below its row, and a consumer is not handed the later row another
/// write committed meanwhile. Reading that later row is how a consumer would
/// skip the earlier one for good.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_watermark_stays_below_a_write_until_it_commits(pool: PgPool) -> sqlx::Result<()> {
    seed(&pool, &["held", "free"]).await?;
    let repo = PGConnection::pool(pool.clone());
    let (held, free) = (project("held"), project("free"));

    // A committed row, so the consumer has a position to stand on.
    repo.create(
        &tenant(),
        &free,
        &claims(),
        &SupportedFHIRVersions::R4,
        patient(),
    )
    .await
    .unwrap();
    let position = last_sequence_value(&pool).await?;
    assert_eq!(repo.max_safe_sequence().await.unwrap(), position);

    // The foreign key check of a row in `held` takes a key share lock on the
    // project, which waits for this lock.
    let mut blocker = pool.begin().await?;
    sqlx::query("SELECT 1 FROM projects WHERE tenant = $1 AND id = 'held' FOR UPDATE")
        .bind(TENANT)
        .execute(&mut *blocker)
        .await?;

    let held_write = {
        let (repo, held) = (repo.clone(), held.clone());
        tokio::spawn(async move {
            repo.create(
                &tenant(),
                &held,
                &claims(),
                &SupportedFHIRVersions::R4,
                patient(),
            )
            .await
        })
    };

    // The check runs once the row is in the table, so a backend waiting on a
    // lock means the row has its sequence value.
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity \
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the write waits on the project's lock");
    let held_sequence = last_sequence_value(&pool).await?;
    assert_eq!(held_sequence, position + 1);

    // Its registration: one registrant in this database, registered below
    // the row.
    let registered: Vec<i64> = sqlx::query_scalar(
        "SELECT (classid::bigint << 32) | objid::bigint FROM pg_locks \
         WHERE locktype = 'advisory' AND objsubid = 1 AND mode = 'ShareLock' \
           AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(registered, vec![position]);
    assert!(repo.max_safe_sequence().await.unwrap() < held_sequence);

    // A later write commits while the first is still open.
    repo.create(
        &tenant(),
        &free,
        &claims(),
        &SupportedFHIRVersions::R4,
        patient(),
    )
    .await
    .unwrap();
    let free_sequence = last_sequence_value(&pool).await?;
    assert_eq!(free_sequence, held_sequence + 1);

    // The watermark holds below the open write, so the consumer is handed
    // neither row.
    let safe = repo.max_safe_sequence().await.unwrap();
    assert!(safe < held_sequence, "{safe} passed an open write");
    assert!(consumed(&repo, &free, position, safe).await.is_empty());
    assert!(consumed(&repo, &held, position, safe).await.is_empty());
    assert!(!held_write.is_finished());

    blocker.commit().await?;
    held_write.await.unwrap().unwrap();

    // Committed: the watermark covers both rows, in the order they were
    // written.
    let safe = repo.max_safe_sequence().await.unwrap();
    assert_eq!(safe, free_sequence);
    assert_eq!(
        consumed(&repo, &held, position, safe).await,
        vec![held_sequence]
    );
    assert_eq!(
        consumed(&repo, &free, position, safe).await,
        vec![free_sequence]
    );
    Ok(())
}

/// A write that fails after its row took a sequence value leaves no row and
/// no registration behind, so the watermark moves on past the value it used.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_failed_write_does_not_hold_the_watermark(pool: PgPool) -> sqlx::Result<()> {
    seed(&pool, &["kept"]).await?;
    let repo = PGConnection::pool(pool.clone());

    let failed = repo
        .create(
            &tenant(),
            &project("missing"),
            &claims(),
            &SupportedFHIRVersions::R4,
            patient(),
        )
        .await;
    assert!(failed.is_err(), "a row of a project that does not exist");
    let burned = last_sequence_value(&pool).await?;
    assert_eq!(burned, 1);

    let registrants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' \
           AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(registrants, 0);
    assert_eq!(repo.max_safe_sequence().await.unwrap(), burned);

    repo.create(
        &tenant(),
        &project("kept"),
        &claims(),
        &SupportedFHIRVersions::R4,
        patient(),
    )
    .await
    .unwrap();
    let safe = repo.max_safe_sequence().await.unwrap();
    assert_eq!(
        consumed(&repo, &project("kept"), 0, safe).await,
        vec![burned + 1]
    );
    Ok(())
}

/// Concurrent writes never fall behind the watermark: a consumer that reads
/// `max_safe_sequence` and then the rows up to it, as the indexer does, sees
/// every row.
///
/// Half the writers write to a project whose lock this test keeps taking, so
/// their rows stay open with a sequence value for milliseconds while the
/// other half commit rows above them and the consumer keeps polling. Without
/// that a write commits faster than the consumer polls on a fast disk, and
/// writers that never register pass this test too.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_consumer_sees_every_concurrent_write(pool: PgPool) -> sqlx::Result<()> {
    const WRITERS: usize = 6;
    const WRITES: usize = 300;

    seed(&pool, &["stalled", "free"]).await?;
    let repo = PGConnection::pool(pool.clone());

    let writers: Vec<_> = (0..WRITERS)
        .map(|writer| {
            let repo = repo.clone();
            let project = project(if writer % 2 == 0 { "stalled" } else { "free" });
            tokio::spawn(async move {
                let (tenant, claims) = (tenant(), claims());
                for write in 0..WRITES {
                    if write % 3 == 0 {
                        repo.update(
                            &tenant,
                            &project,
                            &claims,
                            &SupportedFHIRVersions::R4,
                            patient(),
                            "same",
                        )
                        .await
                        .unwrap();
                    } else {
                        repo.create(
                            &tenant,
                            &project,
                            &claims,
                            &SupportedFHIRVersions::R4,
                            patient(),
                        )
                        .await
                        .unwrap();
                    }
                }
            })
        })
        .collect();

    // Holds the lock the foreign key check of a row in `stalled` waits for,
    // a few milliseconds at a time.
    let written = Arc::new(AtomicBool::new(false));
    let staller = {
        let (pool, written) = (pool.clone(), written.clone());
        tokio::spawn(async move {
            let mut stalls = 0usize;
            while !written.load(Ordering::SeqCst) {
                let mut hold = pool.begin().await.unwrap();
                sqlx::query(
                    "SELECT 1 FROM projects WHERE tenant = $1 AND id = 'stalled' FOR UPDATE",
                )
                .bind(TENANT)
                .execute(&mut *hold)
                .await
                .unwrap();
                tokio::time::sleep(Duration::from_millis(3)).await;
                hold.commit().await.unwrap();
                stalls += 1;
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            stalls
        })
    };

    let done = Arc::new(AtomicBool::new(false));
    let consumer = {
        let (repo, pool, done) = (repo.clone(), pool.clone(), done.clone());
        tokio::spawn(async move {
            let mut seen = BTreeSet::new();
            let mut position = 0i64;
            loop {
                // Read before the watermark, so the last pass runs with every
                // write committed.
                let finished = done.load(Ordering::SeqCst);
                let safe = repo.max_safe_sequence().await.unwrap();
                let rows: Vec<i64> = sqlx::query_scalar(
                    "SELECT sequence FROM resources WHERE sequence > $1 AND sequence <= $2",
                )
                .bind(position)
                .bind(safe)
                .fetch_all(&pool)
                .await
                .unwrap();
                seen.extend(rows);
                position = position.max(safe);
                if finished {
                    return seen;
                }
            }
        })
    };

    for writer in writers {
        writer.await.unwrap();
    }
    written.store(true, Ordering::SeqCst);
    let stalls = staller.await.unwrap();
    done.store(true, Ordering::SeqCst);
    let seen = consumer.await.unwrap();
    assert!(stalls > 0, "no write was ever held open");

    let stored: BTreeSet<i64> = sqlx::query_scalar("SELECT sequence FROM resources")
        .fetch_all(&pool)
        .await?
        .into_iter()
        .collect();
    assert_eq!(stored.len(), WRITERS * WRITES);
    let missed: Vec<&i64> = stored.difference(&seen).collect();
    assert!(
        missed.is_empty(),
        "{} rows the consumer never saw: {missed:?}",
        missed.len()
    );
    Ok(())
}

/// What a write leaves in a `resources` row, besides the resource.
#[derive(Debug, PartialEq, sqlx::FromRow)]
struct StoredWrite {
    request_method: String,
    fhir_method: String,
    deleted: bool,
    author_id: String,
    author_type: String,
    tenant: String,
    project: String,
    sequence: i64,
}

/// A create, an update and a delete on a pool each store one row, with the
/// columns a write in a transaction stores, in the order they were made.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_pool_write_stores_one_row_per_request(pool: PgPool) -> sqlx::Result<()> {
    seed(&pool, &["project"]).await?;
    let repo = PGConnection::pool(pool.clone());
    let (tenant, project, claims) = (tenant(), project("project"), claims());

    repo.create(
        &tenant,
        &project,
        &claims,
        &SupportedFHIRVersions::R4,
        patient(),
    )
    .await
    .unwrap();
    repo.update(
        &tenant,
        &project,
        &claims,
        &SupportedFHIRVersions::R4,
        patient(),
        "updated",
    )
    .await
    .unwrap();
    repo.delete(
        &tenant,
        &project,
        &claims,
        &SupportedFHIRVersions::R4,
        patient(),
        "updated",
    )
    .await
    .unwrap();

    let stored: Vec<StoredWrite> = sqlx::query_as(
        "SELECT request_method::text, fhir_method::text, deleted, author_id, author_type, \
                tenant, project, sequence \
         FROM resources ORDER BY sequence",
    )
    .fetch_all(&pool)
    .await?;
    let expected: Vec<StoredWrite> = [
        ("POST", "create", false),
        ("PUT", "update", false),
        ("DELETE", "delete", true),
    ]
    .into_iter()
    .zip(1..)
    .map(
        |((request_method, fhir_method, deleted), sequence)| StoredWrite {
            request_method: request_method.to_string(),
            fhir_method: fhir_method.to_string(),
            deleted,
            author_id: "tester".to_string(),
            author_type: "Membership".to_string(),
            tenant: TENANT.to_string(),
            project: "project".to_string(),
            sequence,
        },
    )
    .collect();
    assert_eq!(stored, expected);

    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM resources ORDER BY sequence")
        .fetch_all(&pool)
        .await?;
    assert_eq!(ids[1..], ["updated", "updated"]);
    Ok(())
}

/// A transaction that registered holds the watermark back while it is open,
/// so it is one Postgres ends after a while. The limit is that transaction's
/// own: the connection's next one has none.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_registered_transaction_may_stay_open_for_a_minute(pool: PgPool) -> sqlx::Result<()> {
    let limit = "SELECT current_setting('transaction_timeout')";
    let mut conn = pool.acquire().await?;

    sqlx::raw_sql(BEGIN_REGISTERED).execute(&mut *conn).await?;
    let registered: String = sqlx::query_scalar(limit).fetch_one(&mut *conn).await?;
    assert_eq!(registered, "1min");

    sqlx::raw_sql("ROLLBACK").execute(&mut *conn).await?;
    let next: String = sqlx::query_scalar(limit).fetch_one(&mut *conn).await?;
    assert_eq!(next, "0");
    Ok(())
}
