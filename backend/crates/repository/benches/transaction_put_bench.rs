//! A transaction of `PUT`s to existing resources, as the server runs one:
//! each entry reads the current version, then queues its write.
//!
//! Needs a migrated repository database:
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health \
//!     cargo bench -p haste-repository --bench transaction_put_bench
//! ```

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::{Resource, ResourceType};
use haste_jwt::{ProjectId, ResourceId, TenantId, claims::UserTokenClaims};
use haste_repository::{fhir::FHIRRepository, pg::PGConnection, types::SupportedFHIRVersions};
use sqlx::postgres::PgPoolOptions;
use tokio::runtime::Runtime;

const TENANT: &str = "bench-transaction-put";
const PROJECT: &str = "bench";

fn claims() -> UserTokenClaims {
    serde_json::from_value(serde_json::json!({
        "sub": "bench", "exp": 0, "aud": "bench", "scope": "system/*.*",
        "https://haste.health/tenant": TENANT,
        "https://haste.health/subscription_tier": "unlimited",
        "https://haste.health/project": PROJECT,
        "https://haste.health/user_role": "owner",
        "https://haste.health/user_id": "bench",
        "https://haste.health/resource_type": "ClientApplication",
        "https://haste.health/access_policies": [],
        "https://haste.health/membership": null,
        "https://haste.health/fhir_version": "r4"
    }))
    .expect("valid claims")
}

fn observation(id: &str) -> Resource {
    ResourceType::Observation
        .deserialize(
            format!(
                r#"{{"resourceType":"Observation","id":"{id}","status":"final",
                "code":{{"coding":[{{"system":"http://loinc.org","code":"8867-4"}}]}},
                "subject":{{"reference":"Patient/bench"}},
                "valueQuantity":{{"value":72,"unit":"/min"}}}}"#
            )
            .as_bytes(),
        )
        .expect("valid Observation")
}

/// One transaction: for each id, the read a `PUT` makes, then its write.
async fn put_all(repo: &PGConnection, tenant: &TenantId, project: &ProjectId, ids: &[String]) {
    let claims = claims();
    let tx = repo.transaction(true).await.expect("begin");
    for id in ids {
        tx.read_latest(
            tenant,
            project,
            &ResourceType::Observation,
            &ResourceId::new(id.clone()),
        )
        .await
        .expect("read");
        tx.update(
            tenant,
            project,
            &claims,
            &SupportedFHIRVersions::R4,
            observation(id),
            id,
        )
        .await
        .expect("update");
    }
    tx.commit().await.expect("commit");
}

fn transaction_put(c: &mut Criterion) {
    let runtime = Runtime::new().expect("runtime");
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL names a migrated database");
    let tenant = TenantId::new(TENANT.to_string()).expect("tenant");
    let project = ProjectId::new(PROJECT.to_string()).expect("project");

    let repo = runtime.block_on(async {
        let pool = PgPoolOptions::new()
            .max_connections(4)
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
        PGConnection::pool(pool)
    });

    let mut group = c.benchmark_group("transaction_put");
    group.sample_size(20);
    for entries in [10usize, 100, 1000] {
        let ids: Vec<String> = (0..entries).map(|i| format!("bench-put-{i}")).collect();
        // Every id exists before the measured transactions.
        runtime.block_on(put_all(&repo, &tenant, &project, &ids));
        group.bench_with_input(BenchmarkId::from_parameter(entries), &ids, |b, ids| {
            b.to_async(&runtime)
                .iter(|| put_all(&repo, &tenant, &project, ids));
        });
    }
    group.finish();
}

criterion_group!(benches, transaction_put);
criterion_main!(benches);
