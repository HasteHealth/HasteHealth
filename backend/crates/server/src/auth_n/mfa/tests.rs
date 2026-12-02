//! Where the secret of a TOTP credential is stored and read, against a real
//! database. The migration that copies the secrets stored before is tested in
//! `haste-migrations`.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string, as the tests of `haste-repository` do
//! (`sqlx::test` creates and drops an ephemeral database per test).

use super::utilities::{create_credential, get_aes_encryptor, totp_secret};
use crate::{
    config::{SecurityConfig, ServerConfig},
    tenant_keys::{
        TenantKeys,
        tests::{StaticSecrets, wrapper},
    },
    tenant_secrets::TenantSecrets,
};
use haste_encryption::{Encryptor as _, encryption::aes::AesGcmEncryptor};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    tenant_secret::TenantSecretKind::MfaTotp,
    types::{
        mfa::{MFACredentialType, MFAKey, UserMFACredential, UserMFACredentialCreate},
        scope::UserId,
    },
};
use sqlx::PgPool;
use std::sync::Arc;

/// The secret name `security.aes_key` holds: the key that encrypted every
/// secret before the secret store, and that wraps the tenant keys now.
const AES_KEY: &str = "PLATFORM_KEY";

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

fn config(aes_key: Option<&str>) -> ServerConfig {
    ServerConfig {
        security: SecurityConfig {
            aes_key: aes_key.map(str::to_string),
            ..SecurityConfig::default()
        },
        ..ServerConfig::default()
    }
}

/// The key `secret_name` names, as credentials used it for their own row.
async fn old_key(secret_name: &str) -> AesGcmEncryptor {
    get_aes_encryptor(&StaticSecrets, &config(Some(secret_name)))
        .await
        .unwrap()
}

/// The parts of a server that MFA secrets go through, on a database with the
/// tenants `acme` and `globex`, each with a user `ann`.
struct Server {
    pool: PgPool,
    repo: Arc<PGConnection>,
    tenant_keys: TenantKeys<PGConnection>,
    config: ServerConfig,
}

impl Server {
    /// A server configured with `security.aes_key`.
    async fn new(pool: PgPool) -> sqlx::Result<Self> {
        Self::with_aes_key(pool, Some(AES_KEY)).await
    }

    async fn with_aes_key(pool: PgPool, aes_key: Option<&str>) -> sqlx::Result<Self> {
        sqlx::query("INSERT INTO tenants (id) VALUES ('acme'), ('globex') ON CONFLICT DO NOTHING")
            .execute(&pool)
            .await?;
        sqlx::query(
            r"
                INSERT INTO users (tenant, id, email, role)
                VALUES ('acme', 'ann', 'ann@example.com', 'member'), ('globex', 'ann', 'ann@example.com', 'member')
                ON CONFLICT DO NOTHING
            ",
        )
        .execute(&pool)
        .await?;

        let repo = Arc::new(PGConnection::pool(pool.clone()));
        Ok(Self {
            pool,
            tenant_keys: TenantKeys::new(repo.clone(), aes_key.map(wrapper)),
            repo,
            config: config(aes_key),
        })
    }

    fn secrets(&self) -> TenantSecrets<'_, PGConnection, PGConnection> {
        TenantSecrets::new(&self.tenant_keys, self.repo.as_ref())
    }

    /// Creates a credential of `ann` as the server does now.
    async fn create_credential(
        &self,
        tenant_id: &str,
        secret: &[u8],
    ) -> Result<UserMFACredential, OperationOutcomeError> {
        create_credential(
            self.repo.as_ref(),
            &self.tenant_keys,
            &tenant(tenant_id),
            UserMFACredentialCreate {
                user_id: UserId::new("ann".to_string()),
                credential_type: MFACredentialType::TOTP,
                totp_algorithm: None,
                totp_digits: None,
                totp_period: None,
                totp_skew: None,
            },
            secret,
        )
        .await
    }

    /// Creates a credential of `ann` as the server did before the secret
    /// store: `secret` is in the credential's own row, encrypted with
    /// `old_key`. Answers the credential's id.
    async fn create_credential_with_own_secret(
        &self,
        tenant_id: &str,
        secret: &[u8],
        old_key: &AesGcmEncryptor,
    ) -> sqlx::Result<String> {
        let encrypted = old_key.encrypt(secret).unwrap();
        sqlx::query_scalar(
            r"
                INSERT INTO user_mfa_credential (tenant, user_id, credential_type, secret_ciphertext, secret_nonce, key_id)
                VALUES ($1, 'ann', 'totp', $2, $3, $4)
                RETURNING id::TEXT
            ",
        )
        .bind(tenant_id)
        .bind(encrypted.ciphertext)
        .bind(encrypted.nonce)
        .bind(AES_KEY)
        .fetch_one(&self.pool)
        .await
    }

    async fn credential(&self, tenant_id: &str, id: &str) -> UserMFACredential {
        TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::read(
            self.repo.as_ref(),
            &tenant(tenant_id),
            &MFAKey::new(UserId::new("ann".to_string()), id.to_string()),
        )
        .await
        .unwrap()
        .unwrap()
    }

    /// The secret the server uses for the credential.
    async fn totp_secret(
        &self,
        tenant_id: &str,
        id: &str,
    ) -> Result<Vec<u8>, OperationOutcomeError> {
        totp_secret(
            &self.secrets(),
            &StaticSecrets,
            &self.config,
            &self.credential(tenant_id, id).await,
        )
        .await
    }

    /// The secret the store holds for the credential.
    async fn stored_secret(&self, tenant_id: &str, id: &str) -> Option<Vec<u8>> {
        self.secrets()
            .get(&tenant(tenant_id), MfaTotp, id)
            .await
            .unwrap()
            .map(|secret| secret.expose_bytes().to_vec())
    }

    /// The rows of the secret store, as they are.
    async fn store_rows(&self) -> sqlx::Result<Vec<(String, String, Vec<u8>, Vec<u8>, i32)>> {
        sqlx::query_as(
            "SELECT tenant, owner, ciphertext, nonce, key_version FROM tenant_secret ORDER BY tenant, owner",
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn credential_count(&self) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT count(*) FROM user_mfa_credential")
            .fetch_one(&self.pool)
            .await
    }
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_new_credential_keeps_its_secret_in_the_store(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;

    let credential = server
        .create_credential("acme", b"totp-secret")
        .await
        .unwrap();
    let id = credential.id.clone().unwrap();

    // Nothing of the secret is in the credential's row.
    assert_eq!(credential.secret_ciphertext, None);
    assert_eq!(credential.secret_nonce, None);
    assert_eq!(credential.key_id, None);
    // It is in the store, under the credential's id and the tenant's key.
    let rows = server.store_rows().await?;
    assert_eq!(rows.len(), 1);
    let (row_tenant, owner, ciphertext, _, key_version) = &rows[0];
    assert_eq!(
        (row_tenant.as_str(), owner.as_str(), *key_version),
        ("acme", id.as_str(), 1)
    );
    assert!(
        !ciphertext
            .windows(b"totp-secret".len())
            .any(|window| window == b"totp-secret")
    );
    assert_eq!(
        server.totp_secret("acme", &id).await.unwrap(),
        b"totp-secret"
    );
    Ok(())
}

/// Each credential has its own secret, also the same user's in two tenants.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn each_credential_has_its_own_secret(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;
    let mut credentials = Vec::new();
    for (tenant_id, secret) in [
        ("acme", &b"acme-one"[..]),
        ("acme", b"acme-two"),
        ("globex", b"globex-one"),
    ] {
        let credential = server.create_credential(tenant_id, secret).await.unwrap();
        credentials.push((tenant_id, credential.id.unwrap(), secret));
    }

    for (tenant_id, id, secret) in credentials {
        assert_eq!(server.totp_secret(tenant_id, &id).await.unwrap(), secret);
    }
    Ok(())
}

/// Without a secret a credential would be of no use, so it is not left behind
/// when the secret cannot be stored.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_credential_is_not_created_without_its_secret(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::with_aes_key(pool, None).await?;

    assert!(
        server
            .create_credential("acme", b"totp-secret")
            .await
            .is_err()
    );

    assert_eq!(server.credential_count().await?, 0);
    assert!(server.store_rows().await?.is_empty());
    Ok(())
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_deleted_credential_leaves_no_secret(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;
    let deleted = server
        .create_credential("acme", b"deleted")
        .await
        .unwrap()
        .id
        .unwrap();
    let kept = server
        .create_credential("acme", b"kept")
        .await
        .unwrap()
        .id
        .unwrap();

    TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::delete(
        server.repo.as_ref(),
        &tenant("acme"),
        &MFAKey::new(UserId::new("ann".to_string()), deleted.clone()),
    )
    .await
    .unwrap();

    assert_eq!(server.stored_secret("acme", &deleted).await, None);
    assert_eq!(
        server.stored_secret("acme", &kept).await.as_deref(),
        Some(&b"kept"[..])
    );
    Ok(())
}

/// A credential created before the secret store works as it did.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_secret_in_the_credentials_own_row_is_still_read(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;
    let id = server
        .create_credential_with_own_secret("acme", b"old-secret", &old_key(AES_KEY).await)
        .await?;

    assert_eq!(
        server.totp_secret("acme", &id).await.unwrap(),
        b"old-secret"
    );
    assert!(server.store_rows().await?.is_empty());
    Ok(())
}

/// Once a secret is in the store, that is the one the server uses.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_store_is_read_before_the_credentials_own_row(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;
    let id = server
        .create_credential_with_own_secret("acme", b"from-the-row", &old_key(AES_KEY).await)
        .await?;
    server
        .secrets()
        .put(&tenant("acme"), MfaTotp, &id, b"from-the-store")
        .await
        .unwrap();

    assert_eq!(
        server.totp_secret("acme", &id).await.unwrap(),
        b"from-the-store"
    );
    Ok(())
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_credential_without_a_secret_is_an_error(pool: PgPool) -> sqlx::Result<()> {
    let server = Server::new(pool).await?;
    let id = server
        .create_credential("acme", b"totp-secret")
        .await
        .unwrap()
        .id
        .unwrap();
    sqlx::query("DELETE FROM tenant_secret")
        .execute(&server.pool)
        .await?;

    let error = server.totp_secret("acme", &id).await.unwrap_err();

    assert!(format!("{error:?}").contains("has no secret"), "{error:?}");
    Ok(())
}
