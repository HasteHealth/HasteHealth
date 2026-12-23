//! Integration tests for `register_sequence_transaction` and `max_safe_seq`
//! (see `../migrations/sql/repository/20260911202548_sequence_fn_improvements.sql`),
//! and for the two reads of one resource type from the sequence: what stood
//! at a sequence, and what was written in a range of it.
//!
//! Requires a reachable Postgres instance, e.g. `docker-services-compose.yml`'s
//! `postgres` service, with `DATABASE_URL` set to an admin-capable connection
//! string (`sqlx::test` creates and drops an ephemeral database per test):
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health cargo test -p haste-repository
//! ```

use haste_fhir_model::AnyResourceType;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    fhir::FHIRRepository,
    pg::PGConnection,
    sequence::{ResourcePollingValue, ResourceSequential},
    types::FHIRMethod,
};
use sqlx::PgPool;

/// A sequence that has never had `nextval()` called on it has
/// `pg_sequence_last_value(...) = NULL`. Registering against it must not
/// error, and must report position 0 rather than propagating the NULL into
/// `pg_advisory_xact_lock_shared`, which would silently take no lock.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn register_on_unused_sequence_returns_zero_without_error(pool: PgPool) -> sqlx::Result<()> {
    let mut conn = pool.acquire().await?;

    sqlx::query("BEGIN").execute(&mut *conn).await?;
    let registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("resources_sequence_seq")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("COMMIT").execute(&mut *conn).await?;

    assert_eq!(registered, 0);
    Ok(())
}

/// Basic contract sanity: after the sequence has advanced, registering
/// reports the current last_value, matching the pre-existing behavior.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn register_returns_current_last_value(pool: PgPool) -> sqlx::Result<()> {
    sqlx::query("CREATE SEQUENCE test_basic_seq")
        .execute(&pool)
        .await?;
    for _ in 0..3 {
        sqlx::query("SELECT nextval('test_basic_seq')")
            .execute(&pool)
            .await?;
    }

    let mut conn = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *conn).await?;
    let registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("test_basic_seq")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("COMMIT").execute(&mut *conn).await?;

    assert_eq!(registered, 3);
    Ok(())
}

/// Both functions resolve the sequence name via a `regclass` cast, so a
/// nonexistent name must still fail loudly (just via Postgres's native
/// undefined_table error rather than the old hand-rolled RAISE).
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn missing_sequence_raises_error(pool: PgPool) -> sqlx::Result<()> {
    let register_err = sqlx::query("SELECT register_sequence_transaction('does_not_exist_seq')")
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(register_err.to_string().contains("does not exist"));

    let max_safe_err = sqlx::query("SELECT max_safe_seq('does_not_exist_seq')")
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(max_safe_err.to_string().contains("does not exist"));

    Ok(())
}

/// The core end-to-end contract: a writer that has registered but not
/// committed must stay excluded from `max_safe_seq` even though the raw
/// sequence value has already moved past it, and the watermark must catch
/// up once that writer commits (releasing its advisory locks).
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn max_safe_seq_excludes_uncommitted_writer_then_catches_up_after_commit(
    pool: PgPool,
) -> sqlx::Result<()> {
    sqlx::query("CREATE SEQUENCE test_visibility_seq")
        .execute(&pool)
        .await?;

    let mut writer = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *writer).await?;
    let registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("test_visibility_seq")
        .fetch_one(&mut *writer)
        .await?;
    assert_eq!(registered, 0);

    // Simulate the write that follows registration: the sequence advances,
    // but the transaction is still open.
    sqlx::query("SELECT nextval('test_visibility_seq')")
        .execute(&mut *writer)
        .await?;

    let safe_while_open: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_visibility_seq")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        safe_while_open, 0,
        "the uncommitted writer's row must not be considered safe yet"
    );

    sqlx::query("COMMIT").execute(&mut *writer).await?;

    let safe_after_commit: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_visibility_seq")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        safe_after_commit, 1,
        "once the writer commits and releases its locks, the watermark should catch up to last_value"
    );

    Ok(())
}

/// With multiple concurrent registrants, `max_safe_seq` must report the
/// lowest (oldest) still-open registration, not just any of them.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn max_safe_seq_reports_minimum_across_concurrent_registrants(
    pool: PgPool,
) -> sqlx::Result<()> {
    sqlx::query("CREATE SEQUENCE test_multi_seq")
        .execute(&pool)
        .await?;

    let mut writer_a = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *writer_a).await?;
    let a_registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("test_multi_seq")
        .fetch_one(&mut *writer_a)
        .await?;
    sqlx::query("SELECT nextval('test_multi_seq')")
        .execute(&mut *writer_a)
        .await?;
    assert_eq!(a_registered, 0);

    let mut writer_b = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *writer_b).await?;
    let b_registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("test_multi_seq")
        .fetch_one(&mut *writer_b)
        .await?;
    sqlx::query("SELECT nextval('test_multi_seq')")
        .execute(&mut *writer_b)
        .await?;
    assert_eq!(b_registered, 1);

    let safe_both_open: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_multi_seq")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        safe_both_open, 0,
        "must report the oldest open registration"
    );

    sqlx::query("COMMIT").execute(&mut *writer_a).await?;

    let safe_a_committed: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_multi_seq")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        safe_a_committed, 1,
        "with A committed, the watermark should advance to B's still-open registration"
    );

    sqlx::query("COMMIT").execute(&mut *writer_b).await?;

    let safe_all_committed: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_multi_seq")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        safe_all_committed, 2,
        "with nobody registered, falls back to the current sequence value"
    );

    Ok(())
}

/// `max_safe_seq` must only aggregate the *shared* bigint advisory locks
/// taken by `register_sequence_transaction`. An unrelated EXCLUSIVE bigint
/// advisory lock held by the same backend -- e.g. the rate limiter's
/// `pg_advisory_xact_lock(hashtext(key))` -- has the identical
/// (locktype='advisory', objsubid=1) shape and must be excluded via the
/// `mode = 'ShareLock'` filter, or it would corrupt the MIN computation.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn max_safe_seq_ignores_exclusive_advisory_locks_on_same_backend(
    pool: PgPool,
) -> sqlx::Result<()> {
    sqlx::query("CREATE SEQUENCE test_exclusive_seq")
        .execute(&pool)
        .await?;

    let mut writer = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *writer).await?;
    let registered: i64 = sqlx::query_scalar("SELECT register_sequence_transaction($1)")
        .bind("test_exclusive_seq")
        .fetch_one(&mut *writer)
        .await?;
    assert_eq!(registered, 0);

    // A deliberately tiny key: if the mode filter were missing, this would
    // win the MIN() and get reported instead of the real registration.
    sqlx::query("SELECT pg_advisory_xact_lock(-999999999999)")
        .execute(&mut *writer)
        .await?;

    let safe: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_exclusive_seq")
        .fetch_one(&pool)
        .await?;

    assert_eq!(
        safe, 0,
        "the unrelated exclusive lock must not affect the reported watermark"
    );

    Ok(())
}

/// Regression test for the fixed 2^32 overflow bug: the old query assumed
/// the bigint-form advisory lock always decomposes with `classid = 0`,
/// which only held while the registered value stayed under 2^32. The fixed
/// query reconstructs the full 64-bit key from `classid`/`objid`, so it
/// must correctly recover values past that boundary.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn max_safe_seq_reconstructs_values_past_2_32(pool: PgPool) -> sqlx::Result<()> {
    sqlx::query("CREATE SEQUENCE test_overflow_seq")
        .execute(&pool)
        .await?;

    const BIG_VAL: i64 = 5_000_000_000; // > 2^32 (4_294_967_296)

    let mut writer = pool.acquire().await?;
    sqlx::query("BEGIN").execute(&mut *writer).await?;
    // Mirror register_sequence_transaction's two locks directly, so we can
    // control the registered value without actually calling nextval() five
    // billion times.
    sqlx::query("SELECT pg_try_advisory_xact_lock_shared(('test_overflow_seq'::regclass)::int, 0)")
        .execute(&mut *writer)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock_shared($1::bigint)")
        .bind(BIG_VAL)
        .execute(&mut *writer)
        .await?;

    let safe: i64 = sqlx::query_scalar("SELECT max_safe_seq($1)")
        .bind("test_overflow_seq")
        .fetch_one(&pool)
        .await?;

    assert_eq!(safe, BIG_VAL);
    Ok(())
}

const TENANT: &str = "tenant";

fn tenant() -> TenantId {
    TenantId::new(TENANT.to_string()).unwrap()
}

fn project(id: &str) -> ProjectId {
    ProjectId::new(id.to_string()).unwrap()
}

async fn projects(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(TENANT)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, 'one', 'r4'), ($1, 'two', 'r4')",
    )
    .bind(TENANT)
    .execute(pool)
    .await?;
    Ok(())
}

/// Writes version `version` of the `resource_type` with `id` to `project`,
/// and returns the row's sequence.
async fn write(
    pool: &PgPool,
    project: &str,
    method: FHIRMethod,
    resource_type: &str,
    id: &str,
    version: &str,
) -> sqlx::Result<i64> {
    let resource = format!(
        r#"{{"resourceType":"{resource_type}","id":"{id}","meta":{{"versionId":"{version}","lastUpdated":"2026-01-01T00:00:00Z"}}}}"#
    );
    sqlx::query_scalar(
        r"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
            VALUES ($1, $2, 'test', 'Membership', 'r4', $3::jsonb, 'POST', $4)
            RETURNING sequence
        ",
    )
    .bind(TENANT)
    .bind(project)
    .bind(resource)
    .bind(method)
    .fetch_one(pool)
    .await
}

fn versions(rows: &[ResourcePollingValue]) -> Vec<&str> {
    rows.iter().map(|row| row.version_id.as_str()).collect()
}

/// The sequence of each write, by its version.
struct Written {
    a1: i64,
    b1: i64,
    a2: i64,
    b2: i64,
    b3: i64,
}

/// Organization `a` is created and updated. `b` is created, deleted and
/// created again. Around them: a Patient with the id of one, and one of
/// another project.
async fn written(pool: &PgPool) -> sqlx::Result<Written> {
    projects(pool).await?;
    let a1 = write(pool, "one", FHIRMethod::Create, "Organization", "a", "a1").await?;
    write(pool, "one", FHIRMethod::Create, "Patient", "a", "p1").await?;
    let b1 = write(pool, "one", FHIRMethod::Create, "Organization", "b", "b1").await?;
    write(
        pool,
        "two",
        FHIRMethod::Create,
        "Organization",
        "a",
        "other",
    )
    .await?;
    let a2 = write(pool, "one", FHIRMethod::Update, "Organization", "a", "a2").await?;
    let b2 = write(pool, "one", FHIRMethod::Delete, "Organization", "b", "b2").await?;
    let b3 = write(pool, "one", FHIRMethod::Create, "Organization", "b", "b3").await?;
    Ok(Written { a1, b1, a2, b2, b3 })
}

/// Of each resource the latest version at or below the sequence, in
/// sequence order, without the ones that version deleted.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn what_stood_at_a_sequence(pool: PgPool) -> sqlx::Result<()> {
    let at = written(&pool).await?;
    let repo = PGConnection::pool(pool);
    let (tenant, project) = (tenant(), project("one"));

    for (sequence, stood) in [
        (at.a1 - 1, vec![]),
        (at.a1, vec!["a1"]),
        (at.b1, vec!["a1", "b1"]),
        (at.a2, vec!["b1", "a2"]),
        (at.b2, vec!["a2"]),
        (at.b3, vec!["a2", "b3"]),
        (i64::MAX, vec!["a2", "b3"]),
    ] {
        let rows = repo
            .latest_versions_of_type_as_of(
                &tenant,
                &project,
                &AnyResourceType::Organization,
                sequence,
            )
            .await
            .unwrap();
        assert_eq!(versions(&rows), stood, "as of {sequence}");
        assert!(
            rows.iter()
                .all(|row| row.resource_type == AnyResourceType::Organization),
            "as of {sequence}"
        );
    }
    Ok(())
}

/// Every write above `after` up to `up_to`, deletes among them.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn what_was_written_in_a_range(pool: PgPool) -> sqlx::Result<()> {
    let at = written(&pool).await?;
    let repo = PGConnection::pool(pool);
    let (tenant, project) = (tenant(), project("one"));

    for (after, up_to, expected) in [
        (0, i64::MAX, vec!["a1", "b1", "a2", "b2", "b3"]),
        (at.a1, at.b2, vec!["b1", "a2", "b2"]),
        (at.b1, at.a2, vec!["a2"]),
        (at.a2, at.a2, vec![]),
        (at.b3, i64::MAX, vec![]),
    ] {
        let rows = repo
            .writes_of_type(
                &tenant,
                &project,
                &AnyResourceType::Organization,
                after,
                up_to,
            )
            .await
            .unwrap();
        assert_eq!(versions(&rows), expected, "above {after} up to {up_to}");
    }

    let deleted = repo
        .writes_of_type(
            &tenant,
            &project,
            &AnyResourceType::Organization,
            at.a2,
            at.b2,
        )
        .await
        .unwrap();
    assert!(matches!(deleted[0].fhir_method, FHIRMethod::Delete));
    assert_eq!(deleted[0].sequence, at.b2);
    Ok(())
}

/// Both read on a transaction's own connection, as a reader that holds one
/// needs them to, and see what it has written.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn both_read_on_a_transaction(pool: PgPool) -> sqlx::Result<()> {
    let at = written(&pool).await?;
    let repo = PGConnection::pool(pool);
    let (tenant, project) = (tenant(), project("one"));
    let transaction = repo.transaction(false).await.unwrap();

    let stood = transaction
        .latest_versions_of_type_as_of(&tenant, &project, &AnyResourceType::Organization, at.b3)
        .await
        .unwrap();
    assert_eq!(versions(&stood), ["a2", "b3"]);
    let wrote = transaction
        .writes_of_type(
            &tenant,
            &project,
            &AnyResourceType::Organization,
            at.b2,
            at.b3,
        )
        .await
        .unwrap();
    assert_eq!(versions(&wrote), ["b3"]);

    transaction.rollback().await.unwrap();
    Ok(())
}
