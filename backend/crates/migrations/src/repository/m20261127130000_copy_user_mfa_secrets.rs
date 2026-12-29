//! The step of `20261127130000_copy_user_mfa_secrets.sql`: copies the secret
//! of each TOTP credential that holds it in its own row to the secret store
//! (`tenant_secret`), encrypted under the key of the credential's tenant.
//!
//! Before the secret store, a credential's secret was in its row, encrypted
//! with the local platform key, so that key is what reads it here: the local
//! key `security.platform_key` names, or else the first retired one.
//! The row keeps its copy, which a server from before the secret store goes
//! on reading. A secret that key does not decrypt is logged and left in its
//! row: nothing else can read it either. Nothing is asked of the key when
//! there is nothing to copy, as on a new database.

use haste_encryption::{
    Encryptor as _, encryption::aes::AesGcmEncryptor, traits::EncryptionResult,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_repository::tenant_secret::TenantSecretKind;
use haste_server::{
    config::{LocalKeyConfig, PlatformKey},
    tenant_secrets,
};
use sqlx::PgConnection;

use super::Context;
use crate::{StepFuture, failed};

const KIND: TenantSecretKind = TenantSecretKind::MfaTotp;

const COPY_FAILED: &str = "Failed to copy MFA secrets to the secret store";
const KEY_NOT_AVAILABLE: &str = "MFA secrets are to be copied to the secret store, and the local platform key (`security.platform_key`), which decrypts them, is not available";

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
        .map_err(|error| failed(COPY_FAILED, error))?;
    if credentials.is_empty() {
        return Ok(());
    }

    let old_key = old_key(context).await?;
    let (mut copied, mut unreadable) = (0_usize, 0_usize);
    for credential in credentials {
        let Ok(secret) = old_key.decrypt(&EncryptionResult {
            nonce: credential.secret_nonce,
            ciphertext: credential.secret_ciphertext,
        }) else {
            unreadable += 1;
            tracing::warn!(
                tenant = %credential.tenant,
                credential = %credential.id,
                "The local platform key does not decrypt an MFA secret. It stays in its credential's row."
            );
            continue;
        };

        let stored = tenant_secrets::encrypt(
            &context.tenant_keys,
            &credential.tenant,
            KIND,
            &credential.id,
            &secret,
        )
        .await?;
        sqlx::query(STORE)
            .bind(credential.tenant.as_ref())
            .bind(KIND.as_str())
            .bind(&credential.id)
            .bind(stored.ciphertext)
            .bind(stored.nonce)
            .bind(stored.key_version)
            .execute(&mut *connection)
            .await
            .map_err(|error| failed(COPY_FAILED, error))?;
        copied += 1;
    }

    tracing::info!(
        copied,
        unreadable,
        "Copied MFA secrets to the secret store."
    );
    Ok(())
}

/// The local platform key, which encrypted the secrets in the rows.
async fn old_key(context: &Context) -> Result<AesGcmEncryptor, OperationOutcomeError> {
    let security = &context.config.security;
    let Some(name) = security
        .platform_key
        .iter()
        .chain(&security.retired_platform_keys)
        .find_map(|key| match key {
            PlatformKey::Local(LocalKeyConfig { name }) => Some(name.as_str()),
            PlatformKey::AwsKms(_) => None,
        })
    else {
        return Err(failed(
            KEY_NOT_AVAILABLE,
            "the settings name no local platform key",
        ));
    };
    let key = context
        .secret_provider
        .get_secret(name)
        .await
        .map_err(|error| failed(KEY_NOT_AVAILABLE, error))?;
    AesGcmEncryptor::new(key.expose_bytes()).map_err(|error| failed(KEY_NOT_AVAILABLE, error))
}
