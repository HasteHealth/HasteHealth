use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_operation_error::derive::OperationOutcomeError;
use haste_fhir_serialization_json::errors::DeserializeError;
use haste_jwt::SupportedFHIRVersions;
use sqlx::{Postgres, Row, postgres::PgRow};
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::Repository;

pub use pending::{MAX_ROWS_PER_INSERT, PendingRows};
pub use transaction::BEGIN_REGISTERED;
pub use version_cache::VersionCache;

mod async_job;
mod binary_data;
mod client_assertion;
mod client_secret_hash;
mod failed_indexing;
mod models;
mod pending;
mod rate_limit;
mod sequence;
mod tenant_key;
mod tenant_key_rotation;
mod tenant_secret;
mod transaction;
mod version_cache;

#[derive(OperationOutcomeError, Debug)]
pub enum StoreError {
    #[error(code = "duplicate", diagnostic = "Resource already exists.")]
    Duplicate,
    #[error(
        code = "conflict",
        diagnostic = "The address has already created a tenant."
    )]
    SignupEmailTaken,
    #[error(code = "not-found", diagnostic = "Resource not found.")]
    NotFound,
    // A failure of the database, not of the request: answers 500.
    #[error(code = "exception", diagnostic = "Database operation failed.")]
    SQLXError(#[from] sqlx::Error),
    #[error(code = "exception", diagnostic = "Failed to create transaction.")]
    TransactionError,
    #[error(code = "invalid", diagnostic = "Cannot commit non transaction.")]
    NotTransaction,
    #[error(code = "invalid", diagnostic = "Failed to commit the transaction.")]
    FailedCommitTransaction,
    #[error(
        code = "invalid",
        diagnostic = "A tenant key cannot be created inside a transaction."
    )]
    TenantKeyInTransaction,
    #[error(code = "exception", diagnostic = "Failed to hash password.")]
    PasswordHashError(argon2::password_hash::Error),
    #[error(
        code = "exception",
        diagnostic = "Failed to deserialize resource: '{arg0}'"
    )]
    DeserializeError(String),
}

/// Decodes the `resource` jsonb column of `row` straight into the concrete
/// struct for `resource_type`, skipping the `resourceType`-tagged enum's
/// buffering. The row is read as the release its `fhir_version` column says
/// it was stored as, so the query must select that column too.
pub(crate) fn decode_resource(
    row: &PgRow,
    resource_type: AnyResourceType,
) -> Result<Resource, sqlx::Error> {
    parse_resource(row, resource_type)?.map_err(|e| sqlx::Error::Decode(e.into()))
}

/// [`decode_resource`], with a body that is not a resource of the type (the
/// inner error) told apart from a column that could not be read.
#[inline]
pub(crate) fn parse_resource(
    row: &PgRow,
    resource_type: AnyResourceType,
) -> Result<Result<Resource, DeserializeError>, sqlx::Error> {
    let fhir_version: SupportedFHIRVersions = row.try_get("fhir_version")?;
    let bytes = row
        .try_get_raw("resource")?
        .as_bytes()
        .map_err(sqlx::Error::Decode)?;
    // Strip the leading JSONB binary version-marker byte.
    Ok(fhir_version.release().parse(resource_type, &bytes[1..]))
}

/// Reads the `resource_type` column, failing the row on an unknown name.
pub(crate) fn row_resource_type(row: &PgRow) -> Result<AnyResourceType, sqlx::Error> {
    let name: &str = row.try_get("resource_type")?;
    AnyResourceType::parse_any_release(name)
        .map_err(|_| sqlx::Error::Decode(format!("unknown resource type '{name}'").into()))
}

/// Connection types supported by the repository traits.
#[derive(Debug, Clone)]
pub enum PGConnection {
    Pool(sqlx::Pool<Postgres>, VersionCache),
    Transaction(
        Arc<Mutex<sqlx::Transaction<'static, Postgres>>>,
        VersionCache,
        PendingRows,
    ),
}

static TOTAL_CACHE_SIZE: u64 = 1000 * 10;

impl PGConnection {
    #[must_use]
    pub fn pool(pool: sqlx::Pool<Postgres>) -> Self {
        PGConnection::Pool(pool, VersionCache::new(TOTAL_CACHE_SIZE))
    }

    #[must_use]
    pub fn cache(&self) -> &VersionCache {
        match self {
            PGConnection::Pool(_, cache) | PGConnection::Transaction(_, cache, _) => cache,
        }
    }
}

impl Repository for PGConnection {}
