use crate::{
    auth_n::{
        client_secret::{self, Current},
        constant_time,
        oidc::{
            error::OIDCError,
            extract::client_app::find_client_app,
            routes::token::{ClientCredentialsMethod, client_credentials_to_token_response},
            schemas::token_body::{OAuth2TokenBody, OAuth2TokenBodyGrantType},
        },
    },
    extract::{
        basic_credentials::BasicCredentialsHeader,
        path_tenant::{ProjectIdentifier, TenantIdentifier},
    },
    services::ServerState,
};
use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use axum_extra::extract::Cached;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{Repository, client_secret_hash::ClientSecretHash};

use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

/// How long a token minted for a Basic-auth credential is reused before the
/// credential is checked against the client application again. Until then
/// each use still checks that the client has the secret it was minted for.
const CACHED_TOKEN_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Hash, PartialEq, Eq)]
struct CacheTokenKey([u8; 32]);
impl CacheTokenKey {
    fn new(tenant: &TenantId, project: &ProjectId, client_id: &str, client_secret: &str) -> Self {
        let mut hasher = Sha256::new();
        // Length-prefixed so that no two different credentials can digest to the
        // same byte string by shifting characters across the field boundaries.
        for part in [tenant.as_ref(), project.as_ref(), client_id, client_secret] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part.as_bytes());
        }

        Self(hasher.finalize().into())
    }
}

/// The secret a cached token was minted for.
#[derive(Clone)]
enum CheckedSecret {
    /// The hash the secret was checked against, with when it was set.
    Hash(ClientSecretHash),
    /// The secret itself, held by a client last written before secrets were
    /// hashed: compared again on each use.
    Plain,
}

#[derive(Clone)]
struct CachedToken {
    access_token: String,
    checked: CheckedSecret,
}

/// The secret `client_id` has now, as a cached token records it. `None` when
/// it has none, or it cannot be read: such a token is not cached.
async fn checked_secret<Repo, Search, Terminology>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    project: &ProjectId,
    client_id: &str,
) -> Option<CheckedSecret>
where
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync + 'static,
{
    let client = find_client_app(
        state,
        tenant.clone(),
        project.clone(),
        client_id.to_string(),
    )
    .await
    .ok()?;
    match client_secret::current(state.repo.as_ref(), tenant, project, &client)
        .await
        .ok()?
    {
        Current::Hash(hash) => Some(CheckedSecret::Hash(hash)),
        Current::Plain(_) => Some(CheckedSecret::Plain),
        Current::None => None,
    }
}

/// Whether `client_id` still has the secret `checked` records, and it is
/// `presented`: the client was not deleted, written again without it, or
/// given another since the token was minted.
async fn still_checked<Repo, Search, Terminology>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    project: &ProjectId,
    client_id: &str,
    presented: &str,
    checked: &CheckedSecret,
) -> bool
where
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync + 'static,
{
    let Ok(client) = find_client_app(
        state,
        tenant.clone(),
        project.clone(),
        client_id.to_string(),
    )
    .await
    else {
        return false;
    };
    match (
        client_secret::current(state.repo.as_ref(), tenant, project, &client).await,
        checked,
    ) {
        (Ok(Current::Hash(now)), CheckedSecret::Hash(then)) => &now == then,
        (Ok(Current::Plain(secret)), CheckedSecret::Plain) => {
            constant_time::str_eq(&secret, presented)
        }
        _ => false,
    }
}

// Token creation is expensive so caching for performance.
static CACHED_BASIC_TOKENS: LazyLock<moka::future::Cache<CacheTokenKey, CachedToken>> =
    LazyLock::new(|| {
        moka::future::Cache::builder()
            .time_to_live(CACHED_TOKEN_TTL)
            .build()
    });

pub async fn basic_auth_middleware<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    // run the `HeaderMap` extractor
    BasicCredentialsHeader(credentials): BasicCredentialsHeader,
    // you can also add more extractors here but the last
    // extractor must implement `FromRequest` which
    // `Request` does
    mut request: Request,
    next: Next,
) -> Result<Response, OIDCError> {
    if let Some(credentials) = credentials {
        let key = CacheTokenKey::new(&tenant, &project, &credentials.0, &credentials.1);
        let cached = match CACHED_BASIC_TOKENS.get(&key).await {
            Some(cached)
                if still_checked(
                    &state,
                    &tenant,
                    &project,
                    &credentials.0,
                    &credentials.1,
                    &cached.checked,
                )
                .await =>
            {
                Some(cached.access_token)
            }
            Some(_) => {
                CACHED_BASIC_TOKENS.invalidate(&key).await;
                None
            }
            None => None,
        };

        let access_token = if let Some(access_token) = cached {
            access_token
        } else {
            // Read before the token is minted: if the secret changes in
            // between, the cached token no longer matches and is not used.
            let checked = checked_secret(&state, &tenant, &project, &credentials.0).await;
            let access_token = client_credentials_to_token_response(
                state.as_ref(),
                &tenant,
                &project,
                &None,
                &OAuth2TokenBody {
                    client_id: Some(credentials.0.clone()),
                    client_secret: Some(credentials.1.clone()),
                    client_assertion: None,
                    client_assertion_type: None,
                    code: None,
                    code_verifier: None,
                    grant_type: OAuth2TokenBodyGrantType::ClientCredentials,
                    redirect_uri: None,
                    refresh_token: None,
                    scope: None,
                },
                ClientCredentialsMethod::BasicAuth,
            )
            .await?
            .access_token;

            if let Some(checked) = checked {
                CACHED_BASIC_TOKENS
                    .insert(
                        key,
                        CachedToken {
                            access_token: access_token.clone(),
                            checked,
                        },
                    )
                    .await;
            }
            access_token
        };

        request.headers_mut().insert(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {access_token}").parse().unwrap(),
        );
    }

    Ok(next.run(request).await)
}
