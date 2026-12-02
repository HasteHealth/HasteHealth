//! A transaction read flushes buffered writes only when it reads one of them.
//!
//! Requires `DATABASE_URL` (see `version_read.rs`).

use haste_fhir_model::r4::generated::resources::{Resource, ResourceType};
use haste_jwt::{ProjectId, ResourceId, TenantId, claims::UserTokenClaims};
use haste_repository::{fhir::FHIRRepository, pg::PGConnection, types::SupportedFHIRVersions};
use sqlx::PgPool;

fn claims() -> UserTokenClaims {
    serde_json::from_value(serde_json::json!({
        "sub": "test", "exp": 0, "aud": "test", "scope": "system/*.*",
        "https://haste.health/tenant": "t",
        "https://haste.health/subscription_tier": "unlimited",
        "https://haste.health/project": "p",
        "https://haste.health/user_role": "owner",
        "https://haste.health/user_id": "test",
        "https://haste.health/resource_type": "ClientApplication",
        "https://haste.health/access_policies": [],
        "https://haste.health/membership": null,
        "https://haste.health/fhir_version": "r4"
    }))
    .unwrap()
}

fn observation(id: &str, status: &str) -> Resource {
    ResourceType::Observation
        .deserialize(
            format!(
                r#"{{"resourceType":"Observation","id":"{id}","status":"{status}","code":{{"text":"x"}}}}"#
            )
            .as_bytes(),
        )
        .unwrap()
}

fn status(resource: &Resource) -> String {
    serde_json::to_value(resource).unwrap()["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn reads_see_buffered_writes_and_order_is_kept(pool: PgPool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ('t')")
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ('t', 'p', 'r4')")
        .execute(&pool)
        .await?;
    let (tenant, project) = (
        TenantId::new("t".into()).unwrap(),
        ProjectId::new("p".into()).unwrap(),
    );
    let (claims, v) = (claims(), SupportedFHIRVersions::R4);
    let ty = ResourceType::Observation;
    let rid = |s: &str| ResourceId::new(s.to_string());

    let repo = PGConnection::pool(pool.clone());
    repo.update(
        &tenant,
        &project,
        &claims,
        &v,
        observation("C", "registered"),
        "C",
    )
    .await
    .unwrap();

    let tx = repo.transaction(true).await.unwrap();
    tx.update(
        &tenant,
        &project,
        &claims,
        &v,
        observation("A", "final"),
        "A",
    )
    .await
    .unwrap();
    tx.update(
        &tenant,
        &project,
        &claims,
        &v,
        observation("B", "final"),
        "B",
    )
    .await
    .unwrap();

    let c = tx
        .read_latest(&tenant, &project, &ty, &rid("C"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status(&c), "registered");
    let a = tx
        .read_latest(&tenant, &project, &ty, &rid("A"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status(&a), "final");

    tx.delete(
        &tenant,
        &project,
        &claims,
        &v,
        observation("B", "final"),
        "B",
    )
    .await
    .unwrap();
    assert!(
        tx.read_latest(&tenant, &project, &ty, &rid("B"))
            .await
            .unwrap()
            .is_none()
    );
    tx.commit().await.unwrap();

    let written: Vec<String> = sqlx::query_scalar(
        "SELECT resource->>'id' || ':' || deleted::text FROM resources \
         WHERE tenant = 't' AND resource->>'id' IN ('A','B') ORDER BY sequence",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(written, ["A:false", "B:false", "B:true"]);
    Ok(())
}
