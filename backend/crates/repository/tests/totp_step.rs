//! Integration tests for a TOTP credential accepting each code once.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string, as `user_mfa_secret.rs` describes
//! (`sqlx::test` creates and drops an ephemeral database per test).

use haste_jwt::TenantId;
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    totp_step::TotpStepProvider,
    types::{
        mfa::{MFACredentialType, UserMFACredentialCreate},
        scope::UserId,
    },
};
use sqlx::PgPool;

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

/// A tenant with one user, and the id of a TOTP credential of theirs.
async fn credential(pool: &PgPool, tenant_id: &str) -> sqlx::Result<String> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(tenant_id)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO users (tenant, id, email, role) VALUES ($1, 'u1', 'u1@example.com', 'member')",
    )
    .bind(tenant_id)
    .execute(pool)
    .await?;

    let credential = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::create(
        &PGConnection::pool(pool.clone()),
        &tenant(tenant_id),
        UserMFACredentialCreate {
            user_id: UserId::new("u1".to_string()),
            credential_type: MFACredentialType::TOTP,
            totp_algorithm: None,
            totp_digits: None,
            totp_period: None,
            totp_skew: None,
        },
    )
    .await
    .expect("the credential is stored");
    Ok(credential.id.expect("a stored credential has an id"))
}

/// A step is accepted once, and no earlier step after it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_step_is_accepted_once_and_only_forward(pool: PgPool) -> sqlx::Result<()> {
    let id = credential(&pool, "alpha").await?;
    let conn = PGConnection::pool(pool);
    let accept = async |tenant_id: &str, step: u64| {
        conn.accept_totp_step(&tenant(tenant_id), &id, step)
            .await
            .expect("the statement runs")
    };

    assert!(accept("alpha", 10).await);
    assert!(!accept("alpha", 10).await);
    assert!(!accept("alpha", 9).await);
    assert!(accept("alpha", 11).await);
    // The credential is its tenant's.
    assert!(!accept("beta", 12).await);
    Ok(())
}

/// Of the requests that present one code at once, one is accepted.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn one_of_the_requests_with_a_code_is_accepted(pool: PgPool) -> sqlx::Result<()> {
    let id = credential(&pool, "alpha").await?;
    let conn = PGConnection::pool(pool);

    let attempts = (0..16)
        .map(|_| {
            let (conn, id) = (conn.clone(), id.clone());
            tokio::spawn(async move {
                conn.accept_totp_step(&tenant("alpha"), &id, 10)
                    .await
                    .expect("the statement runs")
            })
        })
        .collect::<Vec<_>>();
    let mut accepted = 0;
    for attempt in attempts {
        accepted += usize::from(attempt.await.expect("the task ends"));
    }

    assert_eq!(accepted, 1);
    Ok(())
}
