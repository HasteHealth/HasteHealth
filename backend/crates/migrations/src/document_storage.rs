//! The Postgres document storage backend's migrations: the `.sql` files of
//! `sql/document-storage`.
//!
//! The backend keeps its documents in the repository database unless it is
//! given one of its own. There the migration also ties a document to its
//! project, so deleting the project deletes its documents: run the
//! repository's migrations first.

use haste_fhir_operation_error::OperationOutcomeError;
use sqlx::{PgPool, migrate::Migrator};

/// Records which document storage migrations ran. Not sqlx's default table,
/// which the repository's migrations use: the documents may share their
/// database.
const MIGRATIONS_TABLE: &str = "_document_storage_migrations";

fn migrator() -> Migrator {
    let mut migrator = sqlx::migrate!("./sql/document-storage");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator
}

/// Applies the document storage migrations that the database of `pool` lacks.
/// None has a step.
///
/// # Errors
///
/// Returns an error if a migration fails (see [`crate::run`]).
pub async fn migrate(pool: &PgPool) -> Result<(), OperationOutcomeError> {
    crate::run(migrator(), pool, &[], &()).await
}
