use axum::{
    extract::{Query, State},
    response::Redirect,
};
use axum_extra::{extract::Cached, routing::TypedPath};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use haste_fhir_client::FHIRClient;
use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_model::{
    Bundle, BundleEntry,
    shared::generated::resources::{
        AccessPolicyV2Assignment, BundleEntryRequest, IdentityProvider, Membership, Project, User,
    },
    terminology::{BundleType, HttpVerb, UserRole},
    types::{FHIRBoolean, FHIRString, FHIRUri, HumanName, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, SupportedFHIRVersions, TenantId};
use haste_repository::{Repository, admin::TenantModelAdmin, types::user::CreateUser};
use jsonwebtoken::DecodingKey;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::sync::Arc;
use tower_sessions::Session;
use url::Url;

use crate::{
    auth_n::{
        constant_time,
        mfa::routes::totp_verification::totp_verification_route,
        oidc::routes::federated::initiate::{get_idp, get_idp_session_info},
        provider_secret,
        session::{self, user::SessionAuthorizationState},
    },
    extract::path_tenant::{ProjectIdentifier, TenantIdentifier},
    fhir_client::{ServerCTX, version_agnostic_to_resource},
    project_version::project_fhir_version,
    safe_fetch::{self, FetchError, Reach},
    services::ServerState,
};

/// The most a provider's token response or JWKS may hold.
const MAX_PROVIDER_RESPONSE_BYTES: usize = 256 * 1024;

/// The error for a request to a provider's `endpoint` that was not made or
/// not answered. Why is said when it is the URL that was refused, which
/// whoever configured the provider can fix.
fn provider_request_failed(endpoint: &str, error: &FetchError) -> OperationOutcomeError {
    tracing::error!(%error, "Request to the identity provider's {endpoint} failed");
    OperationOutcomeError::error(
        IssueType::invalid(),
        match error {
            FetchError::NotPublicHttps
            | FetchError::NotHttp
            | FetchError::Unresolvable
            | FetchError::PrivateAddress => {
                format!("The identity provider's {endpoint} cannot be used: {error}.")
            }
            FetchError::Request(_) | FetchError::Status(_) | FetchError::TooLarge => {
                format!("Failed at sending request to identity provider {endpoint}")
            }
        },
    )
}

#[derive(TypedPath, Deserialize)]
#[typed_path("/federated/{identity_provider_id}/callback")]
pub struct FederatedInitiate {
    pub identity_provider_id: String,
}

#[derive(Serialize, Debug)]
enum GrantType {
    #[serde(rename = "authorization_code")]
    AuthorizationCode,
}

#[derive(Serialize, Debug)]
struct FederatedTokenBodyRequest {
    pub grant_type: GrantType,
    pub code: String,
    pub redirect_uri: String,
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_verifier: Option<String>,
}

#[derive(Deserialize)]
struct FederatedTokenBodyResponse {
    // pub access_token: String,
    /// Absent when the authorization request was not an OIDC one, which is
    /// what a provider configured without the `openid` scope returns.
    pub id_token: Option<String>,
}

#[derive(Deserialize)]
pub struct CallbackQueryParams {
    pub code: Option<String>,
    pub state: Option<String>,
    /// Set instead of `code` when the provider rejects the authorization
    /// request, for instance because the client is not allowed a requested
    /// scope.
    pub error: Option<String>,
    pub error_description: Option<String>,
}

#[derive(Deserialize)]
struct FederatedTokenClaims {
    pub sub: String,
    /// Returned when `email` is in scope; without it the user is created
    /// without an email address.
    pub email: Option<String>,
    pub email_verified: Option<bool>,
    /// Returned when `profile` is in scope.
    pub name: Option<String>,
    pub given_name: Option<String>,
    pub family_name: Option<String>,
}

/// Whether an id token signed with `algorithm` can be verified against a
/// provider's published keys.
///
/// The provider's JWKS holds public keys. An HMAC algorithm would use a key
/// from it as the shared secret instead, so a token naming one is refused
/// before any key is looked up.
fn is_asymmetric(algorithm: jsonwebtoken::Algorithm) -> bool {
    use jsonwebtoken::Algorithm::*;

    matches!(
        algorithm,
        RS256 | RS384 | RS512 | PS256 | PS384 | PS512 | ES256 | ES384 | EdDSA
    )
}

/// Verifies the provider's id token and returns its claims.
///
/// The token must be signed with an asymmetric algorithm by a key in the
/// provider's JWKS, be unexpired, name `client_id` in its audience and have
/// `issuer` as its issuer (OpenID Connect Core §3.1.3.7).
async fn decode_using_jwk(
    token: &str,
    jwk_url: &str,
    reach: Reach,
    client_id: &str,
    issuer: &str,
) -> Result<FederatedTokenClaims, OperationOutcomeError> {
    let header = jsonwebtoken::decode_header(token).map_err(|_| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            "Failed to decode token header".to_string(),
        )
    })?;

    if !is_asymmetric(header.alg) {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Identity provider id token is not signed with an asymmetric algorithm.".to_string(),
        ));
    }

    let jwks = safe_fetch::get(jwk_url, reach, MAX_PROVIDER_RESPONSE_BYTES)
        .await
        .map_err(|error| provider_request_failed("JWKS URI", &error))?;

    let jwk_set = serde_json::from_slice::<jsonwebtoken::jwk::JwkSet>(&jwks).map_err(|_e| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            "Failed to parse JWKs from identity provider".to_string(),
        )
    })?;

    verify_id_token(token, &header, &jwk_set, client_id, issuer)
}

/// The claims of an id token with `header` that a key of `jwk_set` signed,
/// for `client_id` and as `issuer`.
fn verify_id_token(
    token: &str,
    header: &jsonwebtoken::Header,
    jwk_set: &jsonwebtoken::jwk::JwkSet,
    client_id: &str,
    issuer: &str,
) -> Result<FederatedTokenClaims, OperationOutcomeError> {
    let jwk = if let Some(kid) = header.kid.as_ref() {
        jwk_set.find(kid)
    } else {
        jwk_set.keys.first()
    };

    let jwk = jwk.ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            "No matching JWK found for token".to_string(),
        )
    })?;

    let decoding_key = DecodingKey::from_jwk(jwk).map_err(|_e| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            "Failed to create decoding key from JWK".to_string(),
        )
    })?;

    let mut token_validation_settings = jsonwebtoken::Validation::new(header.alg);
    // An id token must carry all three (OpenID Connect Core §2). Without this
    // a token with no `aud` or no `iss` at all would pass that claim's check.
    token_validation_settings.set_required_spec_claims(&["exp", "aud", "iss"]);
    token_validation_settings.set_audience(&[client_id]);
    // The provider's keys can be those of other issuers too (one key set for
    // every directory of a hosted provider): the token names this one.
    token_validation_settings.set_issuer(&[issuer]);

    let result = jsonwebtoken::decode::<FederatedTokenClaims>(
        token,
        &decoding_key,
        &token_validation_settings,
    )
    .map_err(|e| {
        tracing::error!("Federated token decode error: {:?}", e);

        let not_this_issuers = match e.kind() {
            jsonwebtoken::errors::ErrorKind::InvalidIssuer => true,
            jsonwebtoken::errors::ErrorKind::MissingRequiredClaim(claim) => claim == "iss",
            _ => false,
        };
        OperationOutcomeError::error(
            IssueType::invalid(),
            if not_this_issuers {
                "The id token's issuer is not the identity provider's issuer (IdentityProvider.oidc.issuer).".to_string()
            } else {
                "Failed to decode and verify token. Ensure openid is in scope and claims contain a sub claim.".to_string()
            },
        )
    })?;

    Ok(result.claims)
}

fn user_federated_id(idp: &IdentityProvider, sub: &str) -> Result<String, OperationOutcomeError> {
    let Some(id_prefix) = idp.id.as_ref() else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Identity Provider is missing ID".to_string(),
        ));
    };

    let mut sha_hasher = Sha1::new();
    sha_hasher.update(sub.as_bytes());
    let hashed_user_sub_claim = URL_SAFE_NO_PAD.encode(sha_hasher.finalize());

    Ok(format!("{}|{}", id_prefix, hashed_user_sub_claim))
}

/// Access policies the project assigns to users signing in through `idp`, from
/// `Project.identityProviderSetting`.
///
/// A project can also assign policies with its own logic; that hook is not
/// implemented yet (see issue #939), and would run alongside these.
async fn default_access_policies<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    app_state: &Arc<ServerState<Repo, Search, Terminology>>,
    tenant: &TenantId,
    target_project: &ProjectId,
    idp: &IdentityProvider,
) -> Result<Vec<Reference>, OperationOutcomeError> {
    let Some(idp_id) = idp.id.as_ref() else {
        return Ok(vec![]);
    };
    let idp_reference = format!("{}/{}", AnyResourceType::IdentityProvider.as_ref(), idp_id);

    // Projects live in the tenant's system project.
    let project = app_state
        .fhir_client
        .read(
            Arc::new(ServerCTX::system(
                tenant.clone(),
                ProjectId::System,
                SupportedFHIRVersions::SYSTEM_PROJECT,
                app_state.fhir_client.clone(),
                app_state.rate_limit.clone(),
            )),
            AnyResourceType::Project,
            target_project.as_ref().to_string(),
        )
        .await?;

    let Some(project) = project.and_then(|resource| Project::try_from(resource).ok()) else {
        return Ok(vec![]);
    };

    Ok(project
        .identityProviderSetting
        .unwrap_or_default()
        .into_iter()
        .filter(|setting| {
            setting
                .identityProvider
                .reference
                .as_ref()
                .and_then(|r| r.value.as_ref())
                .is_some_and(|reference| reference == &idp_reference)
        })
        .flat_map(|setting| setting.defaultAccessPolicy.unwrap_or_default())
        .collect())
}

/// The user's name from the id token, when the provider returned one. Only the
/// `profile` scope gets these claims, so a federated user can legitimately have
/// no name.
fn federated_user_name(claims: &FederatedTokenClaims) -> Option<HumanName> {
    if claims.name.is_none() && claims.given_name.is_none() && claims.family_name.is_none() {
        return None;
    }

    Some(HumanName {
        text: claims.name.clone().map(|name| {
            Box::new(FHIRString {
                value: Some(name),
                ..Default::default()
            })
        }),
        given: claims.given_name.clone().map(|given| {
            vec![FHIRString {
                value: Some(given),
                ..Default::default()
            }]
        }),
        family: claims.family_name.clone().map(|family| {
            Box::new(FHIRString {
                value: Some(family),
                ..Default::default()
            })
        }),
        ..Default::default()
    })
}

async fn create_user_if_not_exists<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    app_state: &Arc<ServerState<Repo, Search, Terminology>>,
    tenant: &TenantId,
    target_project: &ProjectId,
    idp: &IdentityProvider,
    claims: &FederatedTokenClaims,
) -> Result<User, OperationOutcomeError> {
    let user_id = user_federated_id(idp, &claims.sub)?;
    let target_version =
        project_fhir_version(app_state.repo.as_ref(), tenant, target_project).await?;

    let existing_user = app_state
        .fhir_client
        .batch(
            Arc::new(ServerCTX::system(
                tenant.clone(),
                target_project.clone(),
                target_version.clone(),
                app_state.fhir_client.clone(),
                app_state.rate_limit.clone(),
            )),
            Bundle {
                type_: BundleType::batch(),
                entry: Some(vec![
                    BundleEntry {
                        request: Some(BundleEntryRequest {
                            method: HttpVerb::get(),
                            url: Box::new(FHIRUri {
                                value: Some(format!(
                                    "{}/{}",
                                    AnyResourceType::User.as_ref(),
                                    user_id
                                )),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    // Membership search for linked user
                    BundleEntry {
                        request: Some(BundleEntryRequest {
                            method: HttpVerb::get(),
                            url: Box::new(FHIRUri {
                                value: Some(format!(
                                    "{}?user={}/{}&_count=1",
                                    AnyResourceType::Membership.as_ref(),
                                    AnyResourceType::User.as_ref(),
                                    user_id
                                )),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ]),

                ..Default::default()
            },
        )
        .await?;

    // Batch responses come back in request order: the User read, then the
    // Membership search.
    let mut entries = existing_user.entry.unwrap_or_default().into_iter();

    let user_resource = entries
        .next()
        .and_then(|entry| entry.resource)
        .and_then(|resource| User::try_from(*resource).ok());

    let has_membership = entries
        .next()
        .and_then(|entry| entry.resource)
        .and_then(|resource| Bundle::try_from(*resource).ok())
        .and_then(|bundle| {
            bundle
                .entry
                .and_then(|entries| entries.into_iter().next())
                .and_then(|entry| entry.resource)
        })
        .is_some_and(|resource| resource.as_version_agnostic::<Membership>().is_some());

    if let Some(user) = user_resource
        && has_membership
    {
        Ok(user)
    } else {
        let transaction = app_state.transaction().await?;
        // Need to create both User and Membership resources.
        // User resource will exist on system project, Membership on target project.
        let created_user = {
            let user = transaction
                .fhir_client
                .update(
                    Arc::new(ServerCTX::system(
                        tenant.clone(),
                        ProjectId::System,
                        SupportedFHIRVersions::SYSTEM_PROJECT,
                        transaction.fhir_client.clone(),
                        transaction.rate_limit.clone(),
                    )),
                    AnyResourceType::User,
                    user_id.clone(),
                    version_agnostic_to_resource(
                        SupportedFHIRVersions::SYSTEM_PROJECT.release(),
                        User {
                            id: Some(user_id.clone()),
                            email: claims.email.clone().map(|email| {
                                Box::new(FHIRString {
                                    value: Some(email),
                                    ..Default::default()
                                })
                            }),
                            emailVerified: claims.email_verified.map(|verified| {
                                Box::new(FHIRBoolean {
                                    value: Some(verified),
                                    ..Default::default()
                                })
                            }),
                            name: federated_user_name(claims).map(Box::new),
                            role: UserRole::member(),
                            federated: Some(Box::new(Reference {
                                reference: Some(Box::new(FHIRString {
                                    value: Some(format!(
                                        "{}/{}",
                                        AnyResourceType::IdentityProvider.as_ref(),
                                        idp.id.as_ref().unwrap()
                                    )),
                                    ..Default::default()
                                })),
                                ..Default::default()
                            })),
                            ..Default::default()
                        },
                    )?,
                )
                .await?;

            transaction
                .fhir_client
                .update(
                    Arc::new(ServerCTX::system(
                        tenant.clone(),
                        target_project.clone(),
                        target_version.clone(),
                        transaction.fhir_client.clone(),
                        transaction.rate_limit.clone(),
                    )),
                    AnyResourceType::Membership,
                    user_id.clone(),
                    version_agnostic_to_resource(
                        target_version.release(),
                        Membership {
                            id: Some(user_id.clone()),
                            user: Box::new(Reference {
                                reference: Some(Box::new(FHIRString {
                                    value: Some(format!(
                                        "{}/{}",
                                        AnyResourceType::User.as_ref(),
                                        user_id.clone()
                                    )),
                                    ..Default::default()
                                })),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )?,
                )
                .await?;

            // Policies the project assigns to users of this identity provider.
            // Only done here, on first sign-in, so assignments an administrator
            // later removes are not recreated on the next sign-in.
            for policy in default_access_policies(app_state, tenant, target_project, idp).await? {
                transaction
                    .fhir_client
                    .create(
                        Arc::new(ServerCTX::system(
                            tenant.clone(),
                            target_project.clone(),
                            target_version.clone(),
                            transaction.fhir_client.clone(),
                            transaction.rate_limit.clone(),
                        )),
                        AnyResourceType::AccessPolicyV2Assignment,
                        version_agnostic_to_resource(
                            target_version.release(),
                            AccessPolicyV2Assignment {
                                accessPolicy: Box::new(policy),
                                link: Box::new(Reference {
                                    reference: Some(Box::new(FHIRString {
                                        value: Some(format!(
                                            "{}/{}",
                                            AnyResourceType::Membership.as_ref(),
                                            user_id.clone()
                                        )),
                                        ..Default::default()
                                    })),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            },
                        )?,
                    )
                    .await?;
            }

            user
        };

        transaction.commit().await?;

        User::try_from(created_user).map_err(|_| {
            OperationOutcomeError::error(
                IssueType::exception(),
                "Failed to create federated user".to_string(),
            )
        })
    }
}

pub async fn federated_callback<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    FederatedInitiate {
        identity_provider_id,
    }: FederatedInitiate,
    Query(CallbackQueryParams {
        code,
        state,
        error,
        error_description,
    }): Query<CallbackQueryParams>,
    State(app_state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    Cached(session): Cached<Session>,
) -> Result<Redirect, OperationOutcomeError> {
    let identity_provider = get_idp(
        &tenant,
        app_state.repo.as_ref(),
        identity_provider_id.clone(),
    )
    .await?;

    let idp_session_info = get_idp_session_info(&session, &tenant, &identity_provider).await?;

    let client_id = identity_provider
        .oidc
        .as_ref()
        .map(|oidc| oidc.client.clientId.as_ref())
        .and_then(|c| c.value.as_ref())
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Identity Provider is missing client ID".to_string(),
            )
        })?;

    // The provider sends `error` instead of `code` when it rejects the
    // authorization request, for instance when the client is not registered for
    // one of the scopes in `IdentityProvider.oidc.scopes`.
    if let Some(error) = error {
        tracing::error!(
            "Identity provider '{}' returned error '{}': {}",
            identity_provider_id,
            error,
            error_description.as_deref().unwrap_or("no description")
        );

        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            format!(
                "Identity provider returned an error: {}{}",
                error,
                error_description
                    .map(|description| format!(" ({})", description))
                    .unwrap_or_default()
            ),
        ));
    }

    let state_matches = state
        .as_deref()
        .is_some_and(|s| constant_time::str_eq(s, &idp_session_info.state));
    if !state_matches {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "State parameter does not match the stored session state.".to_string(),
        ));
    }

    let Some(code) = code else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Identity provider callback is missing the authorization code.".to_string(),
        ));
    };

    if project != ProjectId::System && idp_session_info.project != project {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Project in session does not match the current project.".to_string(),
        ));
    }

    let federated_token_body = FederatedTokenBodyRequest {
        grant_type: GrantType::AuthorizationCode,
        code,
        redirect_uri: create_federated_callback_url(
            &app_state.config.api_uri,
            &tenant,
            &identity_provider_id,
        )?,
        client_id: client_id.clone(),
        client_secret: provider_secret::current(
            &app_state.tenant_secrets(),
            &tenant,
            &identity_provider,
        )
        .await?,
        code_verifier: idp_session_info.code_verifier,
    };

    let token_url = identity_provider
        .oidc
        .as_ref()
        .map(|oidc| &oidc.token_endpoint)
        .and_then(|uri| uri.value.as_ref())
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Identity Provider is missing token endpoint".to_string(),
            )
        })?;

    let jwk_url = identity_provider
        .oidc
        .as_ref()
        .and_then(|oidc| oidc.jwks_uri.as_ref())
        .and_then(|uri| uri.value.as_ref())
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Identity Provider is missing JWKS URI".to_string(),
            )
        })?;

    // Read before the code is spent at the provider: a sign-in needs it.
    let issuer = identity_provider
        .oidc
        .as_ref()
        .and_then(|oidc| oidc.issuer.as_ref())
        .and_then(|issuer| issuer.value.as_ref())
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Identity Provider is missing issuer".to_string(),
            )
        })?;

    let reach = app_state.config.security.identity_provider_urls;
    let (status, token_response) = safe_fetch::post_form(
        token_url,
        reach,
        &federated_token_body,
        MAX_PROVIDER_RESPONSE_BYTES,
    )
    .await
    .map_err(|error| provider_request_failed("token endpoint", &error))?;

    if !status.is_success() {
        tracing::error!(
            "Token endpoint returned: '{}'",
            String::from_utf8_lossy(&token_response)
        );
        tracing::error!("Token endpoint returned error status: {}", status);
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            format!(
                "Identity provider token endpoint returned error status: {}",
                status
            ),
        ));
    }

    let token_response_body = serde_json::from_slice::<FederatedTokenBodyResponse>(&token_response)
        .map_err(|_e| {
            tracing::error!("Failed to parse token response body: {:?}", _e);

            OperationOutcomeError::error(
                IssueType::invalid(),
                "Failed to parse token response from identity provider".to_string(),
            )
        })?;

    // A provider only returns an id token for an OIDC request, so this is what a
    // missing `openid` scope looks like: the user has authenticated, but there
    // is nothing to identify them by.
    let Some(id_token) = token_response_body.id_token else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Identity provider did not return an id token. Check that its client is registered for the 'openid' scope.".to_string(),
        ));
    };

    let claims = decode_using_jwk(&id_token, jwk_url, reach, client_id, issuer).await?;

    let user = create_user_if_not_exists(
        &app_state,
        &tenant,
        &idp_session_info.project,
        &identity_provider,
        &claims,
    )
    .await?;

    let Some(user_model) = TenantModelAdmin::<CreateUser, _, _, _, _>::read(
        app_state.repo.as_ref(),
        &tenant,
        &user.id.unwrap(),
    )
    .await?
    else {
        return Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Failed to retrieve created federated user from repository".to_string(),
        ));
    };

    session::user::rotate_session_id(&session).await?;
    session::user::set_initial_authorization_state(app_state.repo.as_ref(), &session, user_model)
        .await?;

    let redirect_target = match session::user::get_authorization_state(&session).await? {
        Some(SessionAuthorizationState::MFARequired { .. }) => {
            totp_verification_route(&tenant, &idp_session_info.redirect_to)
        }
        _ => idp_session_info.redirect_to,
    };

    Ok(Redirect::to(&redirect_target))
}

pub fn create_federated_callback_url(
    api_url_string: &str,
    tenant: &TenantId,
    idp_id: &str,
) -> Result<String, OperationOutcomeError> {
    let Ok(api_url) = Url::parse(api_url_string) else {
        return Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Invalid API_URL format".to_string(),
        ));
    };

    Ok(api_url
        .join(&format!(
            "w/{}/system/api/v1/oidc/federated/{}/callback",
            tenant.as_ref(),
            idp_id
        ))
        .unwrap()
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth_n::certificates::{
            providers::local::LocalCertifications, traits::CertificationProvider,
        },
        config::ServerConfig,
    };
    use serde_json::json;

    const ISSUER: &str = "https://idp.example.com/tenant-a";
    const CLIENT: &str = "haste-health";
    const FAR_FUTURE: usize = 4_102_444_800;

    /// A provider's signing keys, made in a directory that is then removed.
    fn keys(name: &str) -> LocalCertifications {
        let certification_dir =
            std::env::temp_dir().join(format!("haste-federated-{name}-{}", std::process::id()));
        let keys = LocalCertifications::new(&ServerConfig {
            certification_dir: certification_dir.clone(),
            ..ServerConfig::default()
        })
        .unwrap_or_else(|_| panic!("keys are made"));
        std::fs::remove_dir_all(&certification_dir).unwrap();
        keys
    }

    /// What the provider publishes at its JWKS URI.
    fn published(keys: &LocalCertifications) -> jsonwebtoken::jwk::JwkSet {
        serde_json::from_value(serde_json::to_value(keys.jwk_set().as_ref()).unwrap()).unwrap()
    }

    /// An id token with `claims`, signed by `keys`.
    fn id_token(keys: &LocalCertifications, claims: &serde_json::Value) -> String {
        let key = keys.encoding_key().unwrap();
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some(key.kid.clone());
        jsonwebtoken::encode(&header, claims, &key.encoding_key).unwrap()
    }

    /// Whether the provider `ISSUER`, whose client is `CLIENT`, accepts an id
    /// token with `claims` signed by `signed_by`, given the keys `published`:
    /// the subject it signs in, or why not.
    fn signs_in(
        signed_by: &LocalCertifications,
        published_by: &LocalCertifications,
        claims: &serde_json::Value,
    ) -> Result<String, String> {
        let token = id_token(signed_by, claims);
        let header = jsonwebtoken::decode_header(&token).unwrap();
        verify_id_token(&token, &header, &published(published_by), CLIENT, ISSUER)
            .map(|claims| claims.sub)
            .map_err(|error| {
                error.outcome().issue[0]
                    .diagnostics
                    .as_ref()
                    .and_then(|diagnostics| diagnostics.value.clone())
                    .unwrap_or_default()
            })
    }

    const NOT_THE_ISSUER: &str = "The id token's issuer is not the identity provider's issuer (IdentityProvider.oidc.issuer).";

    #[test]
    fn the_providers_own_id_token_signs_in() {
        let keys = keys("own");

        assert_eq!(
            signs_in(
                &keys,
                &keys,
                &json!({ "iss": ISSUER, "aud": CLIENT, "sub": "alice", "exp": FAR_FUTURE })
            ),
            Ok("alice".to_string())
        );
    }

    /// The same keys and the same client, under an issuer that is not the
    /// provider's: any other, however near to it.
    #[test]
    fn an_id_token_of_another_issuer_does_not() {
        let keys = keys("other-issuer");

        for issuer in [
            "https://idp.example.com/tenant-b",
            "https://idp.example.com/tenant-a/",
            "https://idp.example.com/tenant-a/v2.0",
            "https://idp.example.com",
            "HTTPS://IDP.EXAMPLE.COM/tenant-a",
            "",
        ] {
            assert_eq!(
                signs_in(
                    &keys,
                    &keys,
                    &json!({ "iss": issuer, "aud": CLIENT, "sub": "alice", "exp": FAR_FUTURE })
                ),
                Err(NOT_THE_ISSUER.to_string()),
                "{issuer}"
            );
        }
    }

    #[test]
    fn an_id_token_that_names_no_issuer_does_not() {
        let keys = keys("no-issuer");

        assert_eq!(
            signs_in(
                &keys,
                &keys,
                &json!({ "aud": CLIENT, "sub": "alice", "exp": FAR_FUTURE })
            ),
            Err(NOT_THE_ISSUER.to_string())
        );
    }

    /// What was checked before the issuer still is: the audience, the expiry
    /// and whose key signed it.
    #[test]
    fn the_providers_issuer_alone_does_not_sign_in() {
        let keys = keys("rest");
        let others = self::keys("rest-others");
        let own = |claims: serde_json::Value| signs_in(&keys, &keys, &claims);

        assert!(
            own(
                json!({ "iss": ISSUER, "aud": "another-client", "sub": "alice", "exp": FAR_FUTURE })
            )
            .is_err()
        );
        assert!(own(json!({ "iss": ISSUER, "sub": "alice", "exp": FAR_FUTURE })).is_err());
        assert!(
            own(json!({ "iss": ISSUER, "aud": CLIENT, "sub": "alice", "exp": 1_700_000_000 }))
                .is_err()
        );
        assert!(
            signs_in(
                &others,
                &keys,
                &json!({ "iss": ISSUER, "aud": CLIENT, "sub": "alice", "exp": FAR_FUTURE })
            )
            .is_err()
        );
    }
}
