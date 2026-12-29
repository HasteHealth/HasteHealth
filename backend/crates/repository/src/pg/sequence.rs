use haste_fhir_model::{AnyResourceType, sqlx::FHIRJson};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_serialization_json::errors::DeserializeError;
use haste_jwt::{ProjectId, ResourceId, TenantId};
use sqlx::{PgConnection, Row, postgres::PgRow};

use crate::{
    pg::{PGConnection, StoreError, parse_resource},
    sequence::{
        ReadLimit, ResourcePollingValue, ResourceSequential, SequenceChunk, SequenceRow,
        UndecodedRow,
    },
};

/// The watermark half of a sequence poll; see
/// [`ResourceSequential::max_safe_sequence`]. Its own statement on purpose:
/// `max_safe_seq` reads the sequence and scans `pg_locks` inside the
/// function, and a row select that uses the result must take its snapshot
/// after that scan, which a later statement under READ COMMITTED does.
async fn max_safe_sequence_helper(
    executor: &mut PgConnection,
) -> Result<i64, OperationOutcomeError> {
    let safe_sequence: Option<i64> =
        sqlx::query_scalar("SELECT max_safe_seq('resources_sequence_seq')")
            .fetch_one(&mut *executor)
            .await
            .map_err(StoreError::from)?;

    Ok(safe_sequence.unwrap_or(0))
}

/// The read of [`ResourceSequential::get_sequence`], of the project's rows
/// that also meet `$also`.
macro_rules! sequence_rows {
    ($also:literal) => {
        concat!(
            r"
            SELECT id, tenant, project, version_id, resource_type, fhir_method, sequence, resource,
                fhir_version, size
            FROM (
                SELECT id, tenant, project, version_id, resource_type, fhir_method, sequence,
                    resource, fhir_version,
                    pg_column_size(resource) AS size,
                    sum(pg_column_size(resource))
                        OVER (ORDER BY sequence ROWS UNBOUNDED PRECEDING) AS read
                FROM resources
                WHERE tenant = $1 AND project = $2 AND sequence > $3 AND sequence <= $4",
            $also,
            r"
                ORDER BY sequence
                LIMIT $5
            ) rows
            WHERE read - size < $6
            ORDER BY sequence
        "
        )
    };
}

/// Every row of the project, from `resources_project_sequence_idx`.
const PROJECT_ROWS: &str = sequence_rows!("");

/// The rows of the slot `$7`, from `resources_slot_sequence_idx`: the
/// condition is that index's expression.
const SLOT_ROWS: &str = sequence_rows!(" AND resource_slot(resource_type, id) = $7");

/// See [`ResourceSequential::get_sequence`]. The rows come from an index in
/// order, and the read stops at the row limit.
/// The size of a resource is read from its stored form, so no row past the
/// byte limit is decompressed or sent.
async fn get_sequence_helper(
    executor: &mut PgConnection,
    tenant_id: &TenantId,
    project_id: &ProjectId,
    slot: Option<i16>,
    cur_sequence: u64,
    safe_sequence: i64,
    most: ReadLimit,
) -> Result<SequenceChunk, OperationOutcomeError> {
    let mut bytes = 0;
    let rows = sqlx::query(if slot.is_some() {
        SLOT_ROWS
    } else {
        PROJECT_ROWS
    })
    .bind(tenant_id.as_ref())
    .bind(project_id.as_ref())
    .bind(cur_sequence.cast_signed())
    .bind(safe_sequence)
    .bind(i64::try_from(most.rows).unwrap_or(i64::MAX))
    .bind(i64::try_from(most.bytes).unwrap_or(i64::MAX));
    let rows = match slot {
        Some(slot) => rows.bind(i32::from(slot)),
        None => rows,
    };
    let rows = rows
        .try_map(|row: PgRow| {
            let size: i32 = row.try_get("size")?;
            bytes += u64::from(size.unsigned_abs());
            polling_value(&row)
        })
        .fetch_all(executor)
        .await
        .map_err(StoreError::from)?;

    Ok(SequenceChunk { rows, bytes })
}

/// A `resources` row as a reader of the sequence takes it. The query selects
/// `id, tenant, project, version_id, resource_type, fhir_method, sequence,
/// resource, fhir_version`.
///
/// A column that cannot be read fails the read: the columns are the
/// database's own. That includes a row stored as a FHIR version this build
/// has no model of, which says the build is the wrong one for the project:
/// the project waits for one that has it, where returning its rows one by
/// one would have every one of them set aside. What a build may not know of
/// a single row is the name of its type (a type it no longer has) and its
/// body as a resource of that type (an element it no longer reads), and a
/// row it cannot decode for either is returned as one.
fn polling_value(row: &PgRow) -> Result<SequenceRow, sqlx::Error> {
    let id = ResourceId::new(row.try_get::<String, _>("id")?);
    let (tenant, project) = (row.try_get("tenant")?, row.try_get("project")?);
    let version_id = row.try_get("version_id")?;
    let fhir_method = row.try_get("fhir_method")?;
    let sequence = row.try_get("sequence")?;
    let type_name: &str = row.try_get("resource_type")?;

    let decoded = match AnyResourceType::parse_any_release(type_name) {
        Ok(resource_type) => parse_resource(row, resource_type)?
            .map(|resource| (resource_type, resource))
            .map_err(|error| where_it_stopped(&error)),
        Err(_) => Err(NO_SUCH_TYPE.to_owned()),
    };
    Ok(match decoded {
        Ok((resource_type, resource)) => Ok(ResourcePollingValue {
            id,
            tenant,
            project,
            version_id,
            fhir_method,
            sequence,
            resource: FHIRJson(resource),
            resource_type,
        }),
        Err(error) => Err(UndecodedRow {
            id,
            resource_type: type_name.to_owned(),
            tenant,
            project,
            version_id,
            fhir_method,
            sequence,
            error,
        }),
    })
}

/// [`UndecodedRow::error`] of a row whose type no release has.
const NO_SUCH_TYPE: &str = "no FHIR release of this server has the row's resource type";

/// [`UndecodedRow::error`] of a row whose body did not decode: where the
/// parser stopped, and not what it read there. Like the rest of what is
/// kept of such a row, it holds no part of the resource.
fn where_it_stopped(error: &DeserializeError) -> String {
    const NOT_OF_ITS_TYPE: &str = "the body is not a resource of its type as this server reads it";
    match error {
        DeserializeError::FailedToParseJSON(json) => format!(
            "{NOT_OF_ITS_TYPE}: it stops at line {} column {} of the body as JSON text",
            json.line(),
            json.column()
        ),
        _ => NOT_OF_ITS_TYPE.to_owned(),
    }
}

/// See [`ResourceSequential::latest_versions_of_type_as_of`]. `resources_id_idx`
/// returns a resource's versions newest first, so the first row of each id
/// is the one that stood.
async fn latest_versions_of_type_as_of_helper(
    executor: &mut PgConnection,
    tenant_id: &TenantId,
    project_id: &ProjectId,
    resource_type: &AnyResourceType,
    sequence: i64,
) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
    sqlx::query(
        r"
            SELECT id, tenant, project, version_id, resource_type, fhir_method, sequence, resource,
                fhir_version
            FROM (
                SELECT DISTINCT ON (id)
                    id, tenant, project, version_id, resource_type, fhir_method, sequence,
                    resource, fhir_version
                FROM resources
                WHERE tenant = $1 AND project = $2 AND resource_type = $3 AND sequence <= $4
                ORDER BY id, sequence DESC
            ) latest
            WHERE fhir_method <> 'delete'
            ORDER BY sequence
        ",
    )
    .bind(tenant_id.as_ref())
    .bind(project_id.as_ref())
    .bind(resource_type.as_ref())
    .bind(sequence)
    .try_map(|row| polling_value(&row))
    .fetch_all(executor)
    .await
    .map_err(|e| StoreError::from(e).into())
}

/// See [`ResourceSequential::writes_of_type`]. Read from
/// `resources_type_sequence_idx`.
async fn writes_of_type_helper(
    executor: &mut PgConnection,
    tenant_id: &TenantId,
    project_id: &ProjectId,
    resource_type: &AnyResourceType,
    after: i64,
    up_to: i64,
) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
    sqlx::query(
        r"
            SELECT id, tenant, project, version_id, resource_type, fhir_method, sequence, resource,
                fhir_version
            FROM resources
            WHERE tenant = $1 AND project = $2 AND resource_type = $3
                AND sequence > $4 AND sequence <= $5
            ORDER BY sequence
        ",
    )
    .bind(tenant_id.as_ref())
    .bind(project_id.as_ref())
    .bind(resource_type.as_ref())
    .bind(after)
    .bind(up_to)
    .try_map(|row| polling_value(&row))
    .fetch_all(executor)
    .await
    .map_err(|e| StoreError::from(e).into())
}

// 2. Trait implementation matching your PGConnection enum
impl ResourceSequential for PGConnection {
    async fn max_safe_sequence(&self) -> Result<i64, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                let mut conn = pool.acquire().await.map_err(StoreError::from)?;
                max_safe_sequence_helper(&mut conn).await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut conn = tx.lock().await;
                max_safe_sequence_helper(&mut conn).await
            }
        }
    }

    async fn get_sequence(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        slot: Option<i16>,
        sequence_id: u64,
        safe_sequence: i64,
        most: ReadLimit,
    ) -> Result<SequenceChunk, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                let mut conn = pool.acquire().await.map_err(StoreError::from)?;
                get_sequence_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    slot,
                    sequence_id,
                    safe_sequence,
                    most,
                )
                .await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut conn = tx.lock().await;
                get_sequence_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    slot,
                    sequence_id,
                    safe_sequence,
                    most,
                )
                .await
            }
        }
    }

    async fn latest_versions_of_type_as_of(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        sequence: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                let mut conn = pool.acquire().await.map_err(StoreError::from)?;
                latest_versions_of_type_as_of_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    resource_type,
                    sequence,
                )
                .await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut conn = tx.lock().await;
                latest_versions_of_type_as_of_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    resource_type,
                    sequence,
                )
                .await
            }
        }
    }

    async fn writes_of_type(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        after: i64,
        up_to: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                let mut conn = pool.acquire().await.map_err(StoreError::from)?;
                writes_of_type_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    resource_type,
                    after,
                    up_to,
                )
                .await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut conn = tx.lock().await;
                writes_of_type_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    resource_type,
                    after,
                    up_to,
                )
                .await
            }
        }
    }
}
