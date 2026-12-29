use crate::auth_n::constant_time;
use crate::auth_n::error::AuthError;
use crate::{
    auth_n::{
        attempts,
        mfa::utilities::user_mfa_to_totp,
        oidc::routes::route_string::tenant_route_string,
        session::{self, user::SessionAuthorizationState},
    },
    extract::csrf_token::CSRFToken,
    services::ServerState,
    ui::{components::TenantContext, pages::mfa},
};
use axum::{
    Form,
    extract::{FromRequestParts, OriginalUri, Query, State},
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::{extract::Cached, routing::TypedPath};
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::TenantId;
use haste_repository::{
    Repository,
    admin::TenantModelAdmin,
    types::{
        mfa::{UserMFACredential, UserMFACredentialCreate, UserMFASearchClaims},
        scope::UserId,
        user::User,
    },
};
use serde::Deserialize;
use std::sync::Arc;
use tower_sessions::Session;
use url::{Url, form_urlencoded};

/// Whether `path` stays on this origin when a browser follows it.
///
/// Browsers parse a `Location` with the WHATWG URL algorithm, which treats a
/// backslash like a slash for http(s), so `/\evil.example` is navigated to
/// as `//evil.example`: a second origin, which the plain `//` check missed.
/// The path is therefore resolved against a stand-in origin the way a browser
/// would, and accepted only when it still points at that origin.
fn is_safe_local_redirect_path(path: &str) -> bool {
    if !path.starts_with('/') || path.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }

    let Ok(base) = Url::parse("http://redirect.invalid") else {
        return false;
    };

    base.join(path).is_ok_and(|resolved| {
        resolved.scheme() == "http" && resolved.host_str() == Some("redirect.invalid")
    })
}

pub fn totp_verification_route(tenant: &TenantId, redirect_to: &str) -> String {
    let route = tenant_route_string(tenant)
        .join("mfa")
        .join("totp-verification");

    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("redirect_to", redirect_to)
        .finish();

    format!("{}?{}", route.to_string_lossy(), query)
}

async fn get_required_totp_credentials<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    current_session: &Session,
) -> Result<(User, Vec<UserMFACredential>), OperationOutcomeError> {
    let user = match session::user::get_authorization_state(current_session).await? {
        Some(SessionAuthorizationState::MFARequired { user }) => user,
        _ => {
            return Err(OperationOutcomeError::error(
                IssueType::security(),
                "MFA verification is not required.".to_string(),
            ));
        }
    };

    let credentials = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::search(
        state.repo.as_ref(),
        tenant,
        &UserMFASearchClaims {
            tenant: tenant.clone(),
            user_id: UserId::new(user.id.clone()),
            is_active: Some(true),
        },
    )
    .await?
    .into_iter()
    .filter(|credential| credential.credential_type == "totp")
    .collect::<Vec<_>>();

    if credentials.is_empty() {
        return Err(OperationOutcomeError::error(
            IssueType::not_found(),
            "No active TOTP credential found for this user.".to_string(),
        ));
    }

    Ok((user, credentials))
}

#[derive(Deserialize)]
pub struct TOTPVerificationPOSTBody {
    pub csrf_token: String,
    pub otp_code: String,
}

#[derive(Deserialize)]
pub struct TOTPVerificationQuery {
    pub redirect_to: String,
}

/// Where a verification request sits in the login flow: the URI it was made
/// to, which the form posts back to, and where to go once the code is verified.
#[derive(FromRequestParts)]
pub struct TOTPVerificationLocation {
    #[from_request(via(Query))]
    query: TOTPVerificationQuery,
    uri: OriginalUri,
}

#[derive(TypedPath, Deserialize)]
#[typed_path("/totp-verification")]
pub struct TOTPVerificationGET;

#[derive(TypedPath, Deserialize)]
#[typed_path("/totp-verification")]
pub struct TOTPVerificationPOST;

pub async fn totp_verification_get<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    _: TOTPVerificationGET,
    TOTPVerificationLocation { query, uri }: TOTPVerificationLocation,
    CSRFToken(csrf_token): CSRFToken,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    Cached(current_session): Cached<Session>,
) -> Result<Response, OperationOutcomeError> {
    if !is_safe_local_redirect_path(&query.redirect_to) {
        return Err(AuthError::InvalidMfaRedirectTarget.into());
    }

    let (_, credentials) =
        get_required_totp_credentials(state.as_ref(), &tenant, &current_session).await?;

    Ok(mfa::totp_verification::totp_entry_html(
        &tenant,
        &csrf_token,
        credentials[0].totp_digits as usize,
        &uri.to_string(),
        None,
        Some(&branding),
    )
    .into_response())
}

pub async fn totp_verification_post<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    _: TOTPVerificationPOST,
    TOTPVerificationLocation { query, uri }: TOTPVerificationLocation,
    CSRFToken(csrf_token): CSRFToken,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    Cached(current_session): Cached<Session>,
    Form(form_data): Form<TOTPVerificationPOSTBody>,
) -> Result<Response, OperationOutcomeError> {
    if !constant_time::str_eq(&form_data.csrf_token, &csrf_token) {
        return Err(AuthError::InvalidCsrfToken.into());
    }

    if !is_safe_local_redirect_path(&query.redirect_to) {
        return Err(AuthError::InvalidMfaRedirectTarget.into());
    }

    let (user, credentials) =
        get_required_totp_credentials(state.as_ref(), &tenant, &current_session).await?;
    let digits = credentials[0].totp_digits as usize;
    let form = |error: String| {
        mfa::totp_verification::totp_entry_html(
            &tenant,
            &csrf_token,
            digits,
            &uri.to_string(),
            Some(vec![error]),
            Some(&branding),
        )
    };

    // Wrong codes are counted for the user, so a new session or a new login
    // does not start the count over.
    let limits = attempts::Limits::totp(&tenant, &user.id);
    if let Err(retry_after) = limits.spend(state.rate_limit.as_ref()).await? {
        return Ok(attempts::refused(
            retry_after,
            form(attempts::refusal("wrong codes", retry_after)),
        ));
    }

    let mut is_otp_valid = false;

    for credential in credentials {
        let Some(credential_id) = credential.id.clone() else {
            continue;
        };
        let totp = user_mfa_to_totp(state.as_ref(), &user, credential).await?;

        // A code is accepted once: its step must be later than the last one
        // this credential accepted.
        if let Some(step) = totp.check_current(&form_data.otp_code)
            && state
                .repo
                .accept_totp_step(&tenant, &credential_id, step)
                .await?
        {
            is_otp_valid = true;
            break;
        }
    }

    if !is_otp_valid {
        return Ok(
            form("Invalid verification code. Please try again.".to_string()).into_response(),
        );
    }

    limits.give_back(state.rate_limit.as_ref()).await;
    session::user::rotate_session_id(&current_session).await?;
    session::user::set_completed_authorization_state(&current_session, user).await?;

    Ok(Redirect::to(&query.redirect_to).into_response())
}
