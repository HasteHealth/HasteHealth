//! The client secret the server authenticates with to an identity provider:
//! stored encrypted under its tenant's key in `tenant_secret`, and read back
//! for the token request of a federated login.
//!
//! The provider says which stored secret is its own. Its
//! `oidc.client.secret` carries the time the secret was set
//! (`secret-set-at`), and the secret is stored under the same time. A stored
//! secret counts only for a provider whose marker matches it, so one left
//! from a deleted provider, or replaced since, is never sent for a provider
//! written later with the same id.
//!
//! A provider last written before secrets moved to the store still holds the
//! secret itself, which is sent until the provider is written again.

use crate::{auth_n::client_secret::offset_date_time, tenant_secrets::TenantSecrets};
use haste_fhir_model::{shared::generated::resources::IdentityProvider, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_repository::{
    secret_elements,
    tenant_key::TenantKeyProvider,
    tenant_secret::{TenantSecretKind, TenantSecretProvider},
};

/// The client secret `provider`, as stored in `tenant`, has now: `None` when
/// it has none, or when its marker names a secret that is not stored.
///
/// # Errors
///
/// Returns an error when the secret cannot be read or decrypted.
pub async fn current<KeyStore, SecretStore>(
    secrets: &TenantSecrets<'_, KeyStore, SecretStore>,
    tenant: &TenantId,
    provider: &IdentityProvider,
) -> Result<Option<String>, OperationOutcomeError>
where
    KeyStore: TenantKeyProvider + Send + Sync + 'static,
    SecretStore: TenantSecretProvider + Sync,
{
    let element = provider
        .oidc
        .as_ref()
        .and_then(|oidc| oidc.client.secret.as_deref());
    let Some(element) = element else {
        return Ok(None);
    };

    match (secret_elements::set_at(element), provider.id.as_deref()) {
        (Some(set_at), Some(id)) => secrets
            .get_set_at(
                tenant,
                TenantSecretKind::IdpClientSecret,
                id,
                offset_date_time(set_at),
            )
            .await?
            .map(|secret| String::from_utf8(secret.expose_bytes().to_vec()))
            .transpose()
            .map_err(|_| {
                OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "The identity provider's stored client secret is not text.".to_string(),
                )
            }),
        (Some(_), None) => Ok(None),
        (None, _) => Ok(element.value.clone().filter(|secret| !secret.is_empty())),
    }
}

#[cfg(test)]
mod tests {
    //! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
    //! admin-capable connection string (`sqlx::test` creates and drops an
    //! ephemeral database per test).

    use super::*;
    use crate::tenant_keys::{
        TenantKeys,
        tests::{tenant as tenant_of, wrapper},
    };
    use haste_fhir_model::{shared::generated::resources::IdentityProviderOidc, types::FHIRString};
    use haste_repository::pg::PGConnection;
    use sqlx::PgPool;
    use std::sync::Arc;

    fn tenant() -> TenantId {
        tenant_of("acme")
    }

    /// The tenant `acme`, the keys of tenants and the repository they and
    /// the secrets are kept in.
    async fn keys(pool: PgPool) -> sqlx::Result<(TenantKeys<PGConnection>, Arc<PGConnection>)> {
        sqlx::query("INSERT INTO tenants (id) VALUES ('acme')")
            .execute(&pool)
            .await?;
        let repo = Arc::new(PGConnection::pool(pool));
        Ok((
            TenantKeys::new(repo.clone(), Some(wrapper("PLATFORM_KEY"))),
            repo,
        ))
    }

    fn provider(secret: Option<FHIRString>) -> IdentityProvider {
        let mut oidc = IdentityProviderOidc::default();
        oidc.client.secret = secret.map(Box::new);
        IdentityProvider {
            id: Some("idp-1".to_string()),
            oidc: Some(oidc),
            ..Default::default()
        }
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn the_secret_its_marker_names_is_read_back(pool: PgPool) -> sqlx::Result<()> {
        let (keys, repo) = keys(pool).await?;
        let secrets = TenantSecrets::new(&keys, repo.as_ref());
        let set_at = 1_800_000_000_123_456;
        secrets
            .put_set_at(
                &tenant(),
                TenantSecretKind::IdpClientSecret,
                "idp-1",
                b"idp-s3cret",
                offset_date_time(set_at),
            )
            .await
            .unwrap();

        let stored = provider(Some(secret_elements::stored_secret(set_at)));
        assert_eq!(
            current(&secrets, &tenant(), &stored).await.unwrap(),
            Some("idp-s3cret".to_string())
        );
        Ok(())
    }

    /// A secret stored for the id at another time is one a deleted provider
    /// left, or one replaced since: it is not this provider's.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_secret_set_at_another_time_is_not_the_providers(pool: PgPool) -> sqlx::Result<()> {
        let (keys, repo) = keys(pool).await?;
        let secrets = TenantSecrets::new(&keys, repo.as_ref());
        let set_at = 1_800_000_000_123_456;
        secrets
            .put_set_at(
                &tenant(),
                TenantSecretKind::IdpClientSecret,
                "idp-1",
                b"idp-s3cret",
                offset_date_time(set_at),
            )
            .await
            .unwrap();

        for other in [set_at - 1, set_at + 1] {
            let stored = provider(Some(secret_elements::stored_secret(other)));
            assert_eq!(current(&secrets, &tenant(), &stored).await.unwrap(), None);
        }

        let without_id = IdentityProvider {
            id: None,
            ..provider(Some(secret_elements::stored_secret(set_at)))
        };
        assert_eq!(
            current(&secrets, &tenant(), &without_id).await.unwrap(),
            None
        );
        Ok(())
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_secret_still_in_the_provider_is_used(pool: PgPool) -> sqlx::Result<()> {
        let (keys, repo) = keys(pool).await?;
        let secrets = TenantSecrets::new(&keys, repo.as_ref());

        let legacy = provider(Some(FHIRString {
            value: Some("legacy".to_string()),
            ..Default::default()
        }));
        assert_eq!(
            current(&secrets, &tenant(), &legacy).await.unwrap(),
            Some("legacy".to_string())
        );
        assert_eq!(
            current(&secrets, &tenant(), &provider(None)).await.unwrap(),
            None
        );
        Ok(())
    }
}
