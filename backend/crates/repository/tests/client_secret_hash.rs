//! Integration tests for the `client_secret_hash` table and
//! `ClientSecretHashProvider`
//! (see `../migrations/sql/repository/20261215120000_client_secret_hash.sql`).
//!
//! Requires a reachable Postgres instance, e.g. `docker-services-compose.yml`'s
//! `postgres` service, with `DATABASE_URL` set to an admin-capable connection
//! string (`sqlx::test` creates and drops an ephemeral database per test):
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health cargo test -p haste-repository
//! ```

use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    client_secret_hash::{ClientSecretHash, ClientSecretHashProvider},
    fhir::FHIRRepository,
    pg::PGConnection,
};
use sqlx::{PgPool, types::time::OffsetDateTime};

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

fn project(id: &str) -> ProjectId {
    ProjectId::new(id.to_string()).unwrap()
}

/// A hash in the format the table holds. What it is the hash of does not
/// matter here, so `of` only tells one from another.
fn hash(of: &str) -> String {
    format!("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0${of}")
}

/// A project of `tenant`, which is created with it when it is new.
/// A time to the microsecond, as the table keeps it: `micros` past
/// 2025-12-15T12:00:00Z.
fn at(micros: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos((1_765_800_000_000_000 + i128::from(micros)) * 1000)
        .unwrap()
}

async fn create_project(pool: &PgPool, tenant: &str, project: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(tenant)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4')")
        .bind(tenant)
        .bind(project)
        .execute(pool)
        .await?;
    Ok(())
}

async fn hash_count(pool: &PgPool, tenant: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM client_secret_hash WHERE tenant = $1")
        .bind(tenant)
        .fetch_one(pool)
        .await
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_client_starts_without_a_hash(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool);

    assert_eq!(
        repo.client_secret_hash(&tenant("acme"), &project("clinic"), "client-1")
            .await
            .unwrap(),
        None
    );
    assert!(
        !repo
            .delete_client_secret_hash(&tenant("acme"), &project("clinic"), "client-1")
            .await
            .unwrap()
    );
    Ok(())
}

/// A stored hash is read back with the time it was set, to the microsecond.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_stored_hash_is_read_back(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool);
    let set_at = at(123_456);

    repo.put_client_secret_hash(
        &tenant("acme"),
        &project("clinic"),
        "client-1",
        &hash("one"),
        set_at,
    )
    .await
    .unwrap();

    assert_eq!(
        repo.client_secret_hash(&tenant("acme"), &project("clinic"), "client-1")
            .await
            .unwrap(),
        Some(ClientSecretHash {
            hash: hash("one"),
            set_at
        })
    );
    Ok(())
}

/// A second put replaces the hash and the time it was set.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_put_replaces_the_hash(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());
    let (acme, clinic) = (tenant("acme"), project("clinic"));
    repo.put_client_secret_hash(&acme, &clinic, "client-1", &hash("first"), at(1))
        .await
        .unwrap();

    repo.put_client_secret_hash(&acme, &clinic, "client-1", &hash("second"), at(2))
        .await
        .unwrap();

    assert_eq!(
        repo.client_secret_hash(&acme, &clinic, "client-1")
            .await
            .unwrap(),
        Some(ClientSecretHash {
            hash: hash("second"),
            set_at: at(2)
        })
    );
    assert_eq!(hash_count(&pool, "acme").await?, 1);
    Ok(())
}

/// The tenant, the project and the client each tell hashes apart.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn hashes_are_kept_apart_by_tenant_project_and_client(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    create_project(&pool, "acme", "lab").await?;
    create_project(&pool, "globex", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());
    let clients = [
        ("acme", "clinic", "client-1"),
        ("acme", "clinic", "client-2"),
        ("acme", "lab", "client-1"),
        ("globex", "clinic", "client-1"),
    ];
    for (tenant_id, project_id, client) in clients {
        repo.put_client_secret_hash(
            &tenant(tenant_id),
            &project(project_id),
            client,
            &hash(&format!("{tenant_id}-{project_id}-{client}")),
            at(0),
        )
        .await
        .unwrap();
    }

    for (tenant_id, project_id, client) in clients {
        let stored = repo
            .client_secret_hash(&tenant(tenant_id), &project(project_id), client)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.hash,
            hash(&format!("{tenant_id}-{project_id}-{client}"))
        );
    }

    assert!(
        repo.delete_client_secret_hash(&tenant("acme"), &project("clinic"), "client-1")
            .await
            .unwrap()
    );
    assert_eq!(hash_count(&pool, "acme").await?, 2);
    assert_eq!(hash_count(&pool, "globex").await?, 1);
    Ok(())
}

/// The table takes a hash, not what a client would present.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn only_an_argon2id_hash_is_stored(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());

    for not_a_hash in [
        "",
        "a-value-a-client-presents",
        "$2b$12$abcdefghijklmnopqrstuv",
    ] {
        assert!(
            repo.put_client_secret_hash(
                &tenant("acme"),
                &project("clinic"),
                "client-1",
                not_a_hash,
                at(0)
            )
            .await
            .is_err(),
            "{not_a_hash:?} was stored"
        );
    }
    assert_eq!(hash_count(&pool, "acme").await?, 0);

    let refused = sqlx::query(
        "INSERT INTO client_secret_hash (tenant, project, client_id, hash) VALUES ('acme', 'clinic', 'client-1', 'plain')",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(
        refused.to_string().contains("client_secret_hash_argon2id"),
        "{refused}"
    );
    Ok(())
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_hash_needs_its_project(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());

    assert!(
        repo.put_client_secret_hash(
            &tenant("acme"),
            &project("lab"),
            "client-1",
            &hash("x"),
            at(0)
        )
        .await
        .is_err()
    );
    assert!(
        repo.put_client_secret_hash(
            &tenant("globex"),
            &project("clinic"),
            "client-1",
            &hash("x"),
            at(0)
        )
        .await
        .is_err()
    );
    assert_eq!(hash_count(&pool, "acme").await?, 0);
    Ok(())
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn deleting_a_project_or_a_tenant_deletes_its_hashes(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    create_project(&pool, "acme", "lab").await?;
    create_project(&pool, "globex", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());
    for (tenant_id, project_id) in [("acme", "clinic"), ("acme", "lab"), ("globex", "clinic")] {
        repo.put_client_secret_hash(
            &tenant(tenant_id),
            &project(project_id),
            "client-1",
            &hash("x"),
            at(0),
        )
        .await
        .unwrap();
    }

    sqlx::query("DELETE FROM projects WHERE tenant = 'acme' AND id = 'lab'")
        .execute(&pool)
        .await?;

    assert_eq!(hash_count(&pool, "acme").await?, 1);
    assert_eq!(hash_count(&pool, "globex").await?, 1);

    sqlx::query("DELETE FROM tenants WHERE id = 'acme'")
        .execute(&pool)
        .await?;

    assert_eq!(hash_count(&pool, "acme").await?, 0);
    assert_eq!(hash_count(&pool, "globex").await?, 1);
    Ok(())
}

/// Inside a transaction a hash is stored, replaced and removed with the rest
/// of the transaction.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_transaction_commits_or_rolls_back_its_hashes(pool: PgPool) -> sqlx::Result<()> {
    create_project(&pool, "acme", "clinic").await?;
    let repo = PGConnection::pool(pool.clone());
    let (acme, clinic) = (tenant("acme"), project("clinic"));
    repo.put_client_secret_hash(&acme, &clinic, "kept", &hash("before"), at(0))
        .await
        .unwrap();

    let transaction = repo.transaction(false).await.unwrap();
    transaction
        .put_client_secret_hash(&acme, &clinic, "new", &hash("new"), at(0))
        .await
        .unwrap();
    assert!(
        transaction
            .delete_client_secret_hash(&acme, &clinic, "kept")
            .await
            .unwrap()
    );
    // The transaction reads its own writes, and nobody else does yet.
    assert!(
        transaction
            .client_secret_hash(&acme, &clinic, "new")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        repo.client_secret_hash(&acme, &clinic, "new")
            .await
            .unwrap(),
        None
    );
    transaction.rollback().await.unwrap();

    assert_eq!(
        repo.client_secret_hash(&acme, &clinic, "new")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        repo.client_secret_hash(&acme, &clinic, "kept")
            .await
            .unwrap()
            .map(|stored| stored.hash),
        Some(hash("before"))
    );

    let transaction = repo.transaction(false).await.unwrap();
    let set_at = at(7);
    transaction
        .put_client_secret_hash(&acme, &clinic, "new", &hash("new"), set_at)
        .await
        .unwrap();
    transaction.commit().await.unwrap();

    assert_eq!(
        repo.client_secret_hash(&acme, &clinic, "new")
            .await
            .unwrap(),
        Some(ClientSecretHash {
            hash: hash("new"),
            set_at
        })
    );
    Ok(())
}
