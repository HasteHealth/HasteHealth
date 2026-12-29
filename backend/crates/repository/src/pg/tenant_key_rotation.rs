use crate::{
    pg::{PGConnection, StoreError},
    tenant_key::TenantKey,
    tenant_key_rotation::{OwnedTenantKey, OwnedTenantSecret, TenantKeyRotation, TenantKeyStatus},
    tenant_secret::TenantSecret,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use sqlx::{PgConnection, PgExecutor, PgPool};
use std::time::Duration;

async fn status<'e, E>(
    executor: E,
    tenant: Option<&TenantId>,
) -> Result<Vec<TenantKeyStatus>, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let keys = sqlx::query_as::<_, TenantKeyStatus>(
        r"
            SELECT
                key.tenant,
                key.version,
                key.state,
                key.wrapped_by,
                key.wrapped_at,
                key.created_at,
                key.retired_at,
                count(secret.owner) AS secrets
            FROM tenant_key key
            LEFT JOIN tenant_secret secret
                ON secret.tenant = key.tenant AND secret.key_version = key.version
            WHERE $1::text IS NULL OR key.tenant = $1
            GROUP BY key.tenant, key.version
            ORDER BY key.tenant, key.version
        ",
    )
    .bind(tenant.map(AsRef::<str>::as_ref))
    .fetch_all(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(keys)
}

/// Of two rotations at once the second waits for the first, and then
/// replaces the first's key. It waits on the tenant's keys, locked in a
/// statement of their own: the retirement, a later statement, then sees the
/// key the first rotation stored.
async fn rotate(
    connection: &mut PgConnection,
    tenant: &TenantId,
    wrapped_key: &[u8],
    wrapped_by: &str,
) -> Result<Option<TenantKey>, OperationOutcomeError> {
    sqlx::query("SELECT FROM tenant_key WHERE tenant = $1 FOR UPDATE")
        .bind(tenant.as_ref())
        .execute(&mut *connection)
        .await
        .map_err(StoreError::from)?;

    let retired = sqlx::query_scalar::<_, i32>(
        r"
            UPDATE tenant_key SET state = 'retired', retired_at = now()
            WHERE tenant = $1 AND state = 'active'
            RETURNING version
        ",
    )
    .bind(tenant.as_ref())
    .fetch_optional(&mut *connection)
    .await
    .map_err(StoreError::from)?;

    if retired.is_none() {
        return Ok(None);
    }

    let key = sqlx::query_as::<_, TenantKey>(
        r"
            INSERT INTO tenant_key (tenant, version, wrapped_key, wrapped_by)
            SELECT $1, max(version) + 1, $2, $3 FROM tenant_key WHERE tenant = $1
            RETURNING version, wrapped_key, wrapped_by
        ",
    )
    .bind(tenant.as_ref())
    .bind(wrapped_key)
    .bind(wrapped_by)
    .fetch_one(&mut *connection)
    .await
    .map_err(StoreError::from)?;

    Ok(Some(key))
}

async fn rotate_in_transaction(
    pool: &PgPool,
    tenant: &TenantId,
    wrapped_key: &[u8],
    wrapped_by: &str,
) -> Result<Option<TenantKey>, OperationOutcomeError> {
    let mut tx = pool.begin().await.map_err(StoreError::from)?;
    let key = rotate(&mut tx, tenant, wrapped_key, wrapped_by).await?;
    tx.commit().await.map_err(StoreError::from)?;

    Ok(key)
}

async fn since_last_retirement<'e, E>(
    executor: E,
    tenant: Option<&TenantId>,
) -> Result<Option<Duration>, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let seconds = sqlx::query_scalar::<_, Option<f64>>(
        r"
            SELECT EXTRACT(EPOCH FROM now() - max(retired_at))::float8
            FROM tenant_key
            WHERE $1::text IS NULL OR tenant = $1
        ",
    )
    .bind(tenant.map(AsRef::<str>::as_ref))
    .fetch_one(executor)
    .await
    .map_err(StoreError::from)?;

    // A retirement is never in the future of the database's own clock.
    Ok(seconds.map(|seconds| Duration::from_secs_f64(seconds.max(0.0))))
}

async fn secrets_under_retired_keys<'e, E>(
    executor: E,
    tenant: &TenantId,
    active_version: i32,
    after_kind_and_owner: Option<(&str, &str)>,
    limit: i64,
) -> Result<Vec<OwnedTenantSecret>, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let (after_kind, after_owner) = after_kind_and_owner.unzip();
    let secrets = sqlx::query_as::<_, (String, String, i32, Vec<u8>, Vec<u8>)>(
        r"
            SELECT kind, owner, key_version, nonce, ciphertext
            FROM tenant_secret
            WHERE tenant = $1 AND key_version <> $2
                AND ($3::text IS NULL OR (kind, owner) > ($3, $4))
            ORDER BY kind, owner
            LIMIT $5
        ",
    )
    .bind(tenant.as_ref())
    .bind(active_version)
    .bind(after_kind)
    .bind(after_owner)
    .bind(limit)
    .fetch_all(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(secrets
        .into_iter()
        .map(
            |(kind, owner, key_version, nonce, ciphertext)| OwnedTenantSecret {
                kind,
                owner,
                stored: TenantSecret {
                    key_version,
                    nonce,
                    ciphertext,
                },
            },
        )
        .collect())
}

async fn keys_not_wrapped_by<'e, E>(
    executor: E,
    wrapped_by: &str,
    after_tenant_and_version: Option<(&str, i32)>,
    limit: i64,
) -> Result<Vec<OwnedTenantKey>, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let (after_tenant, after_version) = after_tenant_and_version.unzip();
    let keys = sqlx::query_as::<_, (String, i32, Vec<u8>, String)>(
        r"
            SELECT tenant, version, wrapped_key, wrapped_by
            FROM tenant_key
            WHERE wrapped_by <> $1
                AND ($2::text IS NULL OR (tenant, version) > ($2, $3))
            ORDER BY tenant, version
            LIMIT $4
        ",
    )
    .bind(wrapped_by)
    .bind(after_tenant)
    .bind(after_version)
    .bind(limit)
    .fetch_all(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(keys
        .into_iter()
        .map(
            |(tenant, version, wrapped_key, wrapped_by)| OwnedTenantKey {
                tenant,
                key: TenantKey {
                    version,
                    wrapped_key,
                    wrapped_by,
                },
            },
        )
        .collect())
}

/// Replaces the wrapped key only while the row still holds `from`.
async fn rewrap<'e, E>(
    executor: E,
    tenant: &TenantId,
    from: &TenantKey,
    wrapped_key: &[u8],
    wrapped_by: &str,
) -> Result<bool, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let result = sqlx::query(
        r"
            UPDATE tenant_key SET wrapped_key = $3, wrapped_by = $4, wrapped_at = now()
            WHERE tenant = $1 AND version = $2 AND wrapped_key = $5 AND wrapped_by = $6
        ",
    )
    .bind(tenant.as_ref())
    .bind(from.version)
    .bind(wrapped_key)
    .bind(wrapped_by)
    .bind(&from.wrapped_key)
    .bind(&from.wrapped_by)
    .execute(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(result.rows_affected() == 1)
}

/// Replaces the row only while it still holds `from`. `set_at` is not named,
/// so it stays.
async fn reencrypt<'e, E>(
    executor: E,
    tenant: &TenantId,
    kind: &str,
    owner: &str,
    from: &TenantSecret,
    to: &TenantSecret,
) -> Result<bool, OperationOutcomeError>
where
    E: PgExecutor<'e>,
{
    let result = sqlx::query(
        r"
            UPDATE tenant_secret SET ciphertext = $4, nonce = $5, key_version = $6
            WHERE tenant = $1 AND kind = $2 AND owner = $3
                AND ciphertext = $7 AND nonce = $8 AND key_version = $9
        ",
    )
    .bind(tenant.as_ref())
    .bind(kind)
    .bind(owner)
    .bind(&to.ciphertext)
    .bind(&to.nonce)
    .bind(to.key_version)
    .bind(&from.ciphertext)
    .bind(&from.nonce)
    .bind(from.key_version)
    .execute(executor)
    .await
    .map_err(StoreError::from)?;

    Ok(result.rows_affected() == 1)
}

impl TenantKeyRotation for PGConnection {
    async fn tenant_key_status(
        &self,
        tenant: Option<&TenantId>,
    ) -> Result<Vec<TenantKeyStatus>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => status(pool, tenant).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                status(&mut **tx, tenant).await
            }
        }
    }

    async fn rotate_tenant_key(
        &self,
        tenant: &TenantId,
        wrapped_key: &[u8],
        wrapped_by: &str,
    ) -> Result<Option<TenantKey>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                rotate_in_transaction(pool, tenant, wrapped_key, wrapped_by).await
            }
            // As for the first key: the caller encrypts with the key it gets,
            // and a rollback would remove it.
            PGConnection::Transaction(..) => Err(StoreError::TenantKeyInTransaction.into()),
        }
    }

    async fn since_last_retirement(
        &self,
        tenant: Option<&TenantId>,
    ) -> Result<Option<Duration>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => since_last_retirement(pool, tenant).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                since_last_retirement(&mut **tx, tenant).await
            }
        }
    }

    async fn tenant_secrets_under_retired_keys(
        &self,
        tenant: &TenantId,
        active_version: i32,
        after_kind_and_owner: Option<(&str, &str)>,
        limit: i64,
    ) -> Result<Vec<OwnedTenantSecret>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                secrets_under_retired_keys(
                    pool,
                    tenant,
                    active_version,
                    after_kind_and_owner,
                    limit,
                )
                .await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                secrets_under_retired_keys(
                    &mut **tx,
                    tenant,
                    active_version,
                    after_kind_and_owner,
                    limit,
                )
                .await
            }
        }
    }

    async fn tenant_keys_not_wrapped_by(
        &self,
        wrapped_by: &str,
        after_tenant_and_version: Option<(&str, i32)>,
        limit: i64,
    ) -> Result<Vec<OwnedTenantKey>, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                keys_not_wrapped_by(pool, wrapped_by, after_tenant_and_version, limit).await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                keys_not_wrapped_by(&mut **tx, wrapped_by, after_tenant_and_version, limit).await
            }
        }
    }

    async fn rewrap_tenant_key(
        &self,
        tenant: &TenantId,
        from: &TenantKey,
        wrapped_key: &[u8],
        wrapped_by: &str,
    ) -> Result<bool, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => {
                rewrap(pool, tenant, from, wrapped_key, wrapped_by).await
            }
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                rewrap(&mut **tx, tenant, from, wrapped_key, wrapped_by).await
            }
        }
    }

    async fn reencrypt_tenant_secret(
        &self,
        tenant: &TenantId,
        kind: &str,
        owner: &str,
        from: &TenantSecret,
        to: &TenantSecret,
    ) -> Result<bool, OperationOutcomeError> {
        match self {
            PGConnection::Pool(pool, _) => reencrypt(pool, tenant, kind, owner, from, to).await,
            PGConnection::Transaction(tx, _, _) => {
                let mut tx = tx.lock().await;
                reencrypt(&mut **tx, tenant, kind, owner, from, to).await
            }
        }
    }
}
