use crate::auth_n::error::AuthError;
use crate::{
    auth_n::oidc::{
        code_verification::{generate_code_challenge, generate_code_verifier},
        extract::client_app::OIDCClientApplication,
        routes::{
            authorize::redirect_authorize_uri, federated::callback::create_federated_callback_url,
        },
    },
    extract::path_tenant::{Project, ProjectIdentifier, TenantIdentifier},
    fhir_client::{FHIRServerClient, ServerCTX},
    services::ServerState,
};
use axum::{
    extract::{OriginalUri, State},
    response::Redirect,
};
use axum_extra::{extract::Cached, routing::TypedPath};
use haste_fhir_client::FHIRClient;
use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_model::{
    shared::generated::resources::{
        IdentityProvider, IdentityProviderOidc, Project as FHIRProject,
    },
    terminology::{BoundCode, IdentityProviderPkceChallengeMethod},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, SupportedFHIRVersions, TenantId};
use haste_rate_limit::RateLimit;
use haste_repository::{
    Repository, types::authorization_code::PKCECodeChallengeMethod, utilities::generate_id,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tower_sessions::Session;
use url::Url;

#[derive(TypedPath, Deserialize)]
#[typed_path("/federated/{identity_provider_id}/initiate")]
pub struct FederatedInitiate {
    pub identity_provider_id: String,
}

pub fn validate_identity_provider_in_project(
    identity_provider_id: &str,
    project: &FHIRProject,
) -> Result<(), OperationOutcomeError> {
    if let Some(identity_providers) = &project.identityProvider {
        for ip_ref in identity_providers {
            if let Some(ref_id) = &ip_ref.reference.as_ref().and_then(|r| r.value.as_ref())
                && ref_id.as_str() == format!("IdentityProvider/{}", identity_provider_id)
            {
                return Ok(());
            }
        }
    }
    Err(OperationOutcomeError::error(
        IssueType::forbidden(),
        "The specified identity provider is not associated with the project.".to_string(),
    ))
}

pub async fn get_idp<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    tenant: &TenantId,
    fhir_client: Arc<FHIRServerClient<Repo, Search, Terminology>>,
    rate_limit: Arc<dyn RateLimit>,
    identity_provider_id: String,
) -> Result<IdentityProvider, OperationOutcomeError> {
    let identity_provider = fhir_client
        .read(
            Arc::new(ServerCTX::system(
                tenant.clone(),
                ProjectId::System,
                SupportedFHIRVersions::SYSTEM_PROJECT,
                fhir_client.clone(),
                rate_limit.clone(),
            )),
            AnyResourceType::IdentityProvider,
            identity_provider_id,
        )
        .await?
        .and_then(|resource| IdentityProvider::try_from(resource).ok())
        .ok_or(AuthError::IdentityProviderNotFound)?;

    Ok(identity_provider)
}

#[derive(Deserialize, Serialize, Clone)]
pub struct IDPSessionInfo {
    pub state: String,
    pub redirect_to: String,
    pub project: ProjectId,
    pub code_verifier: Option<String>,
}

/// Where a session keeps the login started in `tenant` with the identity
/// provider. Neither id holds a `/`.
fn federated_session_info_key(tenant: &TenantId, idp_id: &str) -> String {
    format!("federated_initiate_{}/{}", tenant.as_ref(), idp_id)
}

/// The login the session started in `tenant` with `idp`.
pub async fn get_idp_session_info(
    session: &Session,
    tenant: &TenantId,
    idp: &IdentityProvider,
) -> Result<IDPSessionInfo, OperationOutcomeError> {
    let idp_id = idp
        .id
        .as_ref()
        .ok_or(AuthError::IdentityProviderMissingId)?;

    let info: IDPSessionInfo = session
        .get(federated_session_info_key(tenant, idp_id).as_str())
        .await
        .map_err(|_| {
            OperationOutcomeError::error(
                IssueType::exception(),
                "Failed to retrieve session information.".to_string(),
            )
        })?
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::not_found(),
                "No session information found for the specified identity provider.".to_string(),
            )
        })?;

    Ok(info)
}

async fn set_session_info(
    session: &mut Session,
    tenant: &TenantId,
    project_id: ProjectId,
    idp: &IdentityProvider,
    uri: &OriginalUri,
) -> Result<IDPSessionInfo, OperationOutcomeError> {
    let idp_id = idp
        .id
        .as_ref()
        .ok_or(AuthError::IdentityProviderMissingId)?;

    let state = generate_id(Some(20));

    let mut info = IDPSessionInfo {
        state,
        redirect_to: redirect_authorize_uri(
            uri,
            &FederatedInitiate {
                identity_provider_id: idp_id.clone(),
            }
            .to_string(),
        ),
        project: project_id,
        code_verifier: None,
    };

    if let Some(oidc) = &idp.oidc
        && let Some(pkce) = &oidc.pkce
        && pkce.enabled.as_ref().and_then(|b| b.value).unwrap_or(false)
    {
        let code_verifier = generate_code_verifier();
        info.code_verifier = Some(code_verifier);
    }

    session
        .insert(federated_session_info_key(tenant, idp_id).as_str(), &info)
        .await
        .map_err(|_| {
            OperationOutcomeError::error(
                IssueType::exception(),
                "Failed to set session information.".to_string(),
            )
        })?;

    Ok(info)
}

/// Scopes sent to the identity provider's authorization endpoint.
///
/// `openid` is always requested. The callback identifies the user from the
/// `sub` claim of the id token, and a provider only returns an id token when
/// the request is an OIDC one, so leaving `openid` out of
/// `IdentityProvider.oidc.scopes` breaks the sign-in after the user has
/// already authenticated with the provider.
fn federated_scopes(oidc: &IdentityProviderOidc) -> String {
    let configured = oidc
        .scopes
        .iter()
        .flatten()
        .filter_map(|scope| scope.value.as_deref())
        .filter(|scope| !scope.is_empty() && *scope != "openid");

    std::iter::once("openid")
        .chain(configured)
        .collect::<Vec<_>>()
        .join(" ")
}

fn oidc_pkce_challenge_method(
    challenge: &BoundCode<IdentityProviderPkceChallengeMethod>,
) -> Option<PKCECodeChallengeMethod> {
    if challenge == &IdentityProviderPkceChallengeMethod::s256() {
        Some(PKCECodeChallengeMethod::S256)
    } else {
        None
    }
}

async fn create_federated_authorization_url(
    session: &mut Session,
    tenant: &TenantId,
    project: ProjectId,
    api_uri: &str,
    original_uri: &OriginalUri,
    identity_provider: &IdentityProvider,
) -> Result<Url, OperationOutcomeError> {
    if let Some(oidc) = &identity_provider.oidc {
        let mut authorization_url = oidc
            .authorization_endpoint
            .value
            .as_ref()
            .and_then(|s| Url::parse(s).ok())
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::invalid(),
                    "Invalid authorization endpoint URL for identity provider".to_string(),
                )
            })?;

        let client_id = oidc.client.clientId.value.as_ref().ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Missing client ID for identity provider.".to_string(),
            )
        })?;

        authorization_url.set_query(Some("response_type=code"));
        authorization_url
            .query_pairs_mut()
            .append_pair("client_id", client_id)
            .append_pair("scope", &federated_scopes(oidc))
            .append_pair(
                "redirect_uri",
                &create_federated_callback_url(
                    api_uri,
                    tenant,
                    &identity_provider.id.clone().unwrap_or_default(),
                )?,
            );

        let info =
            set_session_info(session, tenant, project, identity_provider, original_uri).await?;
        authorization_url
            .query_pairs_mut()
            .append_pair("state", &info.state);
        if let Some(code_verifier) = info.code_verifier
            && let Some(challenge_method) = oidc
                .pkce
                .as_ref()
                .and_then(|p| p.code_challenge_method.as_ref())
                .and_then(oidc_pkce_challenge_method)
        {
            let code_challenge = generate_code_challenge(&code_verifier, &challenge_method)?;
            authorization_url
                .query_pairs_mut()
                .append_pair("code_challenge", &code_challenge);
            authorization_url
                .query_pairs_mut()
                .append_pair("code_challenge_method", &String::from(challenge_method));
        }

        Ok(authorization_url)
    } else {
        Err(AuthError::IdentityProviderNotFound.into())
    }
}

pub async fn federated_initiate<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    FederatedInitiate {
        identity_provider_id,
    }: FederatedInitiate,
    Cached(mut current_session): Cached<Session>,
    uri: OriginalUri,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    Cached(Project(project_resource)): Cached<Project>,
    OIDCClientApplication(_client_app): OIDCClientApplication,
    _uri: OriginalUri,
) -> Result<Redirect, OperationOutcomeError> {
    let api_uri = &state.config.api_uri;
    validate_identity_provider_in_project(&identity_provider_id, &project_resource)?;
    let identity_provider = get_idp(
        &tenant,
        state.fhir_client.clone(),
        state.rate_limit.clone(),
        identity_provider_id,
    )
    .await?;

    let federated_authorization_url = create_federated_authorization_url(
        &mut current_session,
        &tenant,
        project,
        api_uri,
        &uri,
        &identity_provider,
    )
    .await?;

    Ok(Redirect::to(federated_authorization_url.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::shared::generated::resources::IdentityProviderOidcClient;
    use tower_sessions_sqlx_store::PostgresStore;

    /// A session that is never saved, so its store is never reached.
    fn unsaved_session() -> Session {
        let pool = sqlx::PgPool::connect_lazy("postgres://unused.invalid/unused").unwrap();
        Session::new(None, Arc::new(PostgresStore::new(pool)), None)
    }

    /// Two tenants may each have an identity provider of one id, and a
    /// browser has one session for both.
    #[tokio::test]
    async fn a_login_is_found_only_in_the_tenant_that_started_it() {
        let tenant = |id: &str| TenantId::new(id.to_string()).unwrap();
        let (started_in, other) = (tenant("tenant-a"), tenant("tenant-b"));
        let idp = IdentityProvider {
            id: Some("sso".to_string()),
            ..Default::default()
        };
        let uri = OriginalUri(
            "/w/tenant-a/prod/api/v1/oidc/federated/sso/initiate"
                .parse()
                .unwrap(),
        );
        let mut session = unsaved_session();

        let started = set_session_info(
            &mut session,
            &started_in,
            ProjectId::new("prod".to_string()).unwrap(),
            &idp,
            &uri,
        )
        .await
        .unwrap();

        let found = get_idp_session_info(&session, &started_in, &idp).await;
        assert_eq!(found.unwrap().state, started.state);
        assert!(get_idp_session_info(&session, &other, &idp).await.is_err());
    }

    fn oidc(scopes: Option<Vec<&str>>) -> IdentityProviderOidc {
        IdentityProviderOidc {
            scopes: scopes.map(|scopes| {
                scopes
                    .into_iter()
                    .map(|scope| haste_fhir_model::types::FHIRString {
                        value: Some(scope.to_string()),
                        ..Default::default()
                    })
                    .collect()
            }),
            client: IdentityProviderOidcClient::default(),
            ..Default::default()
        }
    }

    #[test]
    fn openid_is_requested_when_not_configured() {
        assert_eq!(federated_scopes(&oidc(None)), "openid");
        assert_eq!(federated_scopes(&oidc(Some(vec![]))), "openid");
        assert_eq!(
            federated_scopes(&oidc(Some(vec!["profile", "email"]))),
            "openid profile email"
        );
    }

    #[test]
    fn openid_is_not_requested_twice() {
        assert_eq!(
            federated_scopes(&oidc(Some(vec!["openid", "profile"]))),
            "openid profile"
        );
    }
}
