//! A transaction that buffers more rows than one INSERT can bind still
//! commits.
//!
//! Requires a reachable Postgres instance, see `version_read.rs`.

use haste_fhir_model::Resource;
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::resources::Observation;
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, TenantId, UserRole,
    claims::{SubscriptionTier, UserTokenClaims},
    scopes::Scopes,
};
use haste_repository::{
    fhir::FHIRRepository,
    pg::{MAX_ROWS_PER_INSERT, PGConnection},
    types::SupportedFHIRVersions,
};
use sqlx::PgPool;

fn claims(tenant: &TenantId, project: &ProjectId) -> UserTokenClaims {
    UserTokenClaims {
        sub: AuthorId::new("tester".to_string()),
        exp: 0,
        aud: "test".to_string(),
        user_role: UserRole::Member,
        project: Some(project.clone()),
        tenant: tenant.clone(),
        subscription_tier: SubscriptionTier::Free,
        scope: Scopes(vec![]),
        fhir_user: None,
        patient: None,
        encounter: None,
        client_id: None,
        user_id: AuthorId::new("tester".to_string()),
        resource_type: AuthorKind::Membership,
        membership: None,
        fhir_version: SupportedFHIRVersions::R4,
    }
}

/// Creates `rows` resources in one transaction and returns the stored count.
async fn commit_rows(pool: PgPool, rows: usize) -> usize {
    let tenant = TenantId::new("tenant".to_string()).unwrap();
    let project = ProjectId::new("project".to_string()).unwrap();
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(tenant.as_ref())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4')")
        .bind(tenant.as_ref())
        .bind(project.as_ref())
        .execute(&pool)
        .await
        .unwrap();

    let author = claims(&tenant, &project);
    let tx = PGConnection::pool(pool.clone())
        .transaction(true)
        .await
        .unwrap();
    for _ in 0..rows {
        tx.create(
            &tenant,
            &project,
            &author,
            &SupportedFHIRVersions::R4,
            Resource::R4(r4::Resource::Observation(Observation::default())),
        )
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM resources WHERE tenant = $1 AND project = $2")
            .bind(tenant.as_ref())
            .bind(project.as_ref())
            .fetch_one(&pool)
            .await
            .unwrap();
    usize::try_from(count).unwrap()
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn commits_more_rows_than_one_insert_binds(pool: PgPool) {
    assert_eq!(commit_rows(pool, 7_300).await, 7_300);
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn commits_exactly_one_full_insert(pool: PgPool) {
    assert_eq!(
        commit_rows(pool, MAX_ROWS_PER_INSERT).await,
        MAX_ROWS_PER_INSERT
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn commits_one_row_past_a_full_insert(pool: PgPool) {
    let rows = MAX_ROWS_PER_INSERT + 1;
    assert_eq!(commit_rows(pool, rows).await, rows);
}
