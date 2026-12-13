//! One write outside a transaction, as the server runs a `POST` or a `PUT`
//! request: the row is registered with the sequence guard, inserted and
//! committed.
//!
//! Needs a migrated repository database:
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health \
//!     cargo bench -p haste-repository --bench write_bench
//! ```

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::Resource;
use haste_fhir_model::r4::generated::resources::ResourceType;
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, TenantId, UserRole,
    claims::{SubscriptionTier, UserTokenClaims},
    scopes::Scopes,
};
use haste_repository::{fhir::FHIRRepository, pg::PGConnection, types::SupportedFHIRVersions};
use sqlx::postgres::PgPoolOptions;
use tokio::runtime::Runtime;

const TENANT: &str = "bench-write";
const PROJECT: &str = "bench";
/// Writes in flight for the `concurrent` case.
const WRITERS: usize = 8;

fn claims(tenant: &TenantId) -> UserTokenClaims {
    UserTokenClaims {
        sub: AuthorId::new("bench".to_string()),
        exp: 0,
        aud: "bench".to_string(),
        user_role: UserRole::Owner,
        project: None,
        tenant: tenant.clone(),
        subscription_tier: SubscriptionTier::Unlimited,
        scope: Scopes(vec![]),
        fhir_user: None,
        patient: None,
        encounter: None,
        client_id: None,
        user_id: AuthorId::new("bench".to_string()),
        resource_type: AuthorKind::ClientApplication,
        membership: None,
        fhir_version: SupportedFHIRVersions::R4,
    }
}

fn observation() -> Resource {
    ResourceType::Observation
        .deserialize(
            br#"{"resourceType":"Observation","status":"final",
            "category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":"vital-signs"}]}],
            "code":{"coding":[{"system":"http://loinc.org","code":"8867-4","display":"Heart rate"}]},
            "subject":{"reference":"Patient/bench"},
            "effectiveDateTime":"2026-01-01T00:00:00Z",
            "valueQuantity":{"value":72,"unit":"/min","system":"http://unitsofmeasure.org","code":"/min"}}"#,
        )
        .expect("valid Observation")
}

fn write(c: &mut Criterion) {
    let runtime = Runtime::new().expect("runtime");
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL names a migrated database");
    let tenant = TenantId::new(TENANT.to_string()).expect("tenant");
    let project = ProjectId::new(PROJECT.to_string()).expect("project");
    let claims = claims(&tenant);
    let resource = observation();

    let pool = runtime.block_on(async {
        let pool = PgPoolOptions::new()
            .max_connections(u32::try_from(WRITERS).expect("few writers"))
            .connect(&url)
            .await
            .expect("connect");
        sqlx::query("INSERT INTO tenants (id) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(TENANT)
            .execute(&pool)
            .await
            .expect("tenant");
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4') \
             ON CONFLICT DO NOTHING",
        )
        .bind(TENANT)
        .bind(PROJECT)
        .execute(&pool)
        .await
        .expect("project");
        sqlx::query("DELETE FROM resources WHERE tenant = $1")
            .bind(TENANT)
            .execute(&pool)
            .await
            .expect("clear");
        pool
    });
    let repo = PGConnection::pool(pool.clone());

    let mut group = c.benchmark_group("write");
    group.bench_function("create", |b| {
        b.to_async(&runtime).iter(|| async {
            repo.create(
                &tenant,
                &project,
                &claims,
                &SupportedFHIRVersions::R4,
                resource.clone(),
            )
            .await
            .expect("create");
        });
    });
    group.bench_function("update", |b| {
        b.to_async(&runtime).iter(|| async {
            repo.update(
                &tenant,
                &project,
                &claims,
                &SupportedFHIRVersions::R4,
                resource.clone(),
                "bench-update",
            )
            .await
            .expect("update");
        });
    });
    group.bench_function("create_concurrent_8", |b| {
        b.to_async(&runtime).iter(|| async {
            let writes = (0..WRITERS).map(|_| {
                let (repo, tenant, project) = (repo.clone(), tenant.clone(), project.clone());
                let (claims, resource) = (claims.clone(), resource.clone());
                tokio::spawn(async move {
                    repo.create(
                        &tenant,
                        &project,
                        &claims,
                        &SupportedFHIRVersions::R4,
                        resource,
                    )
                    .await
                    .expect("create");
                })
            });
            for write in writes.collect::<Vec<_>>() {
                write.await.expect("joined");
            }
        });
    });
    group.finish();

    runtime.block_on(async {
        sqlx::query("DELETE FROM resources WHERE tenant = $1")
            .bind(TENANT)
            .execute(&pool)
            .await
            .expect("clear");
    });
}

criterion_group!(benches, write);
criterion_main!(benches);
