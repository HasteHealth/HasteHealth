//! Tests of `haste_migrations::run`: sqlx migrations, some with a step.
//!
//! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops a database
//! per test):
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health cargo test -p haste-migrations
//! ```

use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_migrations::{Step, StepFuture};
use haste_server::config::ServerConfig;
use sqlx::{
    PgConnection, PgPool, SqlSafeStr,
    migrate::{Migration, MigrationType, Migrator},
};

/// A migration as sqlx reads it from a file `<version>_<name>.sql`.
fn migration(version: i64, name: &'static str, sql: &'static str, no_tx: bool) -> Migration {
    Migration::new(
        version,
        Cow::Owned(name.replace('_', " ")),
        MigrationType::Simple,
        sql.into_sql_str(),
        no_tx,
    )
}

/// Three migrations, each writing to `log` with its SQL. The second has a
/// step, [`fill_log`], whose SQL is `second`.
fn migrator_with(second: Migration) -> Migrator {
    Migrator::with_migrations(vec![
        migration(
            1,
            "create_log",
            "CREATE TABLE log (at serial, entry text NOT NULL); INSERT INTO log (entry) VALUES ('sql 1');",
            false,
        ),
        second,
        migration(
            3,
            "more",
            "INSERT INTO log (entry) VALUES ('sql 3');",
            false,
        ),
    ])
}

fn migrator() -> Migrator {
    migrator_with(migration(
        2,
        "fill_log",
        "-- The step fills the log.\nINSERT INTO log (entry) VALUES ('sql 2');",
        false,
    ))
}

/// What the steps are given: how often [`fill_log`] ran, and how it behaves.
#[derive(Default)]
struct Steps {
    runs: AtomicUsize,
    fail: AtomicBool,
    slow: bool,
}

fn failed(error: impl std::fmt::Display) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), error.to_string())
}

/// Writes to `log` and counts its runs; then fails, if asked to.
fn fill_log<'c>(connection: &'c mut PgConnection, steps: &'c Steps) -> StepFuture<'c> {
    Box::pin(async move {
        steps.runs.fetch_add(1, Ordering::SeqCst);
        if steps.slow {
            sqlx::query("SELECT pg_sleep(0.3)")
                .execute(&mut *connection)
                .await
                .map_err(failed)?;
        }
        sqlx::query("INSERT INTO log (entry) VALUES ('step 2')")
            .execute(&mut *connection)
            .await
            .map_err(failed)?;
        if steps.fail.load(Ordering::SeqCst) {
            return Err(failed("The step failed."));
        }
        Ok(())
    })
}

fn step(version: i64) -> Step<Steps> {
    Step {
        version,
        run: fill_log,
    }
}

async fn log(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT entry FROM log ORDER BY at")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The versions sqlx has recorded as applied, or `None` before it recorded
/// anything.
async fn applied(pool: &PgPool) -> Option<Vec<i64>> {
    let recorded: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(pool)
        .await
        .unwrap();
    if !recorded {
        return None;
    }
    Some(
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
            .fetch_all(pool)
            .await
            .unwrap(),
    )
}

#[sqlx::test(migrations = false)]
async fn a_step_runs_after_the_earlier_migrations_and_before_its_own_sql(pool: PgPool) {
    let steps = Steps::default();

    haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
        .await
        .unwrap();

    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
    assert_eq!(applied(&pool).await, Some(vec![1, 2, 3]));
}

#[sqlx::test(migrations = false)]
async fn a_step_runs_once_for_a_database(pool: PgPool) {
    let steps = Steps::default();

    for _ in 0..3 {
        haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
            .await
            .unwrap();
    }

    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
}

/// A database that has some of the migrations gets the rest, the step of the
/// one it lacks included.
#[sqlx::test(migrations = false)]
async fn a_database_part_migrated_gets_the_step_of_the_migration_it_lacks(pool: PgPool) {
    let steps = Steps::default();
    migrator().run_to(1, &pool).await.unwrap();

    haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
        .await
        .unwrap();

    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
}

/// A migration that is applied already is not given its step, also when it
/// was applied without it.
#[sqlx::test(migrations = false)]
async fn a_migration_applied_already_is_not_given_its_step(pool: PgPool) {
    let steps = Steps::default();
    migrator().run(&pool).await.unwrap();

    haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
        .await
        .unwrap();

    assert_eq!(steps.runs.load(Ordering::SeqCst), 0);
    assert_eq!(log(&pool).await, ["sql 1", "sql 2", "sql 3"]);
}

/// A step that fails takes its own work with it: its transaction is rolled
/// back, its migration is not recorded, and the migrations after it are not
/// applied. The next run starts the step again.
#[sqlx::test(migrations = false)]
async fn a_step_that_fails_leaves_nothing_and_its_migration_for_the_next_run(pool: PgPool) {
    let steps = Steps::default();
    steps.fail.store(true, Ordering::SeqCst);

    let error = haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
        .await
        .unwrap_err();

    assert!(
        error.to_string().contains("migration 2 (fill log)"),
        "{error}"
    );
    assert_eq!(log(&pool).await, ["sql 1"]);
    assert_eq!(applied(&pool).await, Some(vec![1]));

    steps.fail.store(false, Ordering::SeqCst);
    haste_migrations::run(migrator(), &pool, &[step(2)], &steps)
        .await
        .unwrap();

    assert_eq!(steps.runs.load(Ordering::SeqCst), 2);
    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
    assert_eq!(applied(&pool).await, Some(vec![1, 2, 3]));
}

/// Servers that migrate at the same time take turns. The step runs for the
/// first, and the second finds its migration applied.
#[sqlx::test(migrations = false)]
async fn runs_that_start_together_take_turns(pool: PgPool) {
    let steps = Steps {
        slow: true,
        ..Steps::default()
    };
    let (first, second) = (step(2), step(2));

    let (one, other) = tokio::join!(
        haste_migrations::run(migrator(), &pool, std::slice::from_ref(&first), &steps),
        haste_migrations::run(migrator(), &pool, std::slice::from_ref(&second), &steps),
    );

    one.unwrap();
    other.unwrap();
    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
}

/// A step for a version that has no migration would never run: the run
/// refuses to start.
#[sqlx::test(migrations = false)]
async fn a_step_for_a_migration_that_does_not_exist_stops_the_run_before_it_starts(pool: PgPool) {
    let steps = Steps::default();

    let error = haste_migrations::run(migrator(), &pool, &[step(4)], &steps)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("migration 4"), "{error}");
    assert_eq!(applied(&pool).await, None);
}

#[sqlx::test(migrations = false)]
async fn a_version_given_two_steps_stops_the_run_before_it_starts(pool: PgPool) {
    let steps = Steps::default();

    let error = haste_migrations::run(migrator(), &pool, &[step(2), step(2)], &steps)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("two steps"), "{error}");
    assert_eq!(applied(&pool).await, None);
}

/// A step runs in its migration's transaction, so its migration cannot be one
/// that runs outside of a transaction.
#[sqlx::test(migrations = false)]
async fn a_step_for_a_migration_without_a_transaction_stops_the_run_before_it_starts(pool: PgPool) {
    let steps = Steps::default();
    let migrator = migrator_with(migration(
        2,
        "fill_log",
        "-- no-transaction\nINSERT INTO log (entry) VALUES ('sql 2');",
        true,
    ));

    let error = haste_migrations::run(migrator, &pool, &[step(2)], &steps)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("no-transaction"), "{error}");
    assert_eq!(applied(&pool).await, None);
}

/// A migration can leave all of its work to its step: its SQL is a comment.
#[sqlx::test(migrations = false)]
async fn a_migration_can_leave_all_of_its_work_to_its_step(pool: PgPool) {
    let steps = Steps::default();
    let migrator = migrator_with(migration(
        2,
        "fill_log",
        "-- The step does all of the work.",
        false,
    ));

    haste_migrations::run(migrator, &pool, &[step(2)], &steps)
        .await
        .unwrap();

    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 3"]);
    assert_eq!(applied(&pool).await, Some(vec![1, 2, 3]));
}

#[sqlx::test(migrations = false)]
async fn migrations_without_steps_run_as_sqlx_runs_them(pool: PgPool) {
    haste_migrations::run(migrator(), &pool, &[], &Steps::default())
        .await
        .unwrap();

    assert_eq!(log(&pool).await, ["sql 1", "sql 2", "sql 3"]);
    assert_eq!(applied(&pool).await, Some(vec![1, 2, 3]));
}

/// A migration applied with its step is recorded as sqlx records one: sqlx
/// accepts the database as migrated.
#[sqlx::test(migrations = false)]
async fn sqlx_accepts_a_migration_applied_with_its_step(pool: PgPool) {
    haste_migrations::run(migrator(), &pool, &[step(2)], &Steps::default())
        .await
        .unwrap();

    migrator().run(&pool).await.unwrap();

    assert_eq!(log(&pool).await, ["sql 1", "step 2", "sql 2", "sql 3"]);
}

/// The repository's migrations, on a new database: all of them are applied,
/// once.
#[sqlx::test(migrations = false)]
async fn the_repositorys_migrations_run(pool: PgPool) {
    let context = haste_migrations::repository::Context {
        config: Arc::new(ServerConfig::default()),
    };
    haste_migrations::repository::migrate(&pool, &context)
        .await
        .unwrap();
    haste_migrations::repository::migrate(&pool, &context)
        .await
        .unwrap();

    let migrations: Vec<i64> = haste_migrations::repository::migrator()
        .iter()
        .map(|migration| migration.version)
        .collect();
    assert_eq!(applied(&pool).await, Some(migrations));
}

/// The search migrations, on a new database: they create everything the
/// search schema needs, and a second run finds nothing to do.
#[sqlx::test(migrations = false)]
async fn the_search_migrations_create_what_the_schema_needs(pool: PgPool) {
    haste_migrations::search::migrate(&pool).await.unwrap();
    haste_migrations::search::migrate(&pool).await.unwrap();

    assert_eq!(
        haste_migrations::search::pending_migration(&pool)
            .await
            .unwrap(),
        None
    );
}

/// Whether `document_storage` exists, and whether its rows refer to a project.
async fn document_storage_table(pool: &PgPool) -> (bool, bool) {
    sqlx::query_as(
        "SELECT to_regclass('document_storage') IS NOT NULL,
                EXISTS (SELECT FROM pg_constraint WHERE conname = 'document_storage_project_fkey')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The document storage migrations, in a database of their own: there is no
/// project for a document to refer to.
#[sqlx::test(migrations = false)]
async fn the_document_storage_migrations_run(pool: PgPool) {
    haste_migrations::document_storage::migrate(&pool)
        .await
        .unwrap();
    haste_migrations::document_storage::migrate(&pool)
        .await
        .unwrap();

    assert_eq!(document_storage_table(&pool).await, (true, false));
}

/// The document storage migrations after the repository's, in its database:
/// they are recorded apart from the repository's, and a document refers to
/// its project.
#[sqlx::test(migrations = false)]
async fn the_document_storage_migrations_share_the_repositorys_database(pool: PgPool) {
    let context = haste_migrations::repository::Context {
        config: Arc::new(ServerConfig::default()),
    };
    haste_migrations::repository::migrate(&pool, &context)
        .await
        .unwrap();
    let repositorys = applied(&pool).await;

    haste_migrations::document_storage::migrate(&pool)
        .await
        .unwrap();

    assert_eq!(applied(&pool).await, repositorys);
    assert_eq!(document_storage_table(&pool).await, (true, true));
}
