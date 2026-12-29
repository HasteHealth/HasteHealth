//! Every read decodes a row as the FHIR release the row says it was stored
//! as: its `fhir_version` column.
//!
//! Requires a reachable Postgres instance, e.g. `docker-services-compose.yml`'s
//! `postgres` service, with `DATABASE_URL` set to an admin-capable connection
//! string (`sqlx::test` creates and drops an ephemeral database per test):
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health cargo test -p haste-repository
//! ```

use haste_fhir_client::{
    request::{FHIRHistorySystemRequest, HistoryRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::{
    fhir::{CachePolicy, FHIRRepository},
    pg::PGConnection,
    sequence::{ReadLimit, ResourceSequential},
};
use sqlx::PgPool;

const TENANT: &str = "tenant";
const PROJECT: &str = "project";

fn tenant() -> TenantId {
    TenantId::new(TENANT.to_string()).unwrap()
}

fn project() -> ProjectId {
    ProjectId::new(PROJECT.to_string()).unwrap()
}

fn id(id: &str) -> ResourceId {
    ResourceId::new(id.to_string())
}

/// Stores `resource` as a row of the R4 project.
async fn store(pool: &PgPool, resource: &str) -> sqlx::Result<()> {
    sqlx::query(
        r"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
            VALUES ($1, $2, 'test', 'Membership', 'r4', $3::jsonb, 'POST', 'create')
        ",
    )
    .bind(TENANT)
    .bind(PROJECT)
    .bind(resource)
    .execute(pool)
    .await?;
    Ok(())
}

/// A project that holds two versions of a Patient and an Observation.
async fn repository(pool: PgPool) -> sqlx::Result<PGConnection> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(TENANT)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4')")
        .bind(TENANT)
        .bind(PROJECT)
        .execute(&pool)
        .await?;
    for resource in [
        r#"{"resourceType":"Patient","id":"p1","meta":{"versionId":"p1-v1","lastUpdated":"2026-01-01T00:00:00Z"}}"#,
        r#"{"resourceType":"Patient","id":"p1","meta":{"versionId":"p1-v2","lastUpdated":"2026-01-02T00:00:00Z"},"active":true}"#,
        r#"{"resourceType":"Observation","id":"o1","meta":{"versionId":"o1-v1","lastUpdated":"2026-01-01T00:00:00Z"},"status":"final","code":{"text":"x"}}"#,
    ] {
        store(&pool, resource).await?;
    }
    Ok(PGConnection::pool(pool))
}

/// What identifies each resource read, in an order that does not depend on
/// the query's.
fn read(
    resources: impl IntoIterator<Item = Resource>,
) -> Vec<(FHIRRelease, AnyResourceType, String)> {
    let mut read: Vec<_> = resources
        .into_iter()
        .map(|resource| {
            (
                resource.release(),
                resource.resource_type(),
                resource.id().clone().unwrap(),
            )
        })
        .collect();
    read.sort();
    read
}

fn patient() -> (FHIRRelease, AnyResourceType, String) {
    (FHIRRelease::R4, AnyResourceType::Patient, "p1".to_string())
}

fn observation() -> (FHIRRelease, AnyResourceType, String) {
    (
        FHIRRelease::R4,
        AnyResourceType::Observation,
        "o1".to_string(),
    )
}

/// Each way the repository reads a resource gives it as its row's release.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn every_read_gives_a_resource_of_its_rows_release(pool: PgPool) -> sqlx::Result<()> {
    let repo = repository(pool).await?;
    let (tenant, project) = (tenant(), project());

    let latest = repo
        .read_latest(&tenant, &project, &AnyResourceType::Patient, &id("p1"))
        .await
        .unwrap();
    assert_eq!(read(latest), [patient()]);

    let latest_many = repo
        .read_latest_many(
            &tenant,
            &project,
            &[
                (AnyResourceType::Patient, id("p1")),
                (AnyResourceType::Observation, id("o1")),
                (AnyResourceType::Patient, id("missing")),
            ],
        )
        .await
        .unwrap();
    assert_eq!(read(latest_many), [observation(), patient()]);

    let version = repo
        .read_version(
            &tenant,
            &project,
            &AnyResourceType::Patient,
            &id("p1"),
            &VersionId::new("p1-v1".to_string()),
        )
        .await
        .unwrap();
    assert_eq!(read(version), [patient()]);

    let (first, other) = (
        VersionId::new("p1-v1".to_string()),
        VersionId::new("o1-v1".to_string()),
    );
    let by_version_ids = repo
        .read_by_version_ids(&tenant, &project, &[&first, &other], CachePolicy::NoCache)
        .await
        .unwrap();
    assert_eq!(read(by_version_ids), [observation(), patient()]);

    let history = repo
        .history(
            &tenant,
            &project,
            &HistoryRequest::System(FHIRHistorySystemRequest {
                parameters: ParsedParameters::new(vec![]),
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        read(history.into_iter().map(|entry| entry.resource)),
        [observation(), patient(), patient()]
    );

    let sequence = repo
        .get_sequence(&tenant, &project, None, 0, i64::MAX, ReadLimit::rows(100))
        .await
        .unwrap()
        .rows;
    assert_eq!(
        read(
            sequence
                .into_iter()
                .map(|row| row.expect("the row decodes").resource.0)
        ),
        [observation(), patient(), patient()]
    );

    Ok(())
}

/// A row is read as its own release's resource, so a row of a type that
/// release does not define cannot be read: R4 has no `DeviceAssociation`.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_row_of_a_type_its_release_lacks_is_not_read(pool: PgPool) -> sqlx::Result<()> {
    let repo = repository(pool.clone()).await?;
    store(
        &pool,
        r#"{"resourceType":"DeviceAssociation","id":"d1","meta":{"versionId":"d1-v1","lastUpdated":"2026-01-01T00:00:00Z"}}"#,
    )
    .await?;
    let (tenant, project) = (tenant(), project());

    assert!(
        repo.read_latest(
            &tenant,
            &project,
            &AnyResourceType::DeviceAssociation,
            &id("d1")
        )
        .await
        .is_err()
    );
    assert!(
        repo.read_latest_many(
            &tenant,
            &project,
            &[(AnyResourceType::DeviceAssociation, id("d1"))]
        )
        .await
        .is_err()
    );

    Ok(())
}
