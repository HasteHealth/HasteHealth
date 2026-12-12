//! Writing rows to the `resources` table for `PGConnection`.
//!
//! A `PGConnection::Pool` write has nothing to buffer — it inserts
//! immediately via [`execute_registered`], which only ever borrows the
//! resource, so it never clones or allocates for it, and which registers the
//! row with the sequence guard in the statement that inserts it. A
//! `PGConnection::Transaction` write is queued in [`PendingRows`] instead:
//! earlier writes on the same transaction must stay invisible to Postgres
//! until flush/commit, and reads on that transaction call
//! [`PendingRows::flush`] first so they observe them. Since a queued row has
//! to outlive the call that created it, it needs its own owned copy of the
//! resource.
//!
use crate::{
    pg::StoreError,
    types::{FHIRMethod, SupportedFHIRVersions},
};
use haste_fhir_model::r4::{generated::resources::Resource, sqlx::FHIRJsonRef};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{AuthorId, AuthorKind, ProjectId, TenantId, claims::UserTokenClaims};
use sqlx::{PgConnection, PgExecutor, PgPool, Postgres, QueryBuilder, query_builder::Separated};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Common field access for anything that can be written as a `resources`
/// row, whether it owns its data ([`PendingResourceRow`]) or only borrows it
/// ([`BorrowedResourceRow`]). Lets `insert_batch` bind either kind without
/// caring which.
trait ResourceRowFields {
    fn tenant(&self) -> &TenantId;
    fn project(&self) -> &ProjectId;
    fn author_id(&self) -> &AuthorId;
    fn author_type(&self) -> &AuthorKind;
    fn fhir_version(&self) -> &SupportedFHIRVersions;
    fn resource(&self) -> &Resource;
    fn deleted(&self) -> bool;
    fn request_method(&self) -> &str;
    fn fhir_method(&self) -> &FHIRMethod;
}

/// A single buffered `resources` row awaiting a batched multi-row INSERT.
#[derive(Debug, Clone)]
struct PendingResourceRow {
    tenant: TenantId,
    project: ProjectId,
    author_id: AuthorId,
    author_type: AuthorKind,
    fhir_version: SupportedFHIRVersions,
    resource: Resource,
    deleted: bool,
    request_method: &'static str,
    fhir_method: FHIRMethod,
}

impl ResourceRowFields for PendingResourceRow {
    fn tenant(&self) -> &TenantId {
        &self.tenant
    }
    fn project(&self) -> &ProjectId {
        &self.project
    }
    fn author_id(&self) -> &AuthorId {
        &self.author_id
    }
    fn author_type(&self) -> &AuthorKind {
        &self.author_type
    }
    fn fhir_version(&self) -> &SupportedFHIRVersions {
        &self.fhir_version
    }
    fn resource(&self) -> &Resource {
        &self.resource
    }
    fn deleted(&self) -> bool {
        self.deleted
    }
    fn request_method(&self) -> &str {
        self.request_method
    }
    fn fhir_method(&self) -> &FHIRMethod {
        &self.fhir_method
    }
}

/// A `resources` row for an immediate, unbuffered INSERT — every field is
/// borrowed straight from the caller, so writing it costs no clone and no
/// allocation beyond the query itself.
struct BorrowedResourceRow<'a> {
    tenant: &'a TenantId,
    project: &'a ProjectId,
    author_id: &'a AuthorId,
    author_type: &'a AuthorKind,
    fhir_version: &'a SupportedFHIRVersions,
    resource: &'a Resource,
    deleted: bool,
    request_method: &'static str,
    fhir_method: FHIRMethod,
}

impl ResourceRowFields for BorrowedResourceRow<'_> {
    fn tenant(&self) -> &TenantId {
        self.tenant
    }
    fn project(&self) -> &ProjectId {
        self.project
    }
    fn author_id(&self) -> &AuthorId {
        self.author_id
    }
    fn author_type(&self) -> &AuthorKind {
        self.author_type
    }
    fn fhir_version(&self) -> &SupportedFHIRVersions {
        self.fhir_version
    }
    fn resource(&self) -> &Resource {
        self.resource
    }
    fn deleted(&self) -> bool {
        self.deleted
    }
    fn request_method(&self) -> &str {
        self.request_method
    }
    fn fhir_method(&self) -> &FHIRMethod {
        &self.fhir_method
    }
}

/// The columns every insert into `resources` names, in the order
/// [`push_row`] binds them.
macro_rules! resource_columns {
    () => {
        "tenant, project, author_id, fhir_version, resource, deleted, request_method, \
         author_type, fhir_method"
    };
}

/// Start of the multi-row INSERT a transaction's flush runs. The transaction
/// registered with the sequence guard when it began.
const INSERT_ROWS: &str = concat!("INSERT INTO resources (", resource_columns!(), ") ");

/// Start of the statement that registers with the sequence guard and inserts
/// one row; [`REGISTERED_ROW_SOURCE`] ends it. Run outside a transaction block
/// it is its own transaction, so one round trip does what `BEGIN` with the
/// registration, the INSERT and `COMMIT` did in three.
///
/// The guard needs two things of a writer, and a consumer of the sequence
/// skips a row when either fails (see `register_sequence_transaction` and
/// `max_safe_seq` in the migrations):
///
/// 1. The registration returns before the row takes its `nextval()`, so the
///    row's `sequence` is above the registered value. The row is built from
///    the registration's row: `registered` is materialized, the INSERT's
///    source reads `registered.floor`, and the `sequence` default is computed
///    for a row only once that row has come out of `registered`.
/// 2. The registration's advisory locks last until the row is visible to
///    other sessions. They are transaction locks, released after the
///    statement's own commit.
///
/// `tests/write_watermark.rs` holds a write open after its row took a
/// sequence value and checks both.
const INSERT_REGISTERED_ROW: &str = concat!(
    "WITH registered AS MATERIALIZED ( \
        SELECT register_sequence_transaction('resources_sequence_seq') AS floor \
     ) \
     INSERT INTO resources (",
    resource_columns!(),
    ") SELECT "
);

/// End of [`INSERT_REGISTERED_ROW`], after the row's binds.
const REGISTERED_ROW_SOURCE: &str = " FROM registered WHERE registered.floor IS NOT NULL";

/// Binds one row's values in the order of `resource_columns`.
fn push_row<R: ResourceRowFields>(mut binds: Separated<'_, Postgres, &'static str>, row: &R) {
    binds
        .push_bind(row.tenant().as_ref())
        .push_bind(row.project().as_ref())
        .push_bind(row.author_id().as_ref())
        .push_bind(row.fhir_version())
        .push_bind(FHIRJsonRef(row.resource()))
        .push_bind(row.deleted())
        .push_bind(row.request_method())
        .push_bind(row.author_type().as_ref())
        .push_bind(row.fhir_method());
}

/// Registers with the sequence guard and inserts a single `resources` row, in
/// one statement that is its own transaction (see [`INSERT_REGISTERED_ROW`]).
/// Used for `PGConnection::Pool` writes, which are never buffered and so
/// never need to own the resource.
///
/// It takes the pool and not any executor: only outside a transaction block
/// is the statement its own transaction. A transaction registers when it
/// begins and inserts its rows through [`PendingRows`].
#[allow(clippy::too_many_arguments)]
pub async fn execute_registered(
    pool: &PgPool,
    tenant: &TenantId,
    project: &ProjectId,
    author: &UserTokenClaims,
    fhir_version: &SupportedFHIRVersions,
    resource: &Resource,
    deleted: bool,
    request_method: &'static str,
    fhir_method: FHIRMethod,
) -> Result<(), OperationOutcomeError> {
    let row = BorrowedResourceRow {
        tenant,
        project,
        author_id: &author.sub,
        author_type: &author.resource_type,
        fhir_version,
        resource,
        deleted,
        request_method,
        fhir_method,
    };

    let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new(INSERT_REGISTERED_ROW);
    push_row(query_builder.separated(", "), &row);
    query_builder.push(REGISTERED_ROW_SOURCE);

    query_builder
        .build()
        .execute(pool)
        .await
        .map_err(StoreError::from)?;

    Ok(())
}

/// Rows queued on an open transaction for one batched multi-row INSERT at
/// flush/commit time, instead of one INSERT per write. Cheap to clone — it
/// shares the same underlying buffer, which matters when a nested
/// `transaction()` call reuses its parent's queue.
#[derive(Debug, Clone, Default)]
pub struct PendingRows(Arc<Mutex<Vec<PendingResourceRow>>>);

impl PendingRows {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Buffers a row. Unlike `execute`, `resource` must be an owned copy —
    /// this data has to outlive the call that queued it, until `flush` runs.
    #[allow(clippy::too_many_arguments)]
    pub async fn push(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        author: &UserTokenClaims,
        fhir_version: &SupportedFHIRVersions,
        resource: Resource,
        deleted: bool,
        request_method: &'static str,
        fhir_method: FHIRMethod,
    ) {
        self.0.lock().await.push(PendingResourceRow {
            tenant: tenant.clone(),
            project: project.clone(),
            author_id: author.sub.clone(),
            author_type: author.resource_type.clone(),
            fhir_version: fhir_version.clone(),
            resource,
            deleted,
            request_method,
            fhir_method,
        });
    }

    /// Drains and inserts every buffered row, so a subsequent read on the
    /// same transaction observes prior writes that haven't reached Postgres
    /// yet. The internal lock is released before tx is locked, so the two
    /// are never held simultaneously.
    ///
    /// # Errors
    ///
    /// Returns an [`OperationOutcomeError`] if inserting the buffered rows
    /// into Postgres fails.
    pub async fn flush(
        &self,
        tx: &Arc<Mutex<sqlx::Transaction<'static, Postgres>>>,
    ) -> Result<(), OperationOutcomeError> {
        let rows = {
            let mut guard = self.0.lock().await;
            std::mem::take(&mut *guard)
        };

        if rows.is_empty() {
            return Ok(());
        }

        let mut conn = tx.lock().await;
        insert_resource_updates(&mut conn, &rows).await
    }
}

/// Binds per `resources` row in `insert_chunk`.
const BINDS_PER_ROW: usize = 9;
/// Rows per INSERT: Postgres takes at most 65,535 parameters per statement.
pub const MAX_ROWS_PER_INSERT: usize = u16::MAX as usize / BINDS_PER_ROW;

/// Inserts every row, in chunks of at most `MAX_ROWS_PER_INSERT`.
async fn insert_resource_updates<R>(
    conn: &mut PgConnection,
    rows: &[R],
) -> Result<(), OperationOutcomeError>
where
    R: ResourceRowFields,
{
    for chunk in rows.chunks(MAX_ROWS_PER_INSERT) {
        insert_chunk(&mut *conn, chunk).await?;
    }
    Ok(())
}

/// Executes one multi-row INSERT. `rows` must be non-empty
/// (`QueryBuilder::push_values` panics on zero tuples).
async fn insert_chunk<'e, E, R>(executor: E, rows: &[R]) -> Result<(), OperationOutcomeError>
where
    E: PgExecutor<'e>,
    R: ResourceRowFields,
{
    let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new(INSERT_ROWS);

    query_builder.push_values(rows, push_row);

    query_builder
        .build()
        .execute(executor)
        .await
        .map_err(StoreError::from)?;

    Ok(())
}
