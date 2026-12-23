use haste_fhir_model::{AnyResourceType, sqlx::FHIRJson};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId};
use sqlx::{PgConnection, Row, postgres::PgRow};

use crate::{
    pg::{PGConnection, StoreError, decode_resource, row_resource_type},
    sequence::{ResourcePollingValue, ResourceSequential},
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

// 1. Concrete helper function accepting an explicit reference to remove HRTB issues entirely
async fn get_sequence_helper(
    executor: &mut PgConnection,
    tenant_id: &TenantId,
    project_id: &ProjectId,
    cur_sequence: u64,
    safe_sequence: i64,
    count: Option<u64>,
) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
    sqlx::query(
        r"
            SELECT id, tenant, project, version_id, resource_type, fhir_method, sequence, resource,
                fhir_version
            FROM resources
            WHERE tenant = $1 AND project = $2 AND sequence > $3 AND sequence <= $4
            ORDER BY sequence
            LIMIT $5
        ",
    )
    .bind(tenant_id.as_ref())
    .bind(project_id.as_ref())
    .bind(cur_sequence.cast_signed())
    .bind(safe_sequence)
    .bind(count.unwrap_or(100).cast_signed())
    .try_map(|row| polling_value(&row))
    .fetch_all(executor)
    .await
    .map_err(|e| StoreError::from(e).into())
}

/// A `resources` row as a reader of the sequence takes it. The query selects
/// `id, tenant, project, version_id, resource_type, fhir_method, sequence,
/// resource, fhir_version`.
fn polling_value(row: &PgRow) -> Result<ResourcePollingValue, sqlx::Error> {
    let resource_type = row_resource_type(row)?;
    Ok(ResourcePollingValue {
        id: ResourceId::new(row.try_get::<String, _>("id")?),
        tenant: row.try_get("tenant")?,
        project: row.try_get("project")?,
        version_id: row.try_get("version_id")?,
        fhir_method: row.try_get("fhir_method")?,
        sequence: row.try_get("sequence")?,
        resource: FHIRJson(decode_resource(row, resource_type)?),
        resource_type,
    })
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
) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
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
) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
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
        sequence_id: u64,
        safe_sequence: i64,
        count: Option<u64>,
    ) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                let mut conn = pool.acquire().await.map_err(StoreError::from)?;
                get_sequence_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    sequence_id,
                    safe_sequence,
                    count,
                )
                .await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut conn = tx.lock().await;
                // Pass the mutable reference to the underlying PgConnection handle
                get_sequence_helper(
                    &mut conn,
                    tenant_id,
                    project_id,
                    sequence_id,
                    safe_sequence,
                    count,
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
    ) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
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
    ) -> Result<Vec<ResourcePollingValue>, OperationOutcomeError> {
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
