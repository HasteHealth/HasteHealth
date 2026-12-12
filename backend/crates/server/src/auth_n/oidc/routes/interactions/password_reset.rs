use crate::auth_n::constant_time;
use crate::auth_n::error::AuthError;
use crate::{
    auth_n::{
        email::{Message, invitation_subject, send_password_reset_email},
        invitations,
        oidc::{hardcoded_clients::admin_app, utilities::set_user_password},
    },
    extract::{
        csrf_token::CSRFToken,
        path_tenant::{Project, ProjectIdentifier},
    },
    services::ServerState,
    ui::{
        components::TenantContext,
        pages::{self, message::message_html},
        styles::{BUTTON, HEADING, INPUT, LABEL, LINK},
    },
};
use axum::{
    Form,
    extract::{OriginalUri, Query, State},
};
use axum_client_ip::ClientIp;
use axum_extra::{extract::Cached, routing::TypedPath};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::TenantId;
use haste_rate_limit::{RateLimit, RateLimitError};
use haste_repository::{
    Repository,
    admin::{ProjectModelAdmin, TenantModelAdmin},
    types::{
        authorization_code::{AuthorizationCodeKind, CreateAuthorizationCode},
        user::{AuthMethod, CreateUser, UserSearchClauses},
    },
};
use maud::{Markup, html};
use serde::Deserialize;
use std::{net::IpAddr, sync::Arc};

use crate::auth_n::oidc::utilities::revoke_refresh_tokens;

#[derive(TypedPath)]
#[typed_path("/password-reset")]
pub struct PasswordResetInitiate;

pub async fn password_reset_initiate_get(
    _: PasswordResetInitiate,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    Cached(Project(project)): Cached<Project>,
    CSRFToken(csrf_token): CSRFToken,
    uri: OriginalUri,
) -> Result<Markup, OperationOutcomeError> {
    let response = pages::email_form::email_form_html(
        &tenant,
        Some(&project),
        &csrf_token,
        &pages::email_form::EmailInformation {
            continue_url: uri.path().to_string(),
        },
        Some(&branding),
    );

    Ok(response)
}

/// What the form answers, whatever the address and whether or not an email is sent.
const RESET_REQUESTED: &str = "If an account exists for that email address, a message will arrive in the next few minutes with the next steps to reset your password.";

/// Reset emails one address is sent in an hour.
const RESETS_PER_EMAIL_PER_HOUR: i32 = 3;
/// Across all addresses.
const RESETS_PER_IP_PER_HOUR: i32 = 20;
const HOUR_SECONDS: i32 = 60 * 60;

/// Whether a reset email may still go to `email` for a request from `ip`.
/// Spends one point of each hourly limit, counted in the store so the
/// requests of a burst are counted one at a time. `user` is the id of the
/// user the address as typed belongs to: that user's limit is spent by that
/// address alone. An address that belongs to no user is counted too, so a
/// request costs the same either way.
async fn within_reset_limits(
    rate_limit: &dyn RateLimit,
    tenant: &TenantId,
    email: &str,
    user: Option<&str>,
    ip: Option<IpAddr>,
) -> Result<bool, OperationOutcomeError> {
    let spend = async |key: String, max: i32| match rate_limit
        .check_uncached(&key, max, 1, HOUR_SECONDS)
        .await
    {
        Ok(_) => Ok(true),
        Err(RateLimitError::Exceeded { .. }) => Ok(false),
        Err(RateLimitError::Error(error)) => {
            tracing::error!(error, key, "rate limit check failed");
            Err(OperationOutcomeError::fatal(
                IssueType::exception(),
                "Could not check the request limit.".to_string(),
            ))
        }
    };

    if let Some(ip) = ip
        && !spend(format!("password_reset:ip:{ip}"), RESETS_PER_IP_PER_HOUR).await?
    {
        return Ok(false);
    }
    let key = match user {
        Some(user) => format!("password_reset:user:{tenant}:{user}"),
        None => format!(
            "password_reset:email:{tenant}:{}",
            email.trim().to_lowercase()
        ),
    };
    spend(key, RESETS_PER_EMAIL_PER_HOUR).await
}

#[allow(unused)]
#[derive(Deserialize)]
pub struct PasswordResetFormInitiate {
    pub csrf_token: String,
    pub email: String,
}

pub async fn password_reset_initiate_post<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    _: PasswordResetInitiate,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    project_resource: Project,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    CSRFToken(csrf_token): CSRFToken,
    ip: Result<ClientIp, axum_client_ip::Rejection>,
    form: axum::extract::Form<PasswordResetFormInitiate>,
) -> Result<Markup, OperationOutcomeError> {
    if !constant_time::str_eq(&form.csrf_token, &csrf_token) {
        return Err(AuthError::InvalidCsrfToken.into());
    }

    // Past the limit nothing is sent, and the answer is the same.
    let neutral_answer = || {
        message_html(
            Some(&tenant),
            Some(&project_resource.0),
            &html! {(RESET_REQUESTED)},
            Some(&branding),
        )
    };
    let user = TenantModelAdmin::search(
        &*state.repo,
        &tenant,
        &UserSearchClauses {
            email: Some(form.email.clone()),
            role: None,
            method: Some(AuthMethod::EmailPassword),
        },
    )
    .await?
    .into_iter()
    .next();

    let ip = ip.ok().map(|ClientIp(ip)| ip);
    if !within_reset_limits(
        state.rate_limit.as_ref(),
        &tenant,
        &form.email,
        user.as_ref().map(|user| user.id.as_str()),
        ip,
    )
    .await?
    {
        tracing::info!("Password reset requested past the hourly limit");
        return Ok(neutral_answer());
    }

    // The answer is the same whether or not the address belongs to a user, so
    // this form cannot be used to find out which addresses have accounts. The
    // email is sent off the request for the same reason: waiting for it would
    // make a known address answer measurably slower than an unknown one.
    if let Some(user) = user {
        // Tell an invited user that setting a password accepts the invitation.
        let message = if user.email_verified {
            Message::default()
        } else {
            let tenant_name = branding.0.as_deref().unwrap_or(tenant.as_ref());
            Message {
                subject: Some(invitation_subject(tenant_name)),
                body: Some(html! {
                    span class="font-semibold" { (tenant_name) }
                    " created an account for this address. Setting a password accepts the invitation. If you don't know this workspace, ignore this email and nothing will happen."
                }),
            }
        };

        let state = state.clone();
        let tenant = tenant.clone();
        let project = project.clone();

        tokio::spawn(async move {
            if let Err(error) =
                send_password_reset_email(state.as_ref(), &tenant, &project, &user, message).await
            {
                tracing::error!(?error, "Failed to send password reset email");
            }
        });
    } else {
        tracing::info!("Password reset requested for an unknown email address");
    }

    Ok(neutral_answer())
}

#[derive(TypedPath)]
#[typed_path("/password-reset-verify")]
pub struct PasswordResetVerify;

#[derive(Deserialize)]
pub struct PasswordResetVerifyQuery {
    code: String,
}

pub async fn password_reset_verify_get<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    _: PasswordResetVerify,
    uri: OriginalUri,
    query: Query<PasswordResetVerifyQuery>,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    Cached(Project(project_resource)): Cached<Project>,
    CSRFToken(csrf_token): CSRFToken,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Markup, OperationOutcomeError> {
    if let Some(code) = ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::read(
        &*state.repo,
        &tenant,
        &project,
        &query.code,
    )
    .await?
    {
        if code.kind != AuthorizationCodeKind::PasswordReset {
            return Err(AuthError::InvalidPasswordResetCode.into());
        }
        if code.is_expired.unwrap_or(true) {
            return Err(AuthError::ExpiredPasswordResetCode.into());
        }
        Ok(message_html(
            Some(&tenant),
            Some(&project_resource),
            &html! {
                h1 class=(HEADING) { "Set your password" }
                form class="space-y-4 md:space-y-6" action=(uri.path().to_string()) method="POST" {
                    input type="hidden" id="code" name="code" value=(query.code) {}
                    input type="hidden" name="csrf_token" value=(csrf_token) {}
                    div {
                        label for="password" class=(LABEL) { "Enter your Password" }
                        input type="password" id="password" placeholder="••••••••" class=(INPUT) required="" name="password" {}
                    }
                    div {
                        label for="password_confirm" class=(LABEL) { "Confirm your Password" }
                        input type="password" id="password_confirm" placeholder="••••••••" class=(INPUT) required="" name="password_confirm" {}
                    }
                    button type="submit" class=(BUTTON) { "Continue" }
                }
            },
            Some(&branding),
        ))
    } else {
        Err(AuthError::InvalidPasswordResetCode)?
    }
}

#[derive(Deserialize)]
pub struct PasswordVerifyPOSTBODY {
    csrf_token: String,
    code: String,
    password: String,
    password_confirm: String,
}

pub async fn password_reset_verify_post<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    _: PasswordResetVerify,
    Cached(TenantContext { tenant, branding }): Cached<TenantContext>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    Cached(Project(project_resource)): Cached<Project>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    CSRFToken(csrf_token): CSRFToken,
    Form(body): Form<PasswordVerifyPOSTBODY>,
) -> Result<Markup, OperationOutcomeError> {
    if !constant_time::str_eq(&body.csrf_token, &csrf_token) {
        return Err(AuthError::InvalidCsrfToken.into());
    }

    if body.password != body.password_confirm {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Passwords do not match.".to_string(),
        ));
    }

    if let Some(code) = ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::read(
        &*state.repo,
        &tenant,
        &project,
        &body.code,
    )
    .await?
    {
        if code.kind != AuthorizationCodeKind::PasswordReset {
            return Err(AuthError::InvalidPasswordResetCode.into());
        }
        ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, _>::delete(
            &*state.repo,
            &tenant,
            &project,
            &body.code,
        )
        .await?;
        if code.is_expired.unwrap_or(true) {
            return Err(AuthError::ExpiredPasswordResetCode.into());
        }

        let Some(user) =
            TenantModelAdmin::<CreateUser, _, _, _, _>::read(&*state.repo, &tenant, &code.user_id)
                .await?
        else {
            return Err(OperationOutcomeError::error(
                IssueType::not_found(),
                "User not found.".to_string(),
            ));
        };

        let email = user.email.as_ref().ok_or(AuthError::UserWithoutEmail)?;

        set_user_password(&*state.repo, &tenant, email, &user.id, &body.password).await?;
        // Whoever held a refresh token before the reset must not keep access.
        revoke_refresh_tokens(&*state.repo, &tenant, &user.id).await?;

        // The emailed link proves the address, so this accepts an invitation.
        invitations::accept(state.as_ref(), user).await?;

        let admin_app_url = admin_app::redirect_url(state.config.as_ref(), &tenant, &project);

        Ok(message_html(
            Some(&tenant),
            Some(&project_resource),
            &html! { span {
                    "Password has been reset successfully. "
                    @if let Some(admin_app_url) = admin_app_url {
                        "Go to the Admin App "
                        a class=(LINK) href=(admin_app_url) { "here" }
                        "."
                    }
                }
            },
            Some(&branding),
        ))
    } else {
        Err(AuthError::InvalidPasswordResetCode)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, pin::Pin, sync::Mutex, time::Duration};

    /// Counts points per key, as the store does within one window.
    #[derive(Default)]
    struct Counting(Mutex<HashMap<String, i32>>);

    impl RateLimit for Counting {
        fn check<'a>(
            &'a self,
            rate_key: &'a str,
            max: i32,
            points: i32,
            _window_in_seconds: i32,
        ) -> Pin<Box<dyn Future<Output = Result<i32, RateLimitError>> + Send + 'a>> {
            let mut spent = self.0.lock().unwrap();
            let total = spent.get(rate_key).copied().unwrap_or(0) + points;
            let result = if total > max {
                Err(RateLimitError::Exceeded {
                    retry_after: Duration::from_secs(60),
                })
            } else {
                spent.insert(rate_key.to_string(), total);
                Ok(total)
            };
            Box::pin(async move { result })
        }
    }

    /// A request for `email`, which belongs to no user.
    async fn allowed(limit: &Counting, tenant: &str, email: &str, ip: Option<&str>) -> bool {
        allowed_for(limit, tenant, email, None, ip).await
    }

    /// A request for `email`, which as typed belongs to `user`.
    async fn allowed_for(
        limit: &Counting,
        tenant: &str,
        email: &str,
        user: Option<&str>,
        ip: Option<&str>,
    ) -> bool {
        let Ok(tenant) = TenantId::new(tenant.to_string()) else {
            panic!("not a tenant id: {tenant}");
        };
        let ip = ip.map(|ip| ip.parse().unwrap());
        within_reset_limits(limit, &tenant, email, user, ip)
            .await
            .unwrap_or_else(|_| panic!("the limit could not be checked"))
    }

    #[tokio::test]
    async fn an_address_is_sent_a_few_resets_an_hour() {
        let limit = Counting::default();
        for _ in 0..RESETS_PER_EMAIL_PER_HOUR {
            assert!(allowed(&limit, "tenant-a", "user@example.org", None).await);
        }
        // Regression test: every request sent an email.
        assert!(!allowed(&limit, "tenant-a", "user@example.org", None).await);
        // However the address is written.
        assert!(!allowed(&limit, "tenant-a", " User@Example.ORG ", None).await);

        // Another address, and the same one in another tenant, have their own.
        assert!(allowed(&limit, "tenant-a", "other@example.org", None).await);
        assert!(allowed(&limit, "tenant-b", "user@example.org", None).await);
    }

    /// Only the address that finds the user spends the user's resets.
    #[tokio::test]
    async fn another_spelling_of_an_address_leaves_the_users_resets() {
        let limit = Counting::default();
        for spelling in ["user@example.org ", "User@example.org", " USER@EXAMPLE.ORG"] {
            for _ in 0..=RESETS_PER_EMAIL_PER_HOUR {
                allowed(&limit, "tenant-a", spelling, None).await;
            }
        }

        let user = Some("user-1");
        for _ in 0..RESETS_PER_EMAIL_PER_HOUR {
            assert!(allowed_for(&limit, "tenant-a", "user@example.org", user, None).await);
        }
        assert!(!allowed_for(&limit, "tenant-a", "user@example.org", user, None).await);
        // The same user id in another tenant is another user.
        assert!(allowed_for(&limit, "tenant-b", "user@example.org", user, None).await);
    }

    #[tokio::test]
    async fn one_client_is_limited_across_addresses() {
        let limit = Counting::default();
        for n in 0..RESETS_PER_IP_PER_HOUR {
            let email = format!("user-{n}@example.org");
            assert!(allowed(&limit, "tenant-a", &email, Some("203.0.113.7")).await);
        }
        assert!(
            !allowed(
                &limit,
                "tenant-a",
                "one-more@example.org",
                Some("203.0.113.7")
            )
            .await
        );
        // Refused for the client, so nothing was spent for the address.
        assert!(
            allowed(
                &limit,
                "tenant-a",
                "one-more@example.org",
                Some("203.0.113.8")
            )
            .await
        );
    }
}
