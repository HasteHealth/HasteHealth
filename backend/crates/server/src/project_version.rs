//! The FHIR version a project is served as, for callers with no access token
//! to read it from.

use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, SupportedFHIRVersions, TenantId};
use haste_repository::{Repository, admin::TenantModelAdmin, types::project::CreateProject};
use moka::future::Cache;
use std::{sync::LazyLock, time::Duration};

/// A project's version never changes, so an entry is wrong only for a project
/// deleted and created again as another version, until it expires.
static VERSIONS: LazyLock<Cache<(TenantId, ProjectId), SupportedFHIRVersions>> =
    LazyLock::new(|| {
        Cache::builder()
            .max_capacity(10_000)
            .time_to_live(Duration::from_secs(60))
            .build()
    });

/// The FHIR version `project` is served as: no query for a `system` project,
/// and one a minute for any other.
///
/// # Errors
///
/// `not-found` when the tenant has no such project.
pub async fn project_fhir_version<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<SupportedFHIRVersions, OperationOutcomeError> {
    if *project == ProjectId::System {
        return Ok(SupportedFHIRVersions::SYSTEM_PROJECT);
    }

    let key = (tenant.clone(), project.clone());
    if let Some(version) = VERSIONS.get(&key).await {
        return Ok(version);
    }

    let version = TenantModelAdmin::<CreateProject, _, _, _, _>::read(
        repo,
        tenant,
        &project.as_ref().to_string(),
    )
    .await?
    .ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::not_found(),
            format!("Project '{project}' not found for tenant '{tenant}'"),
        )
    })?
    .fhir_version;

    VERSIONS.insert(key, version.clone()).await;
    Ok(version)
}

/// Why a URL that names the FHIR version `requested` is not answered for
/// `project`, which is served as `project_version`. `None` when the URL names
/// no version or the project's: a project is never answered as another.
#[must_use]
pub fn refused_version(
    project: &ProjectId,
    project_version: &SupportedFHIRVersions,
    requested: Option<&SupportedFHIRVersions>,
) -> Option<String> {
    requested
        .filter(|requested| *requested != project_version)
        .map(|requested| {
            format!("Project '{project}' is served as FHIR {project_version}, not {requested}.")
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

    #[test]
    fn a_url_that_names_no_version_or_the_projects_is_answered() {
        let project = ProjectId::new("clinic".to_string()).unwrap();
        let r4 = SupportedFHIRVersions::R4;

        assert_eq!(refused_version(&project, &r4, None), None);
        assert_eq!(refused_version(&project, &r4, Some(&r4)), None);
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_project_is_served_as_the_version_of_its_row(pool: PgPool) -> sqlx::Result<()> {
        for statement in [
            "INSERT INTO tenants (id) VALUES ('version-tenant')",
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ('version-tenant', 'clinic', 'r4')",
        ] {
            sqlx::query(statement).execute(&pool).await?;
        }
        let repo = PGConnection::pool(pool.clone());
        let tenant = TenantId::new("version-tenant".to_string()).unwrap();
        let project = |id: &str| ProjectId::new(id.to_string()).unwrap();

        let clinic = project("clinic");
        assert_eq!(
            project_fhir_version(&repo, &tenant, &clinic).await.unwrap(),
            SupportedFHIRVersions::R4
        );

        // A `system` project has a fixed version and is not looked up.
        assert_eq!(
            project_fhir_version(&repo, &tenant, &ProjectId::System)
                .await
                .unwrap(),
            SupportedFHIRVersions::SYSTEM_PROJECT
        );

        let missing = project_fhir_version(&repo, &tenant, &project("nowhere"))
            .await
            .unwrap_err();
        assert_eq!(
            missing.outcome().issue[0].code.as_str(),
            Some("not-found"),
            "{missing}"
        );

        // Answered from the cache: the row is not read again.
        sqlx::query("DELETE FROM projects WHERE tenant = 'version-tenant' AND id = 'clinic'")
            .execute(&pool)
            .await?;
        assert_eq!(
            project_fhir_version(&repo, &tenant, &clinic).await.unwrap(),
            SupportedFHIRVersions::R4
        );
        Ok(())
    }
}
