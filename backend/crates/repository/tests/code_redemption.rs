//! Integration tests for spending a single-use code: one caller removes it.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string, as `user_mfa_secret.rs` describes
//! (`sqlx::test` creates and drops an ephemeral database per test).

use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    admin::ProjectModelAdmin,
    code_redemption::CodeRedemptionProvider,
    pg::PGConnection,
    types::authorization_code::{AuthorizationCodeKind, CreateAuthorizationCode},
};
use sqlx::PgPool;
use std::time::Duration;

fn tenant() -> TenantId {
    TenantId::new("alpha".to_string()).unwrap()
}

/// A tenant with a user, and a refresh token of theirs.
async fn refresh_token(pool: &PgPool) -> sqlx::Result<String> {
    sqlx::query("INSERT INTO tenants (id) VALUES ('alpha')")
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ('alpha', 'system', 'r4')")
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO users (tenant, id, email, role, method) \
         VALUES ('alpha', 'u1', 'u1@example.com', 'member', 'email-password')",
    )
    .execute(pool)
    .await?;

    let code = ProjectModelAdmin::<_, _, _, _, String>::create(
        &PGConnection::pool(pool.clone()),
        &tenant(),
        &ProjectId::System,
        CreateAuthorizationCode {
            membership: None,
            expires_in: Duration::from_secs(600),
            kind: AuthorizationCodeKind::RefreshToken,
            user_id: "u1".to_string(),
            client_id: None,
            pkce_code_challenge: None,
            pkce_code_challenge_method: None,
            redirect_uri: None,
            meta: None,
        },
    )
    .await
    .expect("the code is stored");
    Ok(code.code)
}

/// Of the requests that present one code at once, one spends it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_code_is_redeemed_once(pool: PgPool) -> sqlx::Result<()> {
    let code = refresh_token(&pool).await?;
    let conn = PGConnection::pool(pool);

    let attempts = (0..16).map(|_| {
        let (conn, code) = (conn.clone(), code.clone());
        tokio::spawn(async move {
            conn.redeem_code(&tenant(), &ProjectId::System, &code)
                .await
                .expect("the statement runs")
        })
    });
    let mut redeemed = 0;
    for attempt in attempts.collect::<Vec<_>>() {
        redeemed += usize::from(attempt.await.expect("the task ends"));
    }

    assert_eq!(redeemed, 1);
    Ok(())
}

/// A code is spent in its own project only.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_code_is_redeemed_in_its_project(pool: PgPool) -> sqlx::Result<()> {
    let code = refresh_token(&pool).await?;
    let conn = PGConnection::pool(pool);
    let other = ProjectId::new("other".to_string()).unwrap();

    assert!(!conn.redeem_code(&tenant(), &other, &code).await.unwrap());
    assert!(
        conn.redeem_code(&tenant(), &ProjectId::System, &code)
            .await
            .unwrap()
    );
    Ok(())
}
