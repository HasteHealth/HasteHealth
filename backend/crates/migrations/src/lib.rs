//! Runs Haste Health's database migrations, with the Rust code some of them
//! have.
//!
//! A migration is a `.sql` file in the migrations folder of the crate whose
//! tables it changes. sqlx applies the files in version order and records each
//! in its migrations table. Some work is more than SQL can do: putting a
//! stored secret under another key takes the server's keys. A migration with
//! such work is still a `.sql` file in that folder, and its code is a step in
//! this crate: a module named after the migration, with an `m` in front since
//! a module name cannot start with a digit.
//!
//! ```text
//! crates/repository/pg-migrations/20270101120000_reencrypt_values.sql
//! crates/migrations/src/repository/m20270101120000_reencrypt_values.rs
//! ```
//!
//! [`run`] runs a step when it comes to the step's migration: after every
//! earlier migration, in the transaction that then applies the migration's SQL
//! and records it. The step's work, the SQL and the record commit together or
//! not at all, so a step runs once for a database, and a step that fails
//! leaves nothing behind but its migration, still to run.
//!
//! This crate depends on the crates whose migrations it runs, and on whatever
//! their steps need. Nothing depends on it but the `haste-health` binary,
//! whose `admin migrate` runs the migrations. See [`repository`] for the
//! repository's.
//!
//! When writing a step:
//!
//! - Use SQL and row types of the step's own, not the repository's. A step
//!   runs against the schema as the earlier migrations leave it, which on a
//!   new database is not the schema of today.
//! - Keep it to what one transaction can do. Rewriting many rows is a job,
//!   between a migration that adds the new shape and one that drops the old.
//! - A step stays for as long as its migration does, since a new database runs
//!   every migration.
//! - Its migration can be applied without it, by sqlx's CLI or
//!   `#[sqlx::test(migrations = ...)]`, and is then recorded without the step's
//!   work. That is harmless on an empty database only.

use std::{collections::HashSet, fmt::Display, future::Future, pin::Pin};

use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use sqlx::{
    PgConnection, PgPool,
    migrate::{Migrate as _, Migration, Migrator},
};

pub mod repository;

/// What the code of a step returns.
pub type StepFuture<'c> =
    Pin<Box<dyn Future<Output = Result<(), OperationOutcomeError>> + Send + 'c>>;

/// The Rust code of a migration.
pub struct Step<Context> {
    /// The version of the migration the code is part of.
    pub version: i64,
    /// Runs the code, on the transaction its migration is applied in, with
    /// what the steps of the migrator are given.
    pub run: for<'c> fn(&'c mut PgConnection, &'c Context) -> StepFuture<'c>,
}

fn failed(what: impl Display, error: impl Display) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), format!("{what}: {error}"))
}

/// Applies the migrations of `migrator` that the database of `pool` lacks, in
/// version order, each with its step if it has one. `context` is what the
/// steps are given.
///
/// The run holds sqlx's migration lock for the database from start to end, so
/// runs that start together take turns, steps included.
///
/// # Errors
///
/// Returns an error, before applying anything, if a step is given for a
/// version that has no migration, for a version twice, or for a migration
/// that runs outside of a transaction (`-- no-transaction`). Returns an error
/// if a migration or a step fails, after applying what came before it.
pub async fn run<Context: Sync>(
    mut migrator: Migrator,
    pool: &PgPool,
    steps: &[Step<Context>],
    context: &Context,
) -> Result<(), OperationOutcomeError> {
    let steps = with_migrations(&migrator, steps)?;

    let mut connection = pool
        .acquire()
        .await
        .map_err(|e| failed("Failed to connect to migrate", e))?;
    // A run that fails gives up the lock with the connection.
    connection.close_on_drop();
    connection
        .lock()
        .await
        .map_err(|e| failed("Failed to take the migration lock", e))?;
    migrator.set_locking(false);

    for (step, migration) in steps {
        migrator
            .run_to(migration.version - 1, pool)
            .await
            .map_err(|e| failed("Failed to migrate", e))?;
        if !is_applied(&mut connection, &migrator, migration.version).await? {
            apply_with_step(pool, &migrator, step, &migration, context).await?;
        }
    }

    migrator
        .run(pool)
        .await
        .map_err(|e| failed("Failed to migrate", e))?;
    connection
        .unlock()
        .await
        .map_err(|e| failed("Failed to release the migration lock", e))?;
    Ok(())
}

/// Each step with its migration, in version order.
fn with_migrations<'s, Context>(
    migrator: &Migrator,
    steps: &'s [Step<Context>],
) -> Result<Vec<(&'s Step<Context>, Migration)>, OperationOutcomeError> {
    let mut versions = HashSet::new();
    let mut with_migrations = steps
        .iter()
        .map(|step| {
            if !versions.insert(step.version) {
                return Err(failed(
                    "Cannot migrate",
                    format!("migration {} is given two steps", step.version),
                ));
            }
            let migration = migrator
                .iter()
                .find(|m| m.version == step.version && !m.migration_type.is_down_migration())
                .ok_or_else(|| {
                    failed(
                        "Cannot migrate",
                        format!("a step is given for migration {}, which does not exist", step.version),
                    )
                })?;
            if migration.no_tx {
                return Err(failed(
                    "Cannot migrate",
                    format!(
                        "migration {} has a step, so it runs in a transaction, but is marked `-- no-transaction`",
                        step.version
                    ),
                ));
            }
            Ok((step, migration.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    with_migrations.sort_by_key(|(step, _)| step.version);
    Ok(with_migrations)
}

async fn is_applied(
    connection: &mut PgConnection,
    migrator: &Migrator,
    version: i64,
) -> Result<bool, OperationOutcomeError> {
    let applied = connection
        .list_applied_migrations(&migrator.table_name)
        .await
        .map_err(|e| failed("Failed to read the applied migrations", e))?;
    Ok(applied.iter().any(|applied| applied.version == version))
}

/// Runs `step`, then applies its migration's SQL and records the migration,
/// all in one transaction.
async fn apply_with_step<Context: Sync>(
    pool: &PgPool,
    migrator: &Migrator,
    step: &Step<Context>,
    migration: &Migration,
    context: &Context,
) -> Result<(), OperationOutcomeError> {
    let name = format!(
        "migration {} ({})",
        migration.version, migration.description
    );
    let database = |e: sqlx::Error| failed(format!("Failed to apply {name}"), e);

    let mut transaction = pool.begin().await.map_err(database)?;
    (step.run)(&mut transaction, context)
        .await
        .map_err(|e| failed(format!("The step of {name} failed"), e))?;
    sqlx::raw_sql(migration.sql.clone())
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    // Records the migration without applying its SQL again.
    transaction
        .skip(&migrator.table_name, migration)
        .await
        .map_err(|e| failed(format!("Failed to record {name}"), e))?;
    transaction.commit().await.map_err(database)?;

    tracing::info!("Applied {name} with its step.");
    Ok(())
}
