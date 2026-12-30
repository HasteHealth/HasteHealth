use crate::{
    auth_n::{invitations::set_resource_email_verified, oidc::utilities::set_user_password},
    fhir_client::{ServerCTX, fhir_version_code, version_agnostic_to_resource},
    services::ServerState,
    ui::components::TenantName,
};
use haste_fhir_client::FHIRClient;
use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_model::{
    shared::generated::resources::{Project, User},
    terminology::UserRole,
    types::FHIRString,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{
    ProjectId, SupportedFHIRVersions, TenantId, claims::SubscriptionTier, random_hostname_id,
};
use haste_repository::{
    Repository,
    admin::TenantModelAdmin,
    types::{
        tenant::{CreateTenant, Tenant},
        user::CreateUser,
    },
    utilities::HOSTNAME_ID_MIN_LEN,
};
use moka::future::Cache;
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

/// The name each tenant's pages show. Every request under `/w/{tenant}` asks
/// for it, to learn that the tenant exists and in case it ends in an error
/// page, so a tenant's is read once a minute, not once a request. A rename
/// shows on the pages within that minute, and a deleted tenant is taken to
/// exist for as long.
static TENANT_NAMES: LazyLock<Cache<TenantId, TenantName>> = LazyLock::new(|| {
    Cache::builder()
        .max_capacity(10_000)
        .time_to_live(Duration::from_secs(60))
        .build()
});

pub async fn create_user<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    services: &ServerState<Repo, Search, Terminology>,
    tenant: &TenantId,
    mut user_resource: User,
    password: Option<&str>,
) -> Result<User, OperationOutcomeError> {
    // Owners and users given a password are accepted already. Anyone else
    // is an invitation.
    if password.is_some() || user_resource.role == UserRole::owner() {
        set_resource_email_verified(&mut user_resource, true);
    }

    let ctx = Arc::new(ServerCTX::system(
        tenant.clone(),
        ProjectId::System,
        SupportedFHIRVersions::SYSTEM_PROJECT,
        services.fhir_client.clone(),
        services.rate_limit.clone(),
    ));

    let user = version_agnostic_to_resource(
        SupportedFHIRVersions::SYSTEM_PROJECT.release(),
        user_resource,
    )?;
    let user = services
        .fhir_client
        .create(ctx, AnyResourceType::User, user)
        .await?;

    let Ok(user) = User::try_from(user) else {
        panic!("Created resource is not a User")
    };

    let user_id = user.id.clone().unwrap();

    if let Some(password) = password {
        set_user_password(
            &*services.repo,
            tenant,
            &user
                .email
                .as_ref()
                .and_then(|e| e.value.as_ref())
                .map(|s| s.to_string())
                .unwrap_or_default(),
            &user_id,
            password,
        )
        .await?;
    }

    Ok(user)
}

pub struct CreateTenantOutput {
    pub tenant: Tenant,
    pub owner: haste_repository::types::user::User,
}

pub async fn read_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    services: &ServerState<Repo, Search, Terminology>,
    tenant_id: &TenantId,
) -> Result<Tenant, OperationOutcomeError> {
    stored_tenant(services.repo.as_ref(), tenant_id).await
}

async fn stored_tenant<Repo: Repository>(
    repo: &Repo,
    tenant_id: &TenantId,
) -> Result<Tenant, OperationOutcomeError> {
    TenantModelAdmin::<CreateTenant, _, _, _, _>::read(
        repo,
        &TenantId::System,
        &tenant_id.as_ref().to_string(),
    )
    .await?
    .ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::not_found(),
            format!("Tenant '{}' was not found.", tenant_id),
        )
    })
}

pub fn tenant_name(tenant: &Tenant) -> TenantName {
    TenantName(tenant.display_name.clone())
}

/// The name `tenant`'s pages show: no query for a tenant read in the last
/// minute.
///
/// # Errors
///
/// `not-found` when there is no such tenant. That is not remembered: a tenant
/// is found as soon as it is created.
pub async fn cached_tenant_name<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
) -> Result<TenantName, OperationOutcomeError> {
    if let Some(name) = TENANT_NAMES.get(tenant).await {
        return Ok(name);
    }

    let name = tenant_name(&stored_tenant(repo, tenant).await?);
    TENANT_NAMES.insert(tenant.clone(), name.clone()).await;
    Ok(name)
}

pub const TENANT_ID_MIN_LEN: usize = HOSTNAME_ID_MIN_LEN;
pub const TENANT_ID_MAX_LEN: usize = 32;

/// Names that would read as something else in a URL path or an admin app
/// hostname. The system tenant is refused separately, by type.
const RESERVED_TENANT_IDS: &[&str] = &[
    "admin",
    "api",
    "auth",
    "www",
    "haste",
    "haste-health",
    "hastehealth",
    "login",
    "signup",
    "support",
    "help",
];

/// Domains that say nothing about an organisation.
const PUBLIC_MAIL_DOMAINS: &[&str] = &[
    "gmail.com",
    "googlemail.com",
    "outlook.com",
    "hotmail.com",
    "live.com",
    "msn.com",
    "yahoo.com",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "proton.me",
    "protonmail.com",
    "pm.me",
    "mail.com",
    "gmx.com",
    "gmx.net",
    "fastmail.com",
    "hey.com",
    "yandex.com",
    "zoho.com",
];

/// Checks an id chosen for a new tenant. The length cap leaves a project id
/// room in the hostname label the two share. Refuses the system tenant and
/// the reserved names.
pub fn validate_tenant_id(id: &str) -> Result<TenantId, OperationOutcomeError> {
    let invalid = |message: String| OperationOutcomeError::error(IssueType::invalid(), message);

    let length = id.chars().count();
    if !(TENANT_ID_MIN_LEN..=TENANT_ID_MAX_LEN).contains(&length) {
        return Err(invalid(format!(
            "A tenant id is {TENANT_ID_MIN_LEN} to {TENANT_ID_MAX_LEN} characters long."
        )));
    }

    let tenant = TenantId::new(id.to_string())?;
    if tenant == TenantId::System || RESERVED_TENANT_IDS.contains(&id) {
        return Err(invalid(format!(
            "'{id}' is reserved. Choose another tenant id."
        )));
    }

    Ok(tenant)
}

fn random_tenant_id() -> TenantId {
    TenantId::random(16)
}

/// A valid tenant id to propose for an email address: the organisation from a
/// work address, otherwise the mailbox name. It may already be taken.
pub fn suggested_tenant_id(email: &str) -> TenantId {
    let (mailbox, domain) = email.rsplit_once('@').unwrap_or((email, ""));
    let domain = domain.to_ascii_lowercase();
    let base = if domain.is_empty() || PUBLIC_MAIL_DOMAINS.contains(&domain.as_str()) {
        mailbox
    } else {
        domain.split('.').next().unwrap_or(mailbox)
    };

    // Runs of anything but ASCII letters and digits become one hyphen.
    let id = base
        .to_ascii_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let id = id[..id.len().min(TENANT_ID_MAX_LEN)].trim_end_matches('-');

    validate_tenant_id(id).unwrap_or_else(|_| random_tenant_id())
}

/// `base`, a valid tenant id, with a short random suffix, for when `base` is
/// taken.
pub fn suggested_tenant_id_variant(base: &str) -> String {
    const SUFFIX_LEN: usize = 4;

    let base: String = base
        .chars()
        .take(TENANT_ID_MAX_LEN - SUFFIX_LEN - 1)
        .collect();
    let base = base.trim_end_matches('-');

    format!("{base}-{}", random_hostname_id(SUFFIX_LEN))
}

pub async fn create_tenant<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    services: &ServerState<Repo, Search, Terminology>,
    tenant_id: Option<String>,
    subscription_tier: &SubscriptionTier,
    owner: User,
    owner_password: Option<&str>,
) -> Result<CreateTenantOutput, OperationOutcomeError> {
    let id = match tenant_id {
        Some(id) => validate_tenant_id(&id)?,
        None => random_tenant_id(),
    };

    let services = services.transaction().await?;

    let new_tenant = TenantModelAdmin::create(
        &*services.repo,
        &TenantId::System,
        CreateTenant {
            id: Some(id),
            subscription_tier: Some(subscription_tier.clone().into()),
            display_name: None,
            logo_data: None,
            logo_content_type: None,
        },
    )
    .await?;

    services
        .fhir_client
        .create(
            Arc::new(ServerCTX::system(
                new_tenant.id.clone(),
                ProjectId::System,
                SupportedFHIRVersions::SYSTEM_PROJECT,
                services.fhir_client.clone(),
                services.rate_limit.clone(),
            )),
            AnyResourceType::Project,
            version_agnostic_to_resource(
                SupportedFHIRVersions::SYSTEM_PROJECT.release(),
                Project {
                    id: Some(ProjectId::System.to_string()),
                    name: Box::new(FHIRString {
                        value: Some(ProjectId::System.to_string()),
                        ..Default::default()
                    }),
                    fhirVersion: fhir_version_code(&SupportedFHIRVersions::SYSTEM_PROJECT),
                    ..Default::default()
                },
            )?,
        )
        .await?;

    let user = create_user(&services, &new_tenant.id, owner, owner_password).await?;

    let Some(user_id) = user.id else {
        return Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            "The user ID is required to complete the tenant creation process.".to_string(),
        ));
    };

    let Some(user) = TenantModelAdmin::<CreateUser, _, _, _, _>::read(
        services.repo.as_ref(),
        &new_tenant.id,
        &user_id,
    )
    .await?
    else {
        return Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            "The user does not exist after creation.".to_string(),
        ));
    };

    services.commit().await?;

    Ok(CreateTenantOutput {
        tenant: new_tenant,
        owner: user,
    })
}

#[cfg(test)]
mod tests {
    //! Requires a reachable Postgres instance with `DATABASE_URL` set to an
    //! admin-capable connection string (`sqlx::test` creates and drops an
    //! ephemeral database per test).

    use super::*;
    use haste_repository::pg::PGConnection;
    use sqlx::PgPool;

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_tenants_name_is_remembered_and_an_unknown_tenant_is_not(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        let repo = PGConnection::pool(pool.clone());
        let tenant = TenantId::new("name-cache-tenant".to_string()).unwrap();
        let name = async || {
            cached_tenant_name(&repo, &tenant)
                .await
                .map(|TenantName(name)| name)
        };

        let missing = name().await.unwrap_err();
        assert_eq!(
            missing.outcome().issue[0].code.as_str(),
            Some("not-found"),
            "{missing}"
        );

        // Found as soon as it exists.
        sqlx::query(
            "INSERT INTO tenants (id, display_name) VALUES ('name-cache-tenant', 'Clinic')",
        )
        .execute(&pool)
        .await?;
        assert_eq!(name().await.unwrap().as_deref(), Some("Clinic"));

        // Answered from the cache: the row is not read again.
        sqlx::query("UPDATE tenants SET display_name = 'Renamed' WHERE id = 'name-cache-tenant'")
            .execute(&pool)
            .await?;
        assert_eq!(name().await.unwrap().as_deref(), Some("Clinic"));
        Ok(())
    }
}
