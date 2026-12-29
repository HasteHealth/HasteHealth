use crate::{
    auth_n::error::AuthError, services::ServerState, tenant_keys::TenantKeys,
    tenant_secrets::TenantSecrets,
};
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::TenantId;
use haste_repository::{
    Repository,
    admin::TenantModelAdmin,
    tenant_key::TenantKeyProvider,
    tenant_secret::{TenantSecretKind, TenantSecretProvider},
    types::{
        mfa::{UserMFACredential, UserMFACredentialCreate},
        user::User,
    },
};

fn parse_totp_algorithm(algorithm: &str) -> Result<totp_rs::Algorithm, OperationOutcomeError> {
    match algorithm {
        "SHA1" => Ok(totp_rs::Algorithm::SHA1),
        "SHA256" => Ok(totp_rs::Algorithm::SHA256),
        "SHA512" => Ok(totp_rs::Algorithm::SHA512),
        other => {
            tracing::error!(
                algorithm = other,
                "Unrecognized TOTP algorithm stored for MFA credential"
            );

            Err(OperationOutcomeError::error(
                IssueType::exception(),
                "Could not generate TOTP for MFA".to_string(),
            ))
        }
    }
}

/// Creates a credential whose secret is `secret`.
///
/// The secret is stored in the secret store, encrypted under the tenant's
/// key, as the `mfa_totp` secret of the credential's id. The credential and
/// its secret are stored together or not at all.
pub async fn create_credential<Repo>(
    repo: &Repo,
    tenant_keys: &TenantKeys<Repo>,
    tenant: &TenantId,
    new_credential: UserMFACredentialCreate,
    secret: &[u8],
) -> Result<UserMFACredential, OperationOutcomeError>
where
    Repo: Repository + Send + Sync + 'static,
{
    // Dropped before it is committed, the transaction rolls back.
    let transaction = repo.transaction(false).await?;

    let credential = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::create(
        &transaction,
        tenant,
        new_credential,
    )
    .await?;
    let credential_id = credential
        .id
        .as_deref()
        .ok_or(AuthError::MfaCredentialMissingId)?;

    TenantSecrets::new(tenant_keys, &transaction)
        .put(
            tenant,
            TenantSecretKind::MfaTotp,
            credential_id,
            secret,
            None,
        )
        .await?;

    transaction.commit().await?;

    Ok(credential)
}

/// The secret of a credential: the `mfa_totp` secret of the credential's id
/// in the secret store.
pub async fn totp_secret<KeyStore, SecretStore>(
    secrets: &TenantSecrets<'_, KeyStore, SecretStore>,
    credential: &UserMFACredential,
) -> Result<Vec<u8>, OperationOutcomeError>
where
    KeyStore: TenantKeyProvider + Send + Sync + 'static,
    SecretStore: TenantSecretProvider + Sync,
{
    let credential_id = credential
        .id
        .as_deref()
        .ok_or(AuthError::MfaCredentialMissingId)?;

    let Some(secret) = secrets
        .get(
            &credential.tenant,
            TenantSecretKind::MfaTotp,
            credential_id,
            None,
        )
        .await?
    else {
        tracing::error!(
            tenant = %credential.tenant,
            credential = credential_id,
            "MFA credential has no secret"
        );
        return Err(AuthError::MfaCredentialMissingSecret.into());
    };

    Ok(secret.expose_bytes().to_vec())
}

pub async fn user_mfa_to_totp<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    user: &User,
    user_mfa_credential: UserMFACredential,
) -> Result<totp_rs::Totp, OperationOutcomeError> {
    let secret = totp_secret(&state.tenant_secrets(), &user_mfa_credential).await?;

    let totp = totp_rs::Builder::new()
        .with_algorithm(parse_totp_algorithm(&user_mfa_credential.totp_algorithm)?)
        .with_digits(user_mfa_credential.totp_digits as u8)
        .with_skew(user_mfa_credential.totp_skew as u16)
        .with_step_duration(user_mfa_credential.totp_period as u64)
        .with_secret(secret)
        .with_issuer(Some("Haste Health"))
        .with_account_name(user.email.clone().unwrap_or(user.id.clone()))
        .build()
        .map_err(|e| {
            tracing::error!(error = ?e);

            OperationOutcomeError::error(
                IssueType::exception(),
                "Could not generate TOTP for MFA".to_string(),
            )
        })?;

    Ok(totp)
}
