//! The step of `20261127130000_copy_user_mfa_secrets.sql`: copies the secret
//! of each TOTP credential that holds it in its own row to the secret store
//! (`tenant_secret`), encrypted under the key of the credential's tenant.
//!
//! Before the secret store, a credential's secret was in its row, encrypted
//! with the key `security.aes_key` names. The row keeps its copy, which a
//! server from before the secret store goes on reading. A secret that key
//! does not decrypt is logged and left in its row: nothing else can read it
//! either. Nothing is asked of the key when there is nothing to copy, as on a
//! new database.

use haste_encryption::{
    Encryptor as _, encryption::aes::AesGcmEncryptor, traits::EncryptionResult,
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::TenantId;
use haste_repository::tenant_secret::TenantSecretKind;
use haste_server::tenant_secrets;
use sqlx::PgConnection;

use super::Context;
use crate::StepFuture;

const KIND: TenantSecretKind = TenantSecretKind::MfaTotp;

#[derive(OperationOutcomeError, Debug)]
enum CopyError {
    #[fatal(
        code = "exception",
        diagnostic = "Failed to copy MFA secrets to the secret store: {arg0}"
    )]
    Database(#[from] sqlx::Error),
    #[fatal(
        code = "exception",
        diagnostic = "MFA secrets are to be copied to the secret store, and the key `security.aes_key` names, which decrypts them, is not available: {arg0}"
    )]
    KeyNotAvailable(String),
}

/// A credential whose secret is in its own row only.
#[derive(sqlx::FromRow)]
struct Credential {
    tenant: TenantId,
    id: String,
    secret_nonce: Vec<u8>,
    secret_ciphertext: Vec<u8>,
}

/// The credentials whose secret is in their own row only. `FOR SHARE`: a
/// credential deleted while its secret is on the way to the store would leave
/// the secret behind, so a delete waits until the copy commits.
const CREDENTIALS: &str = r"
    SELECT
        credential.tenant,
        credential.id::text AS id,
        credential.secret_nonce,
        credential.secret_ciphertext
    FROM user_mfa_credential credential
    WHERE credential.secret_ciphertext IS NOT NULL
        AND NOT EXISTS (
            SELECT 1 FROM tenant_secret secret
            WHERE secret.tenant = credential.tenant
                AND secret.kind = $1
                AND secret.owner = credential.id::text
        )
    ORDER BY credential.tenant, credential.id
    FOR SHARE OF credential
";

const STORE: &str = r"
    INSERT INTO tenant_secret (tenant, kind, owner, ciphertext, nonce, key_version)
    VALUES ($1, $2, $3, $4, $5, $6)
";

pub(super) fn run<'c>(connection: &'c mut PgConnection, context: &'c Context) -> StepFuture<'c> {
    Box::pin(copy_secrets(connection, context))
}

async fn copy_secrets(
    connection: &mut PgConnection,
    context: &Context,
) -> Result<(), OperationOutcomeError> {
    let credentials: Vec<Credential> = sqlx::query_as(CREDENTIALS)
        .bind(KIND.as_str())
        .fetch_all(&mut *connection)
        .await
        .map_err(CopyError::from)?;
    if credentials.is_empty() {
        return Ok(());
    }

    let old_key = old_key(context).await?;
    let (mut copied, mut unreadable) = (0_usize, 0_usize);
    for Credential {
        tenant,
        id,
        secret_nonce,
        secret_ciphertext,
    } in credentials
    {
        let Ok(secret) = old_key.decrypt(&EncryptionResult {
            nonce: secret_nonce,
            ciphertext: secret_ciphertext,
        }) else {
            unreadable += 1;
            tracing::warn!(
                tenant = %tenant,
                credential = %id,
                "The key `security.aes_key` names does not decrypt an MFA secret. It stays in its credential's row."
            );
            continue;
        };

        let stored =
            tenant_secrets::encrypt(&context.tenant_keys, &tenant, KIND, &id, &secret).await?;
        sqlx::query(STORE)
            .bind(tenant.as_ref())
            .bind(KIND.as_str())
            .bind(&id)
            .bind(stored.ciphertext)
            .bind(stored.nonce)
            .bind(stored.key_version)
            .execute(&mut *connection)
            .await
            .map_err(CopyError::from)?;
        copied += 1;
    }

    tracing::info!(
        copied,
        unreadable,
        "Copied MFA secrets to the secret store."
    );
    Ok(())
}

/// The key `security.aes_key` names, which encrypted the secrets in the rows.
async fn old_key(context: &Context) -> Result<AesGcmEncryptor, OperationOutcomeError> {
    let not_available =
        |reason: String| -> OperationOutcomeError { CopyError::KeyNotAvailable(reason).into() };

    let name = context
        .config
        .security
        .aes_key
        .as_deref()
        .ok_or_else(|| not_available("`security.aes_key` is not set".to_string()))?;
    let key = context
        .secret_provider
        .get_secret(name)
        .await
        .map_err(|error| not_available(error.to_string()))?;
    AesGcmEncryptor::new(key.expose_bytes()).map_err(|error| not_available(error.to_string()))
}
