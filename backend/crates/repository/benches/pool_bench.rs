//! Single statements on the pool `create_repo` opens, as the server runs a
//! read or a watermark poll: what a statement costs beyond its own round trip.
//!
//! Needs a migrated repository database:
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health \
//!     cargo bench -p haste-repository --bench pool_bench
//! ```

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, ResourceId, TenantId, UserRole,
    claims::{SubscriptionTier, UserTokenClaims},
    scopes::Scopes,
};
use haste_repository::{
    config::{PostgresRepoConfig, RepoConfig, create_repo},
    fhir::FHIRRepository,
    pg::PGConnection,
    sequence::ResourceSequential,
    types::SupportedFHIRVersions,
};
use std::sync::Arc;
use tokio::runtime::Runtime;

const TENANT: &str = "bench-pool";
const PROJECT: &str = "bench";
/// Reads in flight for the `concurrent` case.
const READERS: usize = 8;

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
    FHIRRelease::R4
        .parse(
            AnyResourceType::Observation,
            br#"{"resourceType":"Observation","status":"final",
            "code":{"coding":[{"system":"http://loinc.org","code":"8867-4","display":"Heart rate"}]},
            "subject":{"reference":"Patient/bench"},
            "effectiveDateTime":"2026-01-01T00:00:00Z",
            "valueQuantity":{"value":72,"unit":"/min","system":"http://unitsofmeasure.org","code":"/min"}}"#,
        )
        .expect("valid Observation")
}

fn pool_of(repo: &PGConnection) -> &sqlx::PgPool {
    let PGConnection::Pool(pool, _) = repo else {
        unreachable!("create_repo opens a pool")
    };
    pool
}

async fn clear(repo: &PGConnection) {
    sqlx::query("DELETE FROM resources WHERE tenant = $1")
        .bind(TENANT)
        .execute(pool_of(repo))
        .await
        .expect("clear");
}

fn pool(c: &mut Criterion) {
    let runtime = Runtime::new().expect("runtime");
    let database_url =
        std::env::var("DATABASE_URL").expect("DATABASE_URL names a migrated database");
    let tenant = TenantId::new(TENANT.to_string()).expect("tenant");
    let project = ProjectId::new(PROJECT.to_string()).expect("project");
    let id = ResourceId::new("bench-read".to_string());

    let repo: Arc<PGConnection> = runtime.block_on(async {
        let repo = create_repo(&RepoConfig::Postgres(PostgresRepoConfig {
            database_url,
            max_connections: u32::try_from(READERS).expect("few readers"),
        }))
        .await
        .expect("connect");
        sqlx::query("INSERT INTO tenants (id) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(TENANT)
            .execute(pool_of(&repo))
            .await
            .expect("tenant");
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4') \
             ON CONFLICT DO NOTHING",
        )
        .bind(TENANT)
        .bind(PROJECT)
        .execute(pool_of(&repo))
        .await
        .expect("project");
        clear(&repo).await;
        repo.update(
            &tenant,
            &project,
            &claims(&tenant),
            &SupportedFHIRVersions::R4,
            observation(),
            id.as_ref(),
        )
        .await
        .expect("seed");
        repo
    });

    let mut group = c.benchmark_group("pool");
    group.bench_function("read_latest", |b| {
        b.to_async(&runtime).iter(|| async {
            repo.read_latest(&tenant, &project, &AnyResourceType::Observation, &id)
                .await
                .expect("read")
                .expect("found");
        });
    });
    group.bench_function("max_safe_sequence", |b| {
        b.to_async(&runtime).iter(|| async {
            repo.max_safe_sequence().await.expect("watermark");
        });
    });
    group.bench_function("read_latest_concurrent_8", |b| {
        b.to_async(&runtime).iter(|| async {
            let reads = (0..READERS).map(|_| {
                let (repo, tenant, project, id) =
                    (repo.clone(), tenant.clone(), project.clone(), id.clone());
                tokio::spawn(async move {
                    repo.read_latest(&tenant, &project, &AnyResourceType::Observation, &id)
                        .await
                        .expect("read")
                        .expect("found");
                })
            });
            for read in reads.collect::<Vec<_>>() {
                read.await.expect("joined");
            }
        });
    });
    group.finish();

    runtime.block_on(clear(&repo));
}

criterion_group!(benches, pool);
criterion_main!(benches);
