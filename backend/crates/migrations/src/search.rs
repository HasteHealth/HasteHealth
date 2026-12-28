//! The PG search index's migrations: the `.sql` files of `sql/search`.
//!
//! `haste-fhir-search` decides which table and column hold each search
//! parameter, so it is what knows whether a database has them all. [`migrate`]
//! applies the migrations and then has it check; [`pending_migration`] has it
//! write the migration creating what the database lacks, which `generate
//! search-migration` saves in `sql/search`. That migration also alters a
//! column the database holds under another collation than the schema's. Any
//! other change to an existing object (a column's type, an index's
//! definition) is written by hand: drop it, then create it.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::pg_search::migration as schema;
use sqlx::{PgPool, migrate::Migrator};

/// Records which search migrations ran. Not sqlx's default table, which the
/// repository's migrations use: the search index may share their database.
const MIGRATIONS_TABLE: &str = "_sqlx_search_migrations";

fn migrator() -> Migrator {
    let mut migrator = sqlx::migrate!("./sql/search");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator
}

/// Applies the search migrations that the database of `pool` lacks. None has
/// a step.
async fn apply(pool: &PgPool) -> Result<(), OperationOutcomeError> {
    crate::run(migrator(), pool, &[], &()).await
}

/// Applies the search migrations that the database of `pool` lacks, then
/// checks the database has everything the search schema needs.
///
/// # Errors
///
/// Returns an error if a migration fails (see [`crate::run`]), or if the
/// database still lacks a table, column or index the schema needs, or holds a
/// column under another collation than the schema's: a missing column would
/// otherwise surface as a failed write or search later on.
pub async fn migrate(pool: &PgPool) -> Result<(), OperationOutcomeError> {
    apply(pool).await?;
    schema::check(pool).await?;

    tracing::info!("PG search index tables migrated.");
    Ok(())
}

/// Applies the search migrations that the database of `pool` lacks, then
/// returns the migration creating what the search schema still needs, or
/// `None` when the database lacks nothing.
///
/// # Errors
///
/// Returns an error if a migration fails (see [`crate::run`]) or the catalog
/// cannot be read.
pub async fn pending_migration(pool: &PgPool) -> Result<Option<String>, OperationOutcomeError> {
    apply(pool).await?;
    schema::pending_migration(pool).await
}
