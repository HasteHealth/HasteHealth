use crate::{
    client_secret_hash::{ClientSecretHash, ClientSecretHashProvider},
    pg::{PGConnection, StoreError},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use sqlx::{PgExecutor, types::time::OffsetDateTime};

/// Inserts the hash, or replaces the one the client has. A replacement is a
/// new secret, so it is given a new `set_at`.
async fn put<'e, E>(
    executor: E,
    tenant: &TenantId,
    project: &ProjectId,
    client_id: &str,
    hash: &str,
) -> Result<OffsetDateTime, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let set_at = sqlx::query_scalar(
        r"
            INSERT INTO client_secret_hash (tenant, project, client_id, hash)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (tenant, project, client_id) DO UPDATE SET
                hash = EXCLUDED.hash,
                set_at = now()
            RETURNING set_at
        ",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(client_id)
    .bind(hash)
    .fetch_one(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(set_at)
}

async fn get<'e, E>(
    executor: E,
    tenant: &TenantId,
    project: &ProjectId,
    client_id: &str,
) -> Result<Option<ClientSecretHash>, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let hash = sqlx::query_as::<_, ClientSecretHash>(
        r"
            SELECT hash, set_at
            FROM client_secret_hash
            WHERE tenant = $1 AND project = $2 AND client_id = $3
        ",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(client_id)
    .fetch_optional(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(hash)
}

async fn delete<'e, E>(
    executor: E,
    tenant: &TenantId,
    project: &ProjectId,
    client_id: &str,
) -> Result<bool, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let result = sqlx::query(
        "DELETE FROM client_secret_hash WHERE tenant = $1 AND project = $2 AND client_id = $3",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(client_id)
    .execute(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(result.rows_affected() == 1)
}

impl ClientSecretHashProvider for PGConnection {
    async fn put_client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
        hash: &str,
    ) -> Result<OffsetDateTime, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => put(pool, tenant, project, client_id, hash).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                put(&mut **tx, tenant, project, client_id, hash).await
            }
        }
    }

    async fn client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
    ) -> Result<Option<ClientSecretHash>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => get(pool, tenant, project, client_id).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                get(&mut **tx, tenant, project, client_id).await
            }
        }
    }

    async fn delete_client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
    ) -> Result<bool, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => delete(pool, tenant, project, client_id).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                delete(&mut **tx, tenant, project, client_id).await
            }
        }
    }
}
