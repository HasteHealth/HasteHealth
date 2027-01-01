//! The steps of sign-up and login. Sign-up sends a code to an address and,
//! once it is verified, offers it a tenant of its own, with an id and a
//! password to choose, unless sign-up is turned off (`signup.enabled`). A code
//! signs no one in: an address that has a tenant already is shown where to log
//! in to it, and its password is asked for there. Login sends no code: it
//! emails an address the login page of each of its tenants. An invitation (a
//! user a tenant created for the address) must be accepted before it can be
//! entered.

use crate::auth_n::error::AuthError;
use crate::{
    auth_n::{
        constant_time,
        email::{send_email_code, send_login_links_email},
        global::{
            bot_check::{self, Verdict},
            email_code::{self, CODE_VALID_FOR, Purpose, VerifiedEmail},
        },
        invitations,
        mfa::routes::totp_verification::totp_verification_route,
        oidc::{
            hardcoded_clients::admin_app, routes::route_string::tenant_route_string,
            utilities::check_password_strength,
        },
        session::{self, user::SessionAuthorizationState},
    },
    services::ServerState,
    tenants::{
        CreateTenantOutput, create_tenant, read_tenant, suggested_tenant_id,
        suggested_tenant_id_variant, validate_tenant_id,
    },
    ui::pages::global_auth::{
        self, LOGIN_ROUTE, SIGNUP_ROUTE, TenantChoice, code_entry_html, create_workspace_html,
        email_form_html, login_links_sent_html,
    },
};
use axum::response::{IntoResponse, Redirect, Response};
use axum_client_ip::ClientIp;
use email_address::EmailAddress;
use haste_fhir_model::{
    shared::generated::resources::User as UserResource,
    terminology::{IssueType, UserRole},
    types::FHIRString,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId, scopes::Scopes};
use haste_rate_limit::RateLimitError;
use haste_repository::{
    Repository,
    admin::{ProjectModelAdmin, SystemAdmin, TenantModelAdmin},
    types::{
        scope::{ClientId, CreateScope, UserId},
        user::{AuthMethod, User, UserSearchClauses},
    },
};
use maud::Markup;
use serde::Deserialize;
use std::{collections::HashSet, net::IpAddr, str::FromStr, sync::Arc};
use tower_sessions::Session;

const CODES_PER_EMAIL_PER_HOUR: i32 = 5;
/// Across all addresses.
const CODES_PER_IP_PER_HOUR: i32 = 20;
const HOUR_SECONDS: i32 = 60 * 60;

/// Outer error: the server failed. Inner error: the request was refused, with
/// the message to show.
type Refusable<T> = Result<Result<T, String>, OperationOutcomeError>;

#[derive(Deserialize)]
pub struct EmailForm {
    pub csrf_token: String,
    pub email: String,
    /// Honeypot. See [`bot_check`].
    pub website: Option<String>,
    #[serde(rename = "cf-turnstile-response")]
    pub turnstile: Option<String>,
}

/// `None` behind an unconfigured proxy; the per-IP limit is then not applied.
pub fn client_ip(ip: Result<ClientIp, axum_client_ip::Rejection>) -> Option<IpAddr> {
    ip.ok().map(|ClientIp(ip)| ip)
}

pub fn check_csrf(expected: &str, submitted: &str) -> Result<(), OperationOutcomeError> {
    if constant_time::str_eq(expected, submitted) {
        Ok(())
    } else {
        Err(AuthError::InvalidCsrfToken.into())
    }
}

/// The email form for `purpose`, as this server is configured.
pub fn email_form<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    purpose: Purpose,
    csrf_token: &str,
    error: Option<&str>,
) -> Markup {
    let signup = &state.config.signup;

    email_form_html(
        purpose,
        csrf_token,
        signup
            .turnstile
            .as_ref()
            .map(|turnstile| turnstile.site_key.as_str()),
        signup.enabled,
        error,
    )
}

pub fn start_over_route(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::Signup => SIGNUP_ROUTE,
        Purpose::Login => LOGIN_ROUTE,
    }
}

/// Spends one point of an hourly limit, counted in the store so the requests
/// of a burst are counted one at a time.
async fn spend_rate_limit<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    key: &str,
    max: i32,
) -> Refusable<()> {
    match state
        .rate_limit
        .check_uncached(key, max, 1, HOUR_SECONDS)
        .await
    {
        Ok(_) => Ok(Ok(())),
        Err(RateLimitError::Exceeded { .. }) => Ok(Err(
            "Too many emails requested. Wait a while, then try again.".to_string(),
        )),
        Err(RateLimitError::Error(error)) => {
            tracing::error!(error, key, "rate limit check failed");
            Err(OperationOutcomeError::fatal(
                IssueType::exception(),
                "Could not check the request limit.".to_string(),
            ))
        }
    }
}

/// Spends one of the emails an hour that `email` is sent and that `ip` asks
/// for, whichever form asks.
async fn spend_email_limits<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    email: &EmailAddress,
    ip: Option<IpAddr>,
) -> Refusable<()> {
    if let Some(ip) = ip
        && let Err(message) =
            spend_rate_limit(state, &format!("email_code:ip:{ip}"), CODES_PER_IP_PER_HOUR).await?
    {
        return Ok(Err(message));
    }

    spend_rate_limit(
        state,
        &format!("email_code:email:{}", email.as_str().to_lowercase()),
        CODES_PER_EMAIL_PER_HOUR,
    )
    .await
}

/// Emails a fresh code for `email`, within the limits: the first the email
/// form asks for, or one more for `again`, the code pending.
async fn send_code<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    email: &EmailAddress,
    purpose: Purpose,
    ip: Option<IpAddr>,
    again: Option<&email_code::PendingCode>,
) -> Refusable<()> {
    if let Err(message) = spend_email_limits(state, email, ip).await? {
        return Ok(Err(message));
    }

    let code = match again {
        Some(pending) => email_code::start_again(session, pending).await?,
        None => email_code::start(session, email.as_str(), purpose).await?,
    };

    send_email_code(
        &state.config.email,
        &state.config.api_uri,
        email,
        &code,
        CODE_VALID_FOR,
    )
    .await?;

    Ok(Ok(()))
}

/// Emails `email` the login page of each of its tenants, within the limits a
/// code is sent in. Nothing here depends on whether the address has a tenant:
/// the tenants are looked up and the email is sent off the request, so the
/// form does not tell which addresses have accounts, by its answer or by how
/// long it takes.
async fn send_login_links<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &Arc<ServerState<Repo, Search, Terminology>>,
    email: &EmailAddress,
    ip: Option<IpAddr>,
) -> Refusable<()> {
    if let Err(message) = spend_email_limits(state, email, ip).await? {
        return Ok(Err(message));
    }

    let (state, email) = (state.clone(), email.clone());
    tokio::spawn(async move {
        let sent = async {
            let users = users_for_email(&state, email.as_str()).await?;
            if users.is_empty() {
                tracing::info!("Login links requested for an address with no account");
                return Ok(());
            }

            let tenants = tenant_choices(&state, &users).await;
            send_login_links_email(&state.config, &email, &tenants).await
        };

        if let Err::<_, OperationOutcomeError>(error) = sent.await {
            tracing::error!(?error, "Failed to send login links");
        }
    });

    Ok(Ok(()))
}

/// Handles the email form: sign-up's sends a code, login's the login links.
pub async fn begin<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &Arc<ServerState<Repo, Search, Terminology>>,
    session: &Session,
    csrf_token: &str,
    ip: Option<IpAddr>,
    purpose: Purpose,
    form: EmailForm,
) -> Result<Response, OperationOutcomeError> {
    check_csrf(csrf_token, &form.csrf_token)?;

    let form_with =
        |error: &str| email_form(state, purpose, csrf_token, Some(error)).into_response();

    let Ok(email) = EmailAddress::from_str(form.email.trim()) else {
        return Ok(form_with("Enter a valid email address."));
    };

    match bot_check::check(
        &state.config.signup,
        form.website.as_deref(),
        form.turnstile.as_deref(),
        ip,
    )
    .await?
    {
        // A bot gets the same page as everyone else, but nothing is sent and
        // no code is pending, so nothing it submits can verify.
        Verdict::Bot(reason) => {
            tracing::warn!(reason, ?ip, "email form request looked automated");
        }
        Verdict::Human => {
            let sent = match purpose {
                Purpose::Signup => send_code(state, session, &email, purpose, ip, None).await?,
                Purpose::Login => send_login_links(state, &email, ip).await?,
            };
            if let Err(message) = sent {
                return Ok(form_with(&message));
            }
        }
    }

    Ok(match purpose {
        Purpose::Signup => code_entry_html(
            csrf_token,
            email.as_str(),
            start_over_route(purpose),
            None,
            None,
        ),
        Purpose::Login => login_links_sent_html(email.as_str(), state.config.signup.enabled),
    }
    .into_response())
}

/// Sends another code to the address pending in this session.
pub async fn resend<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    ip: Option<IpAddr>,
) -> Result<Response, OperationOutcomeError> {
    let Some(pending) = email_code::pending(session).await? else {
        return Ok(Redirect::to(LOGIN_ROUTE).into_response());
    };

    let Ok(email) = EmailAddress::from_str(&pending.email) else {
        return Ok(Redirect::to(start_over_route(pending.purpose)).into_response());
    };
    // Past the time a code is sent again, the email form asks for the next.
    if !pending.may_be_sent_again() {
        return Ok(Redirect::to(start_over_route(pending.purpose)).into_response());
    }

    let sent = send_code(state, session, &email, pending.purpose, ip, Some(&pending)).await?;

    Ok(code_entry_html(
        csrf_token,
        email.as_str(),
        start_over_route(pending.purpose),
        sent.is_ok().then_some("We sent a new code."),
        sent.as_ref().err().map(String::as_str),
    )
    .into_response())
}

/// One user per tenant for an email address. Users who sign in through an
/// identity provider are left to that provider.
async fn users_for_email<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    email: &str,
) -> Result<Vec<User>, OperationOutcomeError> {
    let users = SystemAdmin::<User, UserSearchClauses>::search(
        state.repo.as_ref(),
        &UserSearchClauses {
            email: Some(email.to_string()),
            role: None,
            method: Some(AuthMethod::EmailPassword),
        },
    )
    .await?;

    let mut seen = HashSet::new();
    Ok(users
        .into_iter()
        .filter(|user| seen.insert(user.tenant.clone()))
        .collect())
}

/// The email-password user `tenant` holds for `email`.
async fn user_in_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    email: &str,
) -> Result<User, OperationOutcomeError> {
    TenantModelAdmin::<_, User, _, _, String>::search(
        state.repo.as_ref(),
        tenant,
        &UserSearchClauses {
            email: Some(email.to_string()),
            role: None,
            method: Some(AuthMethod::EmailPassword),
        },
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::not_found(),
            "No user with the verified email address in that tenant.".to_string(),
        )
    })
}

/// Each of `users` as its tenant: where to log in to it, or an invitation.
async fn tenant_choices<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    users: &[User],
) -> Vec<TenantChoice> {
    let mut choices = Vec::with_capacity(users.len());
    for user in users {
        let name = read_tenant(state, &user.tenant)
            .await
            .ok()
            .and_then(|tenant| tenant.display_name);
        choices.push(TenantChoice {
            id: user.tenant.as_ref().to_string(),
            name,
            href: tenant_login_route(&user.tenant),
            invited: !user.email_verified,
        });
    }

    choices
}

/// What follows a verified address: the form to create a tenant, or, for an
/// address that has tenants or invitations, a page listing them. A tenant is
/// listed with its login page: a code signs no one in. With sign-up turned
/// off, an address with no account is told so instead.
pub async fn finish<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    verified: VerifiedEmail,
) -> Result<Response, OperationOutcomeError> {
    let users = users_for_email(state, &verified.email).await?;

    match users.as_slice() {
        [] if state.config.signup.enabled => {
            workspace_form(state, csrf_token, &verified, None, None).await
        }
        [] => {
            email_code::clear_verified(session).await?;
            Ok(global_auth::no_account_html(&verified.email).into_response())
        }
        _ => {
            let choices = tenant_choices(state, &users).await;

            Ok(
                global_auth::tenant_chooser_html(csrf_token, &verified.email, &choices)
                    .into_response(),
            )
        }
    }
}

/// Where logging in to `tenant` starts: its projects, each of which asks for
/// the password.
fn tenant_login_route(tenant: &TenantId) -> String {
    tenant_route_string(tenant)
        .join("auth/interactions/project-select")
        .to_string_lossy()
        .into_owned()
}

/// Accepts `tenant`'s invitation for the verified address, then shows what
/// is left: the tenant is now one it can log in to.
pub async fn accept_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    verified: VerifiedEmail,
    tenant: &TenantId,
) -> Result<Response, OperationOutcomeError> {
    let user = user_in_tenant(state, tenant, &verified.email).await?;
    invitations::accept(state, user).await?;

    finish(state, session, csrf_token, verified).await
}

/// Declines `tenant`'s invitation for the verified address, then shows what
/// is left.
pub async fn decline_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    verified: VerifiedEmail,
    tenant: &TenantId,
) -> Result<Response, OperationOutcomeError> {
    let user = user_in_tenant(state, tenant, &verified.email).await?;
    invitations::decline(state, &user).await?;

    finish(state, session, csrf_token, verified).await
}

/// The "name your workspace" page. `tenant_id` defaults to a free suggestion
/// for the address.
pub async fn workspace_form<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    csrf_token: &str,
    verified: &VerifiedEmail,
    tenant_id: Option<&str>,
    error: Option<&str>,
) -> Result<Response, OperationOutcomeError> {
    let tenant_id = match tenant_id {
        Some(tenant_id) => tenant_id.to_string(),
        None => free_tenant_id(state, &verified.email).await,
    };

    Ok(create_workspace_html(
        csrf_token,
        &verified.email,
        verified.purpose,
        &tenant_id,
        error,
    )
    .into_response())
}

/// The suggestion for an address, suffixed when it is already taken.
async fn free_tenant_id<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    email: &str,
) -> String {
    let candidate = suggested_tenant_id(email);

    if tenant_exists(state, &candidate).await {
        suggested_tenant_id_variant(candidate.as_ref())
    } else {
        candidate.as_ref().to_string()
    }
}

async fn tenant_exists<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
) -> bool {
    read_tenant(state, tenant).await.is_ok()
}

fn first_diagnostic(error: &OperationOutcomeError) -> String {
    error
        .outcome()
        .issue
        .first()
        .and_then(|issue| issue.diagnostics.as_ref())
        .and_then(|diagnostics| diagnostics.value.clone())
        .unwrap_or_default()
}

fn is_duplicate(error: &OperationOutcomeError) -> bool {
    error
        .outcome()
        .issue
        .first()
        .is_some_and(|issue| issue.code == IssueType::duplicate())
}

/// Whether the address had already created a tenant through sign-up.
fn signed_up_already(error: &OperationOutcomeError) -> bool {
    error
        .outcome()
        .issue
        .first()
        .is_some_and(|issue| issue.code == IssueType::conflict())
}

/// Shows the verified address where to log in to the account it already has.
/// `None` without one: invitations don't count.
async fn existing_account<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    verified: &VerifiedEmail,
) -> Result<Option<Response>, OperationOutcomeError> {
    let users = users_for_email(state, &verified.email).await?;
    if !users.iter().any(|user| user.email_verified) {
        return Ok(None);
    }

    finish(state, session, csrf_token, verified.clone())
        .await
        .map(Some)
}

/// Creates the tenant the verified address asked for and logs it in. A
/// refused id or password brings the form back with the reason.
pub async fn create_workspace<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    csrf_token: &str,
    verified: VerifiedEmail,
    requested_id: &str,
    password: &str,
) -> Result<Response, OperationOutcomeError> {
    // The form is never offered with sign-up turned off, so this is a direct
    // request: show what the address has.
    if !state.config.signup.enabled {
        return finish(state, session, csrf_token, verified).await;
    }

    // A double submit must not create two tenants for one address: the second
    // is shown the tenant the first created.
    if let Some(response) = existing_account(state, session, csrf_token, &verified).await? {
        return Ok(response);
    }

    let requested_id = requested_id.trim().to_ascii_lowercase();

    let created = match new_tenant(state, &verified.email, &requested_id, password).await {
        // The address created a tenant since the check above, in a submit
        // sent at the same time, or before it lost its account.
        Err(error) if signed_up_already(&error) => {
            match existing_account(state, session, csrf_token, &verified).await? {
                Some(response) => return Ok(response),
                None => Err("This address has already created a workspace.".to_string()),
            }
        }
        created => created?,
    };

    let created = match created {
        Ok(created) => created,
        Err(message) => {
            return workspace_form(
                state,
                csrf_token,
                &verified,
                Some(&requested_id),
                Some(&message),
            )
            .await;
        }
    };

    tracing::info!(tenant = %created.tenant.id, "tenant created through sign-up");

    preapprove_admin_app(state, &created.tenant.id, &created.owner.id).await?;
    email_code::clear_verified(session).await?;

    // Straight to the admin app: the project page reads a search index that
    // may not have caught up with a tenant created moments ago.
    let admin_app = admin_app::redirect_url(&state.config, &created.tenant.id, &ProjectId::System);
    login_user(state, session, created.owner, admin_app).await
}

/// Checks `id` and `password`, then creates the tenant with `email` as owner.
async fn new_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    email: &str,
    id: &str,
    password: &str,
) -> Refusable<CreateTenantOutput> {
    let tenant_id = match validate_tenant_id(id) {
        Ok(tenant_id) => tenant_id,
        Err(error) => return Ok(Err(first_diagnostic(&error))),
    };

    let taken = || format!("'{id}' is taken. Choose another tenant id.");
    if tenant_exists(state, &tenant_id).await {
        return Ok(Err(taken()));
    }

    if password.is_empty() {
        return Ok(Err("Choose a password.".to_string()));
    }

    if let Err(error) = check_password_strength(password, email) {
        return Ok(Err(format!(
            "That password is too easy to guess. {}",
            first_diagnostic(&error)
        )));
    }

    let owner = UserResource {
        role: UserRole::owner(),
        email: Some(Box::new(FHIRString {
            value: Some(email.to_string()),
            ..Default::default()
        })),
        ..Default::default()
    };

    match create_tenant(
        state,
        Some(id.to_string()),
        &haste_subscription::DEFAULT_TIER,
        Some(email),
        owner,
        Some(password),
    )
    .await
    {
        Ok(created) => Ok(Ok(created)),
        // Lost a race for the id since the check above.
        Err(error) if is_duplicate(&error) => Ok(Err(taken())),
        Err(error) => Err(error),
    }
}

/// Approves the admin app's scopes for a new owner, who signed up for exactly
/// that, so no consent page is shown.
async fn preapprove_admin_app<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    user_id: &str,
) -> Result<(), OperationOutcomeError> {
    let Some(app) = admin_app::get_admin_app(&state.config) else {
        return Ok(());
    };
    let (Some(client_id), Some(scope)) = (app.id, app.scope.and_then(|scope| scope.value)) else {
        return Ok(());
    };

    ProjectModelAdmin::create(
        state.repo.as_ref(),
        tenant,
        &ProjectId::System,
        CreateScope {
            client: ClientId::new(client_id),
            user_: UserId::new(user_id.to_string()),
            scope: Scopes::try_from(scope.as_str())?,
        },
    )
    .await?;

    Ok(())
}

/// Authenticates the session for `user` and redirects to `destination`, or to
/// the tenant's project page without one. A user with MFA enrolled goes
/// through TOTP and then the project page: that route only returns to a
/// local path.
pub async fn login_user<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    state: &ServerState<Repo, Search, Terminology>,
    session: &Session,
    user: User,
    destination: Option<String>,
) -> Result<Response, OperationOutcomeError> {
    let tenant = user.tenant.clone();

    session::user::rotate_session_id(session).await?;
    session::user::set_initial_authorization_state(state.repo.as_ref(), session, user).await?;

    let project_select = tenant_login_route(&tenant);

    let target = match session::user::get_authorization_state(session).await? {
        Some(SessionAuthorizationState::MFARequired { .. }) => {
            totp_verification_route(&tenant, &project_select)
        }
        _ => destination.unwrap_or(project_select),
    };

    Ok(Redirect::to(&target).into_response())
}
