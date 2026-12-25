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
    sequence::{
        ReadLimit, ResourcePollingValue, ResourceSequential, SLOTS, SequenceRow, UndecodedRow,
        sequence_of,
    },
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

fn decoded(row: &SequenceRow) -> &ResourcePollingValue {
    row.as_ref().expect("the row decodes")
}

fn versions(rows: &[SequenceRow]) -> Vec<&str> {
    rows.iter()
        .map(|row| decoded(row).version_id.as_str())
        .collect()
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
                .all(|row| decoded(row).resource_type == AnyResourceType::Organization),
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
    assert!(matches!(
        decoded(&deleted[0]).fhir_method,
        FHIRMethod::Delete
    ));
    assert_eq!(decoded(&deleted[0]).sequence, at.b2);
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

/// A read of the sequence stops at whichever of its limits it meets first.
/// A row is read while the rows before it are below the byte limit: the
/// first row whatever its size, and the row that reaches the limit. The
/// read says how many bytes it holds, and another project's rows count for
/// nothing.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_read_stops_at_its_rows_or_its_bytes(pool: PgPool) -> sqlx::Result<()> {
    projects(&pool).await?;
    for n in 0..6 {
        let (id, version) = (format!("o{n}"), format!("v{n}"));
        write(
            &pool,
            "one",
            FHIRMethod::Create,
            "Organization",
            &id,
            &version,
        )
        .await?;
        write(
            &pool,
            "two",
            FHIRMethod::Create,
            "Organization",
            &id,
            &version,
        )
        .await?;
    }
    let sizes: Vec<i32> = sqlx::query_scalar(
        "SELECT pg_column_size(resource) FROM resources
         WHERE tenant = $1 AND project = 'one' ORDER BY sequence",
    )
    .bind(TENANT)
    .fetch_all(&pool)
    .await?;
    let sizes: Vec<u64> = sizes
        .into_iter()
        .map(i32::unsigned_abs)
        .map(u64::from)
        .collect();
    let repo = PGConnection::pool(pool.clone());
    let (tenant, project) = (tenant(), project("one"));
    let read = async |most: ReadLimit| {
        let chunk = repo
            .get_sequence(&tenant, &project, None, 0, i64::MAX, most)
            .await
            .unwrap();
        (versions(&chunk.rows).join(" "), chunk.bytes)
    };

    let all: u64 = sizes.iter().sum();
    assert_eq!(
        read(ReadLimit::rows(100)).await,
        ("v0 v1 v2 v3 v4 v5".to_owned(), all)
    );
    assert_eq!(
        read(ReadLimit::rows(2)).await,
        ("v0 v1".to_owned(), sizes[0] + sizes[1])
    );

    // The first row alone, though it is larger than the limit.
    let bytes = |bytes| ReadLimit { rows: 100, bytes };
    assert_eq!(read(bytes(1)).await, ("v0".to_owned(), sizes[0]));
    assert_eq!(read(bytes(sizes[0])).await, ("v0".to_owned(), sizes[0]));
    // One byte short of three rows: the third is read, and no fourth.
    let three = sizes[0] + sizes[1] + sizes[2];
    assert_eq!(read(bytes(three - 1)).await, ("v0 v1 v2".to_owned(), three));
    assert_eq!(read(bytes(three)).await, ("v0 v1 v2".to_owned(), three));
    assert_eq!(
        read(bytes(three + 1)).await,
        ("v0 v1 v2 v3".to_owned(), three + sizes[3])
    );
    // Whichever is met first.
    assert_eq!(
        read(ReadLimit {
            rows: 2,
            bytes: three,
        })
        .await,
        ("v0 v1".to_owned(), sizes[0] + sizes[1])
    );
    Ok(())
}

/// A row whose body is not a resource of its type, and one whose type no
/// release has, are returned in their places as rows that did not decode,
/// with what identifies them. The rows around them are read as ever.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_row_that_does_not_decode_is_returned_in_its_place(pool: PgPool) -> sqlx::Result<()> {
    projects(&pool).await?;
    let first = write(&pool, "one", FHIRMethod::Create, "Organization", "a", "a1").await?;
    let body: i64 = sqlx::query_scalar(
        r#"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
            VALUES ($1, 'one', 'test', 'Membership', 'r4',
                '{"resourceType":"Organization","id":"a","name":["not","text"],
                  "meta":{"versionId":"a2","lastUpdated":"2026-01-01T00:00:00Z"}}'::jsonb,
                'PUT', 'update')
            RETURNING sequence
        "#,
    )
    .bind(TENANT)
    .fetch_one(&pool)
    .await?;
    let unknown = write(&pool, "one", FHIRMethod::Create, "NoSuchType", "n", "n1").await?;
    let last = write(&pool, "one", FHIRMethod::Create, "Organization", "b", "b1").await?;
    let repo = PGConnection::pool(pool.clone());
    let (tenant, project) = (tenant(), project("one"));

    let rows = repo
        .get_sequence(&tenant, &project, None, 0, i64::MAX, ReadLimit::rows(100))
        .await
        .unwrap()
        .rows;
    assert_eq!(
        rows.iter().map(sequence_of).collect::<Vec<_>>(),
        [first, body, unknown, last]
    );
    assert_eq!(versions(&[rows[0].clone(), rows[3].clone()]), ["a1", "b1"]);
    let undecoded: Vec<&UndecodedRow> = rows.iter().filter_map(|row| row.as_ref().err()).collect();
    assert_eq!(
        undecoded
            .iter()
            .map(|row| (
                row.resource_type.as_str(),
                row.id.as_ref(),
                row.version_id.as_str(),
                row.fhir_method.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("Organization", "a", "a2", "update"),
            ("NoSuchType", "n", "n1", "create")
        ]
    );

    // The reason says where the body stopped decoding, in the body as the
    // database writes it as text, and holds no part of it: here the list
    // that is not a name starts at the next byte.
    let stops_at: i32 = sqlx::query_scalar(
        r#"SELECT position('["not", "text"]' IN resource::text) - 1
           FROM resources WHERE sequence = $1"#,
    )
    .bind(body)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        undecoded[0].error,
        format!(
            "the body is not a resource of its type as this server reads it: \
             it stops at line 1 column {stops_at} of the body as JSON text"
        )
    );
    assert_eq!(
        undecoded[1].error,
        "no FHIR release of this server has the row's resource type"
    );

    // A type's rows hold none of another type: only the body can fail.
    let wrote = repo
        .writes_of_type(
            &tenant,
            &project,
            &AnyResourceType::Organization,
            0,
            i64::MAX,
        )
        .await
        .unwrap();
    assert_eq!(
        wrote.iter().map(sequence_of).collect::<Vec<_>>(),
        [first, body, last]
    );
    assert!(wrote[0].is_ok() && wrote[1].is_err() && wrote[2].is_ok());

    // Organization `a` stands at the version that does not decode.
    let stood = repo
        .latest_versions_of_type_as_of(&tenant, &project, &AnyResourceType::Organization, i64::MAX)
        .await
        .unwrap();
    assert_eq!(
        stood.iter().map(sequence_of).collect::<Vec<_>>(),
        [body, last]
    );
    assert!(stood[0].is_err() && stood[1].is_ok());
    Ok(())
}

/// A row stored as a FHIR version this server has no model of is not one
/// row that does not decode: the server is the wrong one for the project,
/// and the read fails so that the project waits for one that has it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_row_of_a_version_the_server_lacks_fails_the_read(pool: PgPool) -> sqlx::Result<()> {
    projects(&pool).await?;
    write(&pool, "one", FHIRMethod::Create, "Organization", "a", "a1").await?;
    sqlx::query(
        r#"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
            VALUES ($1, 'one', 'test', 'Membership', 'r4b',
                '{"resourceType":"Organization","id":"b",
                  "meta":{"versionId":"b1","lastUpdated":"2026-01-01T00:00:00Z"}}'::jsonb,
                'POST', 'create')
        "#,
    )
    .bind(TENANT)
    .execute(&pool)
    .await?;
    let repo = PGConnection::pool(pool);

    let read = repo
        .get_sequence(
            &tenant(),
            &project("one"),
            None,
            0,
            i64::MAX,
            ReadLimit::rows(100),
        )
        .await;
    assert!(read.is_err());
    Ok(())
}

/// A read of a slot returns that slot's rows and no other's, in sequence
/// order and within the bounds given: the slots of a project hold every one
/// of its rows once, and every version of a resource is in one slot.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_slot_is_read_alone_and_in_order(pool: PgPool) -> sqlx::Result<()> {
    projects(&pool).await?;
    let mut sequences = Vec::new();
    for version in 0..3 {
        for n in 0..40 {
            let (resource_type, deletes) = match n % 3 {
                0 => ("Organization", false),
                1 => ("Patient", false),
                _ => ("Patient", true),
            };
            let method = || {
                if deletes {
                    FHIRMethod::Delete
                } else {
                    FHIRMethod::Update
                }
            };
            let (id, version) = (format!("r{n}"), format!("r{n}-v{version}"));
            sequences.push(write(&pool, "one", method(), resource_type, &id, &version).await?);
            write(&pool, "two", method(), resource_type, &id, &version).await?;
        }
    }
    let repo = PGConnection::pool(pool.clone());
    let (tenant, project) = (tenant(), project("one"));
    let (first, last) = (sequences[0], sequences[sequences.len() - 1]);

    let mut read = Vec::new();
    let mut slot_of = std::collections::HashMap::new();
    for slot in 0..SLOTS {
        let rows = repo
            .get_sequence(
                &tenant,
                &project,
                Some(slot),
                0,
                i64::MAX,
                ReadLimit::rows(1000),
            )
            .await
            .unwrap()
            .rows;
        assert!(rows.is_sorted_by_key(sequence_of), "slot {slot} in order");
        for row in &rows {
            let row = decoded(row);
            assert_eq!(row.project.as_ref(), "one");
            let resource = (
                row.resource_type.as_ref().to_owned(),
                row.id.as_ref().to_owned(),
            );
            assert_eq!(
                *slot_of.entry(resource).or_insert(slot),
                slot,
                "every version of a resource is in one slot"
            );
            read.push(row.sequence);
        }

        // Above the first row up to the one before the last, two at a time.
        let bounded = repo
            .get_sequence(
                &tenant,
                &project,
                Some(slot),
                first.cast_unsigned(),
                last - 1,
                ReadLimit::rows(2),
            )
            .await
            .unwrap()
            .rows;
        let expected: Vec<i64> = rows
            .iter()
            .map(sequence_of)
            .filter(|sequence| (first + 1..last).contains(sequence))
            .take(2)
            .collect();
        assert_eq!(
            bounded.iter().map(sequence_of).collect::<Vec<_>>(),
            expected,
            "slot {slot} within bounds"
        );
    }
    read.sort_unstable();
    assert_eq!(read, sequences, "every row of the project in one slot");
    assert!(
        slot_of
            .values()
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 16,
        "the resources spread over the slots"
    );
    Ok(())
}

/// A resource's slot is the low six bits of the first byte of the SHA-256
/// of `<type>/<id>` as UTF-8. Cursors and an index hold it, so it must
/// never come out as another number: these are the values it had when the
/// index was first built.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_resources_slot_never_changes(pool: PgPool) -> sqlx::Result<()> {
    let slots = [
        ("Patient", "abc", 41),
        ("Observation", "abc", 26),
        ("Patient", r"a\b", 36),
        ("Patient", "é", 60),
        ("Patient", "7f3a9c1e-2b4d-4e6f-8a1b-3c5d7e9f0a2b", 12),
    ];
    for (resource_type, id, slot) in slots {
        let read: i32 = sqlx::query_scalar("SELECT resource_slot($1, $2)")
            .bind(resource_type)
            .bind(id)
            .fetch_one(&pool)
            .await?;
        assert_eq!(read, slot, "{resource_type}/{id}");
        assert!((0..i32::from(SLOTS)).contains(&read));
    }
    Ok(())
}
