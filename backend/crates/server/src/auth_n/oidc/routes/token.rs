use crate::{
    auth_n::{
        certificates::get_certification_provider,
        client_secret,
        oidc::{
            client_assertion, code_verification,
            error::{OIDCError, OIDCErrorCode},
            extract::{body::OAuthTokenBody, client_app::find_client_app},
            routes::{
                scope::{client_scopes, verify_requested_scope_is_subset},
                style,
            },
            schemas,
        },
    },
    config::ServerConfig,
    extract::path_tenant::{ProjectIdentifier, TenantIdentifier},
    project_version::project_fhir_version,
    route_path::{api_fhir_root_url, api_v1_oidc_path, issuer_url},
    services::ServerState,
};
use axum::{
    Json,
    extract::State,
    response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, extract::Cached, headers::UserAgent, routing::TypedPath};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRReadRequest, FHIRRequest, FHIRResponse},
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_model::{
    r4::generated::{resources::ClientApplication, types::FHIRUrl},
    terminology::{BoundCode, ClientapplicationGrantType},
};
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, TenantId, UserRole,
    claims::{IdTokenClaims, SubscriptionTier, UserTokenClaims},
    scopes::{
        LaunchSystemScope, LaunchType, LaunchTypeScope, OIDCScope, SMARTResourceScope, Scope,
        Scopes, SmartResourceScopePermission, SmartResourceScopeUser, SmartScope,
    },
};
use haste_repository::{
    Repository,
    admin::{ProjectModelAdmin, TenantModelAdmin},
    types::{
        authorization_code::{
            AuthorizationCode, AuthorizationCodeKind, AuthorizationCodeSearchClaims,
            CreateAuthorizationCode,
        },
        membership::{Membership, MembershipSearchClaims},
        project::CreateProject,
        scope::{ClientId, CreateScope, ScopeSearchClaims, UserId},
        tenant::CreateTenant,
        user::{User, UserRole as RepoUserRole},
    },
};
use jsonwebtoken::{Algorithm, Header};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use url::Url;

#[derive(TypedPath)]
#[typed_path("/token")]
pub struct TokenPath;

#[derive(Serialize, Deserialize, Debug)]
pub enum TokenType {
    Bearer,
}

pub static TOKEN_EXPIRATION: usize = 7200; // 2 hours
pub static REFRESH_TOKEN_EXPIRATION: usize = 43200; // 12 hours

#[derive(Serialize, Deserialize, Debug)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_token: Option<String>,
    token_type: TokenType,
    expires_in: usize,
    /// The scopes granted, which SMART lets differ from those requested.
    #[serde(default)]
    scope: String,
    /// SMART launch context: the Patient the `patient/` scopes are bound to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    patient: Option<String>,
    /// SMART launch context: the Encounter an EHR launch was started in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    encounter: Option<String>,
    /// SMART launch context: whether the app should show which patient it is
    /// showing. Haste Health opens a launched app on its own, with no patient
    /// banner around it, so this is true for every EHR launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    need_patient_banner: Option<bool>,
    /// SMART launch context: where the app fetches the EHR's style parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    smart_style_url: Option<String>,
}

struct TokenResponseArguments {
    user_id: String,
    user_role: UserRole,
    user_kind: AuthorKind,
    client_id: String,
    scopes: Scopes,
    tenant: TenantId,
    project: ProjectId,
    membership: Option<String>,
    fhir_user: Option<FHIRUrl>,
    patient: Option<String>,
    encounter: Option<String>,
    /// The SMART EHR launch the token comes from, kept on its refresh token.
    launch: Option<LaunchContext>,
    /// The user's address and whether they verified it, for the id token's
    /// `email` claims. A client application has neither.
    email: Option<String>,
    email_verified: bool,
}

/// What a token says about the user it is issued to.
struct TokenUser {
    role: UserRole,
    email: Option<String>,
    email_verified: bool,
}

impl TokenUser {
    /// A user that could not be read is issued the least privileged role and
    /// no address.
    fn of(user: Option<User>) -> TokenUser {
        match user {
            Some(user) => TokenUser {
                role: match user.role {
                    RepoUserRole::Admin => UserRole::Admin,
                    RepoUserRole::Member => UserRole::Member,
                    RepoUserRole::Owner => UserRole::Owner,
                },
                email: user.email,
                email_verified: user.email_verified,
            },
            None => TokenUser {
                role: UserRole::Member,
                email: None,
                email_verified: false,
            },
        }
    }
}

/// The context `$launch` saved and authorize copied onto the authorization
/// code, under `meta.launch`. A refresh token keeps it there too, so a
/// refreshed token stays bound to the launch.
#[derive(Serialize, Deserialize, Debug, Clone)]
struct LaunchContext {
    patient: String,
    encounter: Option<String>,
}

impl LaunchContext {
    /// The launch context an authorization code or refresh token carries, if
    /// it came from an EHR launch.
    fn of(code: &AuthorizationCode) -> Option<LaunchContext> {
        let launch = code.meta.as_ref()?.0.get("launch")?.clone();
        serde_json::from_value(launch).ok()
    }
}

/// Whether `scope` needs a patient in context.
pub(crate) fn is_patient_bound_scope(scope: &Scope) -> bool {
    matches!(
        scope,
        Scope::SMART(SmartScope::Resource(SMARTResourceScope {
            user: SmartResourceScopeUser::Patient,
            ..
        })) | Scope::SMART(SmartScope::LaunchType(LaunchTypeScope {
            launch_type: LaunchType::Patient,
        }))
    )
}

/// What the membership link, and an EHR launch, bind a token to.
struct SmartContext {
    fhir_user: Option<FHIRUrl>,
    patient: Option<String>,
    encounter: Option<String>,
    scopes: Scopes,
}

/// Filters SMART resource scopes to only include read and search permissions.
/// The scope keeps the syntax it was requested in: `patient/Patient.*` is
/// issued as `patient/Patient.read`, `patient/Patient.cruds` as
/// `patient/Patient.rs`.
fn smart_read_only_scopes(scope: SMARTResourceScope) -> Option<SMARTResourceScope> {
    let permissions = scope.permissions.restricted_to(&[
        SmartResourceScopePermission::Read,
        SmartResourceScopePermission::Search,
    ]);

    (!permissions.is_empty()).then(|| SMARTResourceScope {
        permissions,
        ..scope
    })
}

/// How a requested `scope` is issued. A patient-bound scope needs a patient
/// in context and is then read-only; without one it is dropped rather than
/// issued unbound. `launch` needs an EHR launch and `launch/encounter` an
/// encounter in context. Anything else is issued as requested.
fn issued_scope(
    scope: Scope,
    has_patient: bool,
    ehr_launch: bool,
    has_encounter: bool,
) -> Option<Scope> {
    match scope {
        Scope::SMART(SmartScope::LaunchSystem(_)) => ehr_launch.then_some(scope),
        Scope::SMART(SmartScope::LaunchType(LaunchTypeScope {
            launch_type: LaunchType::Encounter,
        })) => has_encounter.then_some(scope),
        // For patient-level resource scopes, only issue them if a patient is in context, and make them read-only.
        Scope::SMART(SmartScope::Resource(resource))
            if resource.user == SmartResourceScopeUser::Patient =>
        {
            has_patient
                .then(|| smart_read_only_scopes(resource))
                .flatten()
                .map(|resource| Scope::SMART(SmartScope::Resource(resource)))
        }
        Scope::SMART(SmartScope::LaunchType(LaunchTypeScope {
            launch_type: LaunchType::Patient,
        })) => has_patient.then_some(scope),
        scope => Some(scope),
    }
}

/// Binds `scopes` to the resource the membership links to: `fhirUser` names
/// it, and a linked Patient is the patient in context. An EHR launch's
/// patient comes first: it is the patient the user launched the app for. The
/// response's `scope` tells the client what was issued.
///
/// # Errors
///
/// A user who is a patient may only launch an app for themselves, so a
/// launch for another patient is refused.
fn bind_smart_context(
    scopes: Scopes,
    link: Option<String>,
    launch: Option<&LaunchContext>,
) -> Result<SmartContext, OIDCError> {
    let linked_patient = link
        .as_deref()
        .and_then(|link| link.strip_prefix("Patient/"))
        .filter(|id| !id.is_empty())
        .map(str::to_string);

    let patient = match (launch, linked_patient) {
        (Some(launch), Some(linked)) if linked != launch.patient => {
            return Err(OIDCError::new(
                OIDCErrorCode::InvalidGrant,
                Some(
                    "The app was launched for a patient other than the signed-in patient."
                        .to_string(),
                ),
                None,
            ));
        }
        (Some(launch), _) => Some(launch.patient.clone()),
        (None, linked) => linked,
    };
    let encounter = launch.and_then(|launch| launch.encounter.clone());

    let fhir_user = if scopes.contains_scope(&Scope::SMART(SmartScope::FHIRUser)) {
        link.map(|reference| FHIRUrl {
            value: Some(reference),
            ..Default::default()
        })
    } else {
        None
    };

    let scopes = Scopes(
        scopes
            .0
            .into_iter()
            .filter_map(|scope| {
                issued_scope(
                    scope,
                    patient.is_some(),
                    launch.is_some(),
                    encounter.is_some(),
                )
            })
            .collect(),
    );

    Ok(SmartContext {
        fhir_user,
        patient,
        encounter,
        scopes,
    })
}

/// Where an EHR-launched app fetches the project's style parameters (SMART
/// `smart_style_url`).
pub(crate) fn smart_style_url(
    api_uri: &str,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<String, OIDCError> {
    let style_path = api_v1_oidc_path(tenant, project).join(
        style::SmartStylePath
            .to_string()
            .strip_prefix('/')
            .unwrap_or_default(),
    );

    Url::parse(api_uri)
        .and_then(|u| u.join(style_path.to_str().unwrap_or_default()))
        .map(|url| url.to_string())
        .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))
}

async fn create_token_response<Repo: Repository>(
    config: &ServerConfig,
    user_agent: &Option<TypedHeader<UserAgent>>,
    repo: &Repo,
    client_app: &ClientApplication,
    grant_type_used: &schemas::token_body::OAuth2TokenBodyGrantType,
    args: TokenResponseArguments,
) -> Result<TokenResponse, OIDCError> {
    // Per SMART on FHIR, `aud` identifies the FHIR resource server the token is
    // valid for, binding the token to this tenant/project's FHIR endpoint.
    let audience = api_fhir_root_url(&config.api_uri, &args.tenant, &args.project)
        .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))?;

    let cert_provider = get_certification_provider(config);
    let encoding_key = cert_provider.encoding_key().map_err(|_e| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to create access token. No encoding key available.".to_string()),
            None,
        )
    })?;

    let tenant = TenantModelAdmin::<CreateTenant, _, _, _, _>::read(
        repo,
        &TenantId::System,
        &args.tenant.as_ref().to_string(),
    )
    .await
    .map_err(|_e| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to retrieve tenant information.".to_string()),
            None,
        )
    })?
    .ok_or_else(|| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Tenant not found.".to_string()),
            None,
        )
    })?;

    // Carried in the token so that a request never has to look the project up
    // to know which FHIR version it is working in. A project's version cannot
    // change, so the claim cannot go stale within a token's lifetime.
    let project_fhir_version = TenantModelAdmin::<CreateProject, _, _, _, _>::read(
        repo,
        &args.tenant,
        &args.project.as_ref().to_string(),
    )
    .await
    .map_err(|_e| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to retrieve project.".to_string()),
            None,
        )
    })?
    .ok_or_else(|| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Project not found.".to_string()),
            None,
        )
    })?
    .fhir_version;

    // A scope names a resource type of any FHIR version. One the project's
    // version does not define is refused like a type that does not exist.
    if args
        .scopes
        .resource_type_not_in(project_fhir_version.release())
        .is_some()
    {
        return Err(OIDCError::new(
            OIDCErrorCode::InvalidScope,
            Some("Invalid scope requested.".to_string()),
            None,
        ));
    }

    let issued_at = chrono::Utc::now().timestamp() as usize;

    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(encoding_key.kid.clone());

    let launch_granted = args.launch.is_some()
        && args
            .scopes
            .contains_scope(&Scope::SMART(SmartScope::LaunchSystem(LaunchSystemScope)));
    // Returned only with the launch, as in the token response below.
    let encounter = args.encounter.clone().filter(|_| launch_granted);

    let access_token = jsonwebtoken::encode(
        &header,
        &UserTokenClaims {
            sub: AuthorId::new(args.user_id.clone()),
            exp: issued_at + TOKEN_EXPIRATION,
            aud: audience.to_string(),
            scope: args.scopes.clone(),
            tenant: args.tenant.clone(),
            subscription_tier: SubscriptionTier::try_from(tenant.subscription_tier).map_err(
                |e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None),
            )?,
            project: Some(args.project.clone()),
            user_role: args.user_role.clone(),
            user_id: AuthorId::new(args.user_id.clone()),
            membership: args.membership.clone(),
            resource_type: args.user_kind,
            fhir_user: args.fhir_user.clone(),
            patient: args.patient.clone(),
            encounter: encounter.clone(),
            client_id: Some(args.client_id.clone()),
            fhir_version: project_fhir_version,
        },
        &encoding_key.encoding_key,
    )
    .map_err(|_| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to create access token.".to_string()),
            None,
        )
    })?;

    // An id token describes the signed-in user to the client that asked for
    // the login (OpenID Connect Core §2), so unlike the access token it is
    // addressed to that client and not to the FHIR server. A client credentials
    // grant has no user to describe.
    let id_token = if args.scopes.contains_scope(&Scope::OIDC(OIDCScope::OpenId))
        && *grant_type_used != schemas::token_body::OAuth2TokenBodyGrantType::ClientCredentials
    {
        let issuer = issuer_url(&config.api_uri, &args.tenant, &args.project)
            .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))?;
        // The email claims go with the `email` scope (OpenID Connect Core §5.4).
        let email = args
            .email
            .clone()
            .filter(|_| args.scopes.contains_scope(&Scope::OIDC(OIDCScope::Email)));

        let id_token = jsonwebtoken::encode(
            &header,
            &IdTokenClaims {
                iss: issuer.to_string(),
                sub: args.user_id.clone(),
                aud: args.client_id.clone(),
                exp: issued_at + TOKEN_EXPIRATION,
                iat: issued_at,
                email_verified: email.as_ref().map(|_| args.email_verified),
                email,
                fhir_user: args.fhir_user.clone(),
                tenant: args.tenant.clone(),
                project: args.project.clone(),
                user_role: args.user_role.clone(),
            },
            &encoding_key.encoding_key,
        )
        .map_err(|_| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some("Failed to create id token.".to_string()),
                None,
            )
        })?;

        Some(id_token)
    } else {
        None
    };

    let smart_style_url = if launch_granted {
        Some(smart_style_url(
            &config.api_uri,
            &args.tenant,
            &args.project,
        )?)
    } else {
        None
    };

    let mut response = TokenResponse {
        access_token,
        id_token,
        expires_in: TOKEN_EXPIRATION,
        refresh_token: None,
        token_type: TokenType::Bearer,
        scope: String::from(args.scopes.clone()),
        // An EHR launch returns its context with the `launch` scope; otherwise
        // the patient is only returned for the scopes it is bound to.
        patient: args
            .patient
            .clone()
            .filter(|_| launch_granted || args.scopes.0.iter().any(is_patient_bound_scope)),
        encounter,
        need_patient_banner: launch_granted.then_some(true),
        smart_style_url,
    };

    // If offline means refresh token should be generated.
    if args.scopes.0
        .iter()
        .find(|s| **s == Scope::OIDC(OIDCScope::OfflineAccess))
        .is_some()
        && client_app
            .grantType
            .iter()
            .find(|gt| {
                gt == &&ClientapplicationGrantType::refresh_token()
            })
            .is_some()
            // Client credentials grant does not get refresh tokens. Serves no purpose and requires knowing user kind to 
            // rebuild the token.
        && *grant_type_used != schemas::token_body::OAuth2TokenBodyGrantType::ClientCredentials
    {
        let existing_refresh_tokens_for_agent =
            ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::search(
                repo,
                &args.tenant,
                &args.project,
                &AuthorizationCodeSearchClaims {
                    client_id: Some(args.client_id.clone()),
                    user_id: Some(args.user_id.clone()),
                    kind: Some(AuthorizationCodeKind::RefreshToken),
                    code: None,
                    user_agent: user_agent.as_ref().map(|ua| ua.as_str().to_string()),
                    is_expired: None,
                },
            )
            .await
            .map_err(|_| {
                OIDCError::new(
                    OIDCErrorCode::ServerError,
                    Some("Failed to retrieve existing refresh tokens.".to_string()),
                    None,
                )
            })?;

        for existing_token in existing_refresh_tokens_for_agent {
            ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::delete(
                repo,
                &args.tenant,
                &args.project,
                &existing_token.code,
            )
            .await
            .map_err(|_e| {
                OIDCError::new(
                    OIDCErrorCode::ServerError,
                    Some("Failed to delete existing refresh token.".to_string()),
                    None,
                )
            })?;
        }

        let refresh_token = ProjectModelAdmin::create(
            repo,
            &args.tenant,
            &args.project,
            CreateAuthorizationCode {
                membership: args.membership,
                user_id: args.user_id,
                expires_in: Duration::from_secs(REFRESH_TOKEN_EXPIRATION as u64),
                kind: AuthorizationCodeKind::RefreshToken,
                client_id: Some(args.client_id),
                pkce_code_challenge: None,
                pkce_code_challenge_method: None,
                redirect_uri: None,
                meta: Some(sqlx::types::Json(match args.launch {
                    // The launch goes with the refresh token, so the token it
                    // is exchanged for keeps the same patient and encounter.
                    Some(launch) => json!({
                        "user_agent": user_agent.as_ref().map(|ua| ua.to_string()),
                        "launch": launch,
                    }),
                    None => json!({
                        "user_agent": user_agent.as_ref().map(|ua| ua.to_string()),
                    }),
                })),
            },
        )
        .await
        .map_err(|_e| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some("Failed to create refresh token.".to_string()),
                None,
            )
        })?;

        response.refresh_token = Some(refresh_token.code);
    }

    Ok(response)
}

/// Refuses a grant whose approved scopes the client is no longer configured
/// for. The scopes of a token are the consent stored when the user approved
/// them, and `ClientApplication.scope` may have been narrowed since: the user
/// then authorizes again, for what the client may ask now.
fn verify_client_allows(
    client_app: &ClientApplication,
    approved_scopes: &Scopes,
) -> Result<(), OIDCError> {
    let no_longer_allowed = |_| {
        OIDCError::new(
            OIDCErrorCode::InvalidGrant,
            Some("The client is no longer allowed the scopes that were approved.".to_string()),
            None,
        )
    };
    let allowed = client_scopes(client_app).map_err(no_longer_allowed)?;
    verify_requested_scope_is_subset(approved_scopes, &allowed).map_err(no_longer_allowed)
}

/// Spends `code`, a refresh token or an authorization code, for this request
/// alone: one that finds it already gone lost the race to another and is
/// refused.
async fn spend_code<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    code: &AuthorizationCode,
) -> Result<(), OIDCError> {
    let name = match code.kind {
        AuthorizationCodeKind::RefreshToken => "refresh token",
        _ => "authorization code",
    };
    let redeemed = repo
        .redeem_code(tenant, project, &code.code)
        .await
        .map_err(|_e| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some(format!("Failed to delete used {name}.")),
                None,
            )
        })?;
    if redeemed {
        Ok(())
    } else {
        Err(OIDCError::new(
            OIDCErrorCode::InvalidGrant,
            Some(format!("Invalid {name}.")),
            None,
        ))
    }
}

async fn get_approved_scopes<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    user_id: UserId,
    client_id: ClientId,
) -> Result<Scopes, OIDCError> {
    let approved_scopes = ProjectModelAdmin::<CreateScope, _, _, _, _>::search(
        repo,
        tenant,
        project,
        &ScopeSearchClaims {
            user_: Some(user_id),
            client: Some(client_id),
        },
    )
    .await
    .map_err(|_e| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to retrieve user's approved scopes.".to_string()),
            None,
        )
    })?
    .first()
    .map(|s| s.scope.clone())
    .unwrap_or_else(Default::default);

    Ok(approved_scopes)
}

fn validate_client_grant_type(
    client_app: &ClientApplication,
    grant_type: &BoundCode<ClientapplicationGrantType>,
) -> Result<(), OIDCError> {
    if client_app
        .grantType
        .iter()
        .find(|gt| gt == &grant_type)
        .is_none()
    {
        return Err(OIDCError::new(
            OIDCErrorCode::AccessDenied,
            Some("Client application is not authorized for the requested grant type.".to_string()),
            None,
        ));
    }

    Ok(())
}

/// How a token request authenticated its client (RFC 6749 section 2.3).
#[derive(PartialEq, Eq, Clone, Copy)]
enum ClientAuthentication {
    /// `private_key_jwt`: a signed assertion, verified before this point.
    PrivateKeyJwt,
    /// `client_secret_basic` or `client_secret_post`; or no credentials at
    /// all, which is what a public client sends.
    ClientSecret,
}

/// `grant_type` as it is spelled in a request body.
fn grant_type_name(grant_type: &schemas::token_body::OAuth2TokenBodyGrantType) -> &'static str {
    match grant_type {
        schemas::token_body::OAuth2TokenBodyGrantType::ClientCredentials => "client_credentials",
        schemas::token_body::OAuth2TokenBodyGrantType::RefreshToken => "refresh_token",
        schemas::token_body::OAuth2TokenBodyGrantType::AuthorizationCode => "authorization_code",
    }
}

/// Authenticates the client a token request is from: by the client assertion
/// it carries, or by its `client_id` and, for a confidential client, its
/// `client_secret`. A client registered with public keys is confidential and
/// has to send an assertion.
async fn authenticate_client<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    project: &ProjectId,
    token_body: &schemas::token_body::OAuth2TokenBody,
) -> Result<(ClientApplication, ClientAuthentication), OIDCError> {
    if client_assertion::is_assertion_request(token_body) {
        let client_app = client_assertion::authenticate(state, tenant, project, token_body).await?;
        return Ok((client_app, ClientAuthentication::PrivateKeyJwt));
    }

    let Some(client_id) = &token_body.client_id else {
        return Err(OIDCError::new(
            OIDCErrorCode::InvalidRequest,
            Some(format!(
                "client_id is required for {} grant type.",
                grant_type_name(&token_body.grant_type)
            )),
            None,
        ));
    };

    let client_app =
        find_client_app(state, tenant.clone(), project.clone(), client_id.clone()).await?;

    verify_client_credentials(
        state.repo.as_ref(),
        tenant,
        project,
        &client_app,
        Some(client_id),
        token_body.client_secret.as_deref(),
    )
    .await?;

    if token_body.client_secret.is_none() && client_assertion::has_registered_keys(&client_app) {
        return Err(OIDCError::new(
            OIDCErrorCode::InvalidClient,
            Some("The client authenticates with a client assertion (private_key_jwt).".to_string()),
            None,
        ));
    }

    Ok((client_app, ClientAuthentication::ClientSecret))
}

/// Checks that `client_app` may use the request's grant, and that a client
/// credentials grant comes from a confidential client: one that authenticated
/// with an assertion, or one that has a secret to authenticate with.
fn verify_client_grant(
    client_app: &ClientApplication,
    grant_type: &schemas::token_body::OAuth2TokenBodyGrantType,
    authentication: ClientAuthentication,
) -> Result<(), OIDCError> {
    match grant_type {
        schemas::token_body::OAuth2TokenBodyGrantType::ClientCredentials => {
            validate_client_grant_type(
                client_app,
                &ClientapplicationGrantType::client_credentials(),
            )?;
            if authentication == ClientAuthentication::ClientSecret {
                require_client_secret(client_app)?;
            }
        }
        schemas::token_body::OAuth2TokenBodyGrantType::RefreshToken => {
            validate_client_grant_type(client_app, &ClientapplicationGrantType::refresh_token())?;
        }
        schemas::token_body::OAuth2TokenBodyGrantType::AuthorizationCode => {
            validate_client_grant_type(
                client_app,
                &ClientapplicationGrantType::authorization_code(),
            )?;
        }
    }

    Ok(())
}

/// Checks that `client_id` names `client_app` and `client_secret` matches its
/// secret (see [`client_secret`]). Two missing secrets match, so a
/// confidential caller must also pass [`require_client_secret`].
pub(crate) async fn verify_client_credentials<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    client_app: &ClientApplication,
    client_id: Option<&str>,
    client_secret: Option<&str>,
) -> Result<(), OIDCError> {
    let invalid = || {
        OIDCError::new(
            OIDCErrorCode::InvalidClient,
            Some("Invalid credentials".to_string()),
            None,
        )
    };

    if client_app.id.as_deref() != client_id {
        return Err(invalid());
    }

    let current = client_secret::current(repo, tenant, project, client_app)
        .await
        .map_err(|_| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some("Failed to read the client's secret.".to_string()),
                None,
            )
        })?;

    if client_secret::matches(&current, client_secret).await {
        Ok(())
    } else {
        Err(invalid())
    }
}

/// Refuses a confidential grant for a client that has no secret stored.
pub(crate) fn require_client_secret(client_app: &ClientApplication) -> Result<(), OIDCError> {
    if client_secret::has_secret(client_app) {
        Ok(())
    } else {
        Err(OIDCError::new(
            OIDCErrorCode::InvalidClient,
            Some("Invalid credentials".to_string()),
            None,
        ))
    }
}

async fn refresh_token_client_id<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    refresh_token: &str,
) -> Result<String, OIDCError> {
    let invalid = || {
        OIDCError::new(
            OIDCErrorCode::InvalidGrant,
            Some("Invalid refresh token.".to_string()),
            None,
        )
    };

    ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::search(
        repo,
        tenant,
        project,
        &AuthorizationCodeSearchClaims {
            client_id: None,
            code: Some(refresh_token.to_string()),
            kind: Some(AuthorizationCodeKind::RefreshToken),
            user_id: None,
            user_agent: None,
            is_expired: None,
        },
    )
    .await
    .map_err(|_| invalid())?
    .pop()
    .and_then(|code| code.client_id)
    .ok_or_else(invalid)
}

/// Refuses a refresh for a member whose membership is gone. A refresh token
/// names the `Membership` it was issued for, and that one must still be the
/// user's in the project: once it is deleted, or another has taken its place,
/// the member signs in again.
async fn verify_membership<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    user_id: &str,
    membership: Option<&str>,
) -> Result<(), OIDCError> {
    let memberships: Vec<Membership> = ProjectModelAdmin::search(
        repo,
        tenant,
        project,
        &MembershipSearchClaims {
            user_id: Some(UserId::new(user_id.to_string())),
            role: None,
        },
    )
    .await
    .map_err(|_e| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Failed to search for user membership.".to_string()),
            None,
        )
    })?;

    if memberships
        .iter()
        .any(|current| Some(current.resource_id.as_str()) == membership)
    {
        return Ok(());
    }
    Err(OIDCError::new(
        OIDCErrorCode::InvalidGrant,
        Some("The user is no longer a member of the project.".to_string()),
        None,
    ))
}

/// The resource the membership links to (`Patient/123`), if any.
async fn membership_link<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    project: &ProjectId,
    membership_id: Option<&str>,
) -> Result<Option<String>, OIDCError> {
    let Some(membership_id) = membership_id else {
        return Ok(None);
    };

    let fhir_version = project_fhir_version(state.repo.as_ref(), tenant, project)
        .await
        .map_err(|_| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some("Failed to retrieve project.".to_string()),
                None,
            )
        })?;
    let response = state
        .fhir_client
        .request(
            Arc::new(crate::fhir_client::ServerCTX::system(
                tenant.clone(),
                project.clone(),
                fhir_version,
                state.fhir_client.clone(),
                state.rate_limit.clone(),
            )),
            FHIRRequest::Read(FHIRReadRequest {
                resource_type: AnyResourceType::Membership,
                id: membership_id.to_string(),
            }),
        )
        .await
        .map_err(|_| {
            OIDCError::new(
                OIDCErrorCode::ServerError,
                Some("Failed to retrieve membership resource for its link.".to_string()),
                None,
            )
        })?;

    let membership_link_reference = match response {
        FHIRResponse::Read(read_response) => {
            read_response.resource.and_then(|resource| match resource {
                Resource::R4(r4::Resource::Membership(membership)) => membership
                    .link
                    .as_ref()
                    .and_then(|reference| reference.reference.as_ref())
                    .and_then(|reference| reference.value.clone()),
                _ => None,
            })
        }
        _ => None,
    };

    Ok(membership_link_reference)
}

#[derive(PartialEq, Eq)]
pub enum ClientCredentialsMethod {
    BasicAuth,
    Body,
}

pub async fn client_credentials_to_token_response<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    project: &ProjectId,
    user_agent: &Option<TypedHeader<UserAgent>>,
    token_body: &schemas::token_body::OAuth2TokenBody,
    method: ClientCredentialsMethod,
) -> Result<TokenResponse, OIDCError> {
    let (client_app, authentication) =
        authenticate_client(state, tenant, project, token_body).await?;
    verify_client_grant(&client_app, &token_body.grant_type, authentication)?;

    // Allow basic auth if client app allows grant.
    if method == ClientCredentialsMethod::BasicAuth {
        validate_client_grant_type(&client_app, &ClientapplicationGrantType::basic_auth())?;
    }

    let client_app_scopes = client_app
        .scope
        .as_ref()
        .and_then(|s| s.value.as_deref())
        .unwrap_or_default();

    let requested = token_body
        .scope
        .clone()
        .unwrap_or_else(|| client_app_scopes.to_string());

    let requested_scopes = Scopes::try_from(requested.as_str()).map_err(|_| {
        OIDCError::new(
            OIDCErrorCode::InvalidScope,
            Some("Invalid scope requested.".to_string()),
            None,
        )
    })?;

    verify_requested_scope_is_subset(
        &requested_scopes,
        &Scopes::try_from(client_app_scopes).map_err(|_| {
            OIDCError::new(
                OIDCErrorCode::InvalidScope,
                Some("Client application's configured scopes are invalid.".to_string()),
                None,
            )
        })?,
    )?;

    let response = create_token_response(
        state.config.as_ref(),
        user_agent,
        &*state.repo,
        &client_app,
        &token_body.grant_type,
        TokenResponseArguments {
            user_id: client_app.id.clone().unwrap_or_default(),
            user_role: UserRole::Member,
            email: None,
            email_verified: false,
            user_kind: AuthorKind::ClientApplication,
            client_id: client_app.id.clone().unwrap_or_default(),
            // A client has no patient in context.
            scopes: bind_smart_context(requested_scopes, None, None)?.scopes,
            tenant: tenant.clone(),
            project: project.clone(),
            membership: None,
            fhir_user: None,
            patient: None,
            encounter: None,
            launch: None,
        },
    )
    .await?;

    Ok(response)
}

pub async fn token<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    _: TokenPath,
    user_agent: Option<TypedHeader<UserAgent>>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    OAuthTokenBody(token_body): OAuthTokenBody,
) -> Result<Response, OIDCError> {
    match &token_body.grant_type {
        schemas::token_body::OAuth2TokenBodyGrantType::ClientCredentials => {
            let response = client_credentials_to_token_response(
                &*state,
                &tenant,
                &project,
                &user_agent,
                &token_body,
                ClientCredentialsMethod::Body,
            )
            .await?;

            Ok(Json(response).into_response())
        }
        schemas::token_body::OAuth2TokenBodyGrantType::RefreshToken => {
            let refresh_token = &token_body.refresh_token.as_ref().ok_or_else(|| {
                OIDCError::new(
                    OIDCErrorCode::InvalidRequest,
                    Some("refresh_token is required for refresh_token grant type.".to_string()),
                    None,
                )
            })?;

            // A public client need not send client_id when refreshing (RFC 6749
            // section 6, and fhirclient does not by default): the refresh
            // token names the client it was issued to. A confidential client
            // still has to authenticate, which authenticate_client checks; a
            // client assertion names its client itself.
            let token_body = match &token_body.client_id {
                None if !client_assertion::is_assertion_request(&token_body) => {
                    schemas::token_body::OAuth2TokenBody {
                        client_id: Some(
                            refresh_token_client_id(&*state.repo, &tenant, &project, refresh_token)
                                .await?,
                        ),
                        ..token_body.clone()
                    }
                }
                _ => token_body.clone(),
            };

            let (client_app, authentication) =
                authenticate_client(&state, &tenant, &project, &token_body).await?;
            verify_client_grant(&client_app, &token_body.grant_type, authentication)?;
            let client_id = client_app.id.clone().unwrap_or_default();
            let client_id = &client_id;

            let code = code_verification::retrieve_and_verify_code(
                &*state.repo,
                &tenant,
                &project,
                &client_app,
                AuthorizationCodeKind::RefreshToken,
                refresh_token,
                None,
                None,
            )
            .await
            .map_err(|_e| {
                OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Invalid refresh token.".to_string()),
                    None,
                )
            })?;

            if code.kind != AuthorizationCodeKind::RefreshToken {
                return Err(OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Invalid refresh token.".to_string()),
                    None,
                ));
            }

            if code.is_expired.unwrap_or(true) {
                return Err(OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Refresh token has expired.".to_string()),
                    None,
                ));
            }

            let approved_scopes = get_approved_scopes(
                &*state.repo,
                &tenant,
                &project,
                UserId::new(code.user_id.clone()),
                ClientId::new(client_id.clone()),
            )
            .await?;
            verify_client_allows(&client_app, &approved_scopes)?;

            spend_code(&*state.repo, &tenant, &project, &code).await?;

            let user =
                TenantModelAdmin::<_, User, _, _, _>::read(&*state.repo, &tenant, &code.user_id)
                    .await
                    .map_err(|_e| {
                        OIDCError::new(
                            OIDCErrorCode::ServerError,
                            Some("Failed to retrieve user.".to_string()),
                            None,
                        )
                    })?;
            let token_user = TokenUser::of(user);
            // An admin or owner has no membership. A member needs the one the
            // refresh token was issued for.
            if token_user.role == UserRole::Member {
                verify_membership(
                    &*state.repo,
                    &tenant,
                    &project,
                    &code.user_id,
                    code.membership.as_deref(),
                )
                .await?;
            }

            let link =
                membership_link(&state, &tenant, &project, code.membership.as_deref()).await?;
            // The launch the refresh token was issued for, so the new token
            // keeps its patient and encounter.
            let launch = LaunchContext::of(&code);
            let SmartContext {
                fhir_user,
                patient,
                encounter,
                scopes: approved_scopes,
            } = bind_smart_context(approved_scopes, link, launch.as_ref())?;

            let response = create_token_response(
                state.config.as_ref(),
                &user_agent,
                &*state.repo,
                &client_app,
                &token_body.grant_type,
                TokenResponseArguments {
                    user_id: code.user_id,
                    user_kind: AuthorKind::Membership,
                    user_role: token_user.role,
                    email: token_user.email,
                    email_verified: token_user.email_verified,
                    client_id: client_id.clone(),
                    scopes: approved_scopes.clone(),
                    tenant: tenant.clone(),
                    project: project.clone(),
                    membership: code.membership.clone(),
                    fhir_user,
                    patient,
                    encounter,
                    launch,
                },
            )
            .await?;

            Ok(Json(response).into_response())
        }
        schemas::token_body::OAuth2TokenBodyGrantType::AuthorizationCode => {
            let code = token_body.code.as_ref().ok_or_else(|| {
                OIDCError::new(
                    OIDCErrorCode::InvalidRequest,
                    Some("code is required for authorization_code grant type.".to_string()),
                    None,
                )
            })?;
            let code_verifier = token_body.code_verifier.as_ref().ok_or_else(|| {
                OIDCError::new(
                    OIDCErrorCode::InvalidRequest,
                    Some(
                        "code_verifier is required for authorization_code grant type.".to_string(),
                    ),
                    None,
                )
            })?;
            let redirect_uri = token_body.redirect_uri.as_ref().ok_or_else(|| {
                OIDCError::new(
                    OIDCErrorCode::InvalidRequest,
                    Some("redirect_uri is required for authorization_code grant type.".to_string()),
                    None,
                )
            })?;

            let (client_app, authentication) =
                authenticate_client(&state, &tenant, &project, &token_body).await?;
            verify_client_grant(&client_app, &token_body.grant_type, authentication)?;
            let client_id = client_app.id.clone().unwrap_or_default();
            let client_id = &client_id;

            let code = code_verification::retrieve_and_verify_code(
                &*state.repo,
                &tenant,
                &project,
                &client_app,
                AuthorizationCodeKind::OAuth2CodeGrant,
                code,
                Some(redirect_uri),
                Some(code_verifier),
            )
            .await
            .map_err(|_| {
                OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Invalid authorization code.".to_string()),
                    None,
                )
            })?;

            if code.kind != AuthorizationCodeKind::OAuth2CodeGrant {
                return Err(OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Invalid authorization code.".to_string()),
                    None,
                ));
            }

            if code.is_expired.unwrap_or(true) {
                return Err(OIDCError::new(
                    OIDCErrorCode::InvalidGrant,
                    Some("Authorization code has expired.".to_string()),
                    None,
                ));
            }

            let approved_scopes = get_approved_scopes(
                &*state.repo,
                &tenant,
                &project,
                UserId::new(code.user_id.clone()),
                ClientId::new(client_id.clone()),
            )
            .await?;
            verify_client_allows(&client_app, &approved_scopes)?;

            spend_code(&*state.repo, &tenant, &project, &code).await?;

            let user =
                TenantModelAdmin::<_, User, _, _, _>::read(&*state.repo, &tenant, &code.user_id)
                    .await
                    .map_err(|_e| {
                        OIDCError::new(
                            OIDCErrorCode::ServerError,
                            Some("Failed to retrieve user.".to_string()),
                            None,
                        )
                    })?;
            let token_user = TokenUser::of(user);

            let link =
                membership_link(&state, &tenant, &project, code.membership.as_deref()).await?;
            // An EHR launch's patient and encounter, saved on the code by authorize.
            let launch = LaunchContext::of(&code);
            let SmartContext {
                fhir_user,
                patient,
                encounter,
                scopes: approved_scopes,
            } = bind_smart_context(approved_scopes, link, launch.as_ref())?;

            let response = create_token_response(
                state.config.as_ref(),
                &user_agent,
                &*state.repo,
                &client_app,
                &token_body.grant_type,
                TokenResponseArguments {
                    user_id: code.user_id,
                    user_kind: AuthorKind::Membership,
                    user_role: token_user.role,
                    email: token_user.email,
                    email_verified: token_user.email_verified,
                    client_id: client_id.clone(),
                    scopes: approved_scopes.clone(),
                    tenant: tenant.clone(),
                    project: project.clone(),
                    membership: code.membership.clone(),
                    fhir_user,
                    patient,
                    encounter,
                    launch,
                },
            )
            .await?;

            Ok(Json(response).into_response())
        }
    }
}

#[cfg(test)]
mod tests {
    //! Requires a reachable Postgres instance with `DATABASE_URL` set to an
    //! admin-capable connection string (`sqlx::test` creates and drops an
    //! ephemeral database per test).

    use super::*;
    use haste_repository::pg::PGConnection;
    use sqlx::PgPool;

    /// A database with the tenant `acme`, its project `clinic` and the member
    /// `ann`, whose membership there is `Membership/ann-membership`.
    async fn repo(pool: PgPool) -> sqlx::Result<PGConnection> {
        for statement in [
            "INSERT INTO tenants (id) VALUES ('acme')",
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ('acme', 'clinic', 'r4')",
            "INSERT INTO users (tenant, id, email, role) VALUES ('acme', 'ann', 'ann@example.com', 'member')",
            "INSERT INTO memberships (tenant, project, user_id, role, resource_id)
             VALUES ('acme', 'clinic', 'ann', 'member', 'ann-membership')",
        ] {
            sqlx::query(statement).execute(&pool).await?;
        }
        Ok(PGConnection::pool(pool))
    }

    async fn verify(repo: &PGConnection, membership: Option<&str>) -> Result<(), OIDCErrorCode> {
        verify_membership(
            repo,
            &TenantId::new("acme".to_string()).unwrap(),
            &ProjectId::new("clinic".to_string()).unwrap(),
            "ann",
            membership,
        )
        .await
        .map_err(|error| error.error)
    }

    #[test]
    fn a_grant_needs_its_approved_scopes_to_be_the_clients_still() {
        let client = |scope: &str| ClientApplication {
            scope: Some(Box::new(
                haste_fhir_model::r4::generated::types::FHIRString {
                    value: Some(scope.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        let approved = Scopes::try_from("openid offline_access user/*.*").unwrap();
        let allows = |scope: &str| {
            verify_client_allows(&client(scope), &approved).map_err(|error| error.error)
        };

        assert_eq!(allows("openid offline_access user/*.*"), Ok(()));
        // Narrowed after the consent was stored: to one scope, to a part of one, to none.
        for narrowed in ["openid", "openid offline_access user/Patient.rs", ""] {
            assert_eq!(
                allows(narrowed),
                Err(OIDCErrorCode::InvalidGrant),
                "{narrowed}"
            );
        }
        // A consent narrower than the client's scopes stands.
        let narrower = Scopes::try_from("openid user/Patient.rs").unwrap();
        assert!(verify_client_allows(&client("openid user/*.*"), &narrower).is_ok());
        // And so does none at all.
        assert!(verify_client_allows(&client("openid"), &Scopes::default()).is_ok());
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_refresh_needs_the_membership_it_was_issued_for(pool: PgPool) -> sqlx::Result<()> {
        let repo = repo(pool.clone()).await?;
        assert_eq!(verify(&repo, Some("ann-membership")).await, Ok(()));

        // A token that names another membership, or none.
        for other in [Some("bob-membership"), None] {
            assert_eq!(verify(&repo, other).await, Err(OIDCErrorCode::InvalidGrant));
        }

        // The membership is deleted after the token was issued.
        sqlx::query("DELETE FROM memberships WHERE tenant = 'acme' AND user_id = 'ann'")
            .execute(&pool)
            .await?;
        assert_eq!(
            verify(&repo, Some("ann-membership")).await,
            Err(OIDCErrorCode::InvalidGrant)
        );

        // A new membership of the same user does not bring the old token back.
        sqlx::query(
            "INSERT INTO memberships (tenant, project, user_id, role, resource_id)
             VALUES ('acme', 'clinic', 'ann', 'member', 'ann-again')",
        )
        .execute(&pool)
        .await?;
        assert_eq!(
            verify(&repo, Some("ann-membership")).await,
            Err(OIDCErrorCode::InvalidGrant)
        );
        assert_eq!(verify(&repo, Some("ann-again")).await, Ok(()));
        Ok(())
    }
}
