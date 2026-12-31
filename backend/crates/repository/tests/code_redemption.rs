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
    types::authorization_code::{
        AuthorizationCodeKind, AuthorizationCodeSearchClaims, CreateAuthorizationCode,
    },
};
use sqlx::PgPool;
use std::time::Duration;

fn tenant() -> TenantId {
    TenantId::new("alpha".to_string()).unwrap()
}

fn other_project() -> ProjectId {
    ProjectId::new("other".to_string()).unwrap()
}

/// A tenant with two projects and two users.
async fn seed(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ('alpha')")
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version) \
         VALUES ('alpha', 'system', 'r4'), ('alpha', 'other', 'r4')",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO users (tenant, id, email, role, method) \
         VALUES ('alpha', 'u1', 'u1@example.com', 'member', 'email-password'), \
                ('alpha', 'u2', 'u2@example.com', 'member', 'email-password')",
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// A code of `kind` for `user_id` in `project`, as it is issued.
async fn issue(
    pool: &PgPool,
    project: &ProjectId,
    user_id: &str,
    kind: AuthorizationCodeKind,
) -> String {
    ProjectModelAdmin::<_, _, _, _, String>::create(
        &PGConnection::pool(pool.clone()),
        &tenant(),
        project,
        CreateAuthorizationCode {
            membership: None,
            expires_in: Duration::from_secs(600),
            kind,
            user_id: user_id.to_string(),
            client_id: None,
            pkce_code_challenge: None,
            pkce_code_challenge_method: None,
            redirect_uri: None,
            meta: None,
        },
    )
    .await
    .expect("the code is stored")
    .issued()
    .expect("a created code is returned as issued")
}

/// A tenant with a user, and a refresh token of theirs.
async fn refresh_token(pool: &PgPool) -> sqlx::Result<String> {
    seed(pool).await?;
    Ok(issue(
        pool,
        &ProjectId::System,
        "u1",
        AuthorizationCodeKind::RefreshToken,
    )
    .await)
}

/// The refresh tokens of `user_id`.
fn refresh_tokens_of(user_id: &str) -> AuthorizationCodeSearchClaims {
    AuthorizationCodeSearchClaims {
        client_id: None,
        code: None,
        kind: Some(AuthorizationCodeKind::RefreshToken),
        user_id: Some(user_id.to_string()),
        user_agent: None,
        is_expired: None,
    }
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

    assert!(
        !conn
            .redeem_code(&tenant(), &other_project(), &code)
            .await
            .unwrap()
    );
    assert!(
        conn.redeem_code(&tenant(), &ProjectId::System, &code)
            .await
            .unwrap()
    );
    Ok(())
}

/// What is stored of a code is its hash: the table holds the code in no
/// column, a row read back has none, and the hash is not a code.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_code_is_stored_as_its_hash(pool: PgPool) -> sqlx::Result<()> {
    let code = refresh_token(&pool).await?;
    let conn = PGConnection::pool(pool.clone());

    let verbatim: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM authorization_code row WHERE row::text LIKE '%' || $1 || '%'",
    )
    .bind(&code)
    .fetch_one(&pool)
    .await?;
    assert_eq!(verbatim, 0);

    // The hash is the one Postgres computes, which is how the migration
    // wrote those of the codes stored before it.
    let (hash, by_postgres): (String, String) = sqlx::query_as(
        "SELECT code_hash, encode(sha256(convert_to($1, 'UTF8')), 'hex') FROM authorization_code",
    )
    .bind(&code)
    .fetch_one(&pool)
    .await?;
    assert_eq!(hash, by_postgres);

    let read = ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, String>::read(
        &conn,
        &tenant(),
        &ProjectId::System,
        &code,
    )
    .await
    .unwrap()
    .expect("a code is found by its value as issued");
    assert_eq!(read.code, None);
    assert_eq!(read.kind, AuthorizationCodeKind::RefreshToken);

    let found = ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, String>::search(
        &conn,
        &tenant(),
        &ProjectId::System,
        &AuthorizationCodeSearchClaims {
            code: Some(code.clone()),
            ..refresh_tokens_of("u1")
        },
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 1);

    let by_hash = ProjectModelAdmin::<CreateAuthorizationCode, _, _, _, String>::read(
        &conn,
        &tenant(),
        &ProjectId::System,
        &hash,
    )
    .await
    .unwrap();
    assert!(by_hash.is_none());
    assert!(
        !conn
            .redeem_code(&tenant(), &ProjectId::System, &hash)
            .await
            .unwrap()
    );
    assert!(
        conn.redeem_code(&tenant(), &ProjectId::System, &code)
            .await
            .unwrap()
    );
    Ok(())
}

/// Codes are removed by what they are: those the clauses match, in one
/// project or in all of the tenant's, and no others.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn codes_are_removed_by_what_they_are(pool: PgPool) -> sqlx::Result<()> {
    seed(&pool).await?;
    let conn = PGConnection::pool(pool.clone());
    let refresh = AuthorizationCodeKind::RefreshToken;
    let in_system = issue(&pool, &ProjectId::System, "u1", refresh.clone()).await;
    let in_other = issue(&pool, &other_project(), "u1", refresh.clone()).await;
    let reset = issue(
        &pool,
        &ProjectId::System,
        "u1",
        AuthorizationCodeKind::PasswordReset,
    )
    .await;
    let of_another = issue(&pool, &ProjectId::System, "u2", refresh).await;

    let removed = conn
        .remove_codes(
            &tenant(),
            Some(&ProjectId::System),
            &refresh_tokens_of("u1"),
        )
        .await
        .unwrap();
    assert_eq!(removed, 1);
    assert!(
        !conn
            .redeem_code(&tenant(), &ProjectId::System, &in_system)
            .await
            .unwrap()
    );

    // With no project, the user's refresh tokens in every project.
    let another = issue(
        &pool,
        &ProjectId::System,
        "u1",
        AuthorizationCodeKind::RefreshToken,
    )
    .await;
    let removed = conn
        .remove_codes(&tenant(), None, &refresh_tokens_of("u1"))
        .await
        .unwrap();
    assert_eq!(removed, 2);
    for (project, gone) in [(ProjectId::System, &another), (other_project(), &in_other)] {
        assert!(!conn.redeem_code(&tenant(), &project, gone).await.unwrap());
    }

    // The user's other codes and another user's tokens are still there.
    for kept in [&reset, &of_another] {
        assert!(
            conn.redeem_code(&tenant(), &ProjectId::System, kept)
                .await
                .unwrap()
        );
    }
    Ok(())
}

/// A code stored as it was issued, before the table held hashes, still
/// answers to whoever holds it once the migration has hashed it.
#[sqlx::test(migrations = false)]
async fn a_code_stored_before_is_hashed_where_it_is(pool: PgPool) -> sqlx::Result<()> {
    let migrator = sqlx::migrate!("../migrations/sql/repository");
    let hashing = migrator
        .iter()
        .find(|migration| migration.description == "authorization code hash")
        .expect("the repository has the migration")
        .version;
    migrator.run_to(hashing - 1, &pool).await?;
    seed(&pool).await?;
    sqlx::query(
        "INSERT INTO authorization_code (tenant, project, kind, code, expires_in, user_id) \
         VALUES ('alpha', 'system', 'refresh_token', 'issued-before', interval '10 minutes', 'u1')",
    )
    .execute(&pool)
    .await?;

    migrator.run(&pool).await?;

    let verbatim: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM authorization_code row WHERE row::text LIKE '%issued-before%'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(verbatim, 0);
    assert!(
        PGConnection::pool(pool)
            .redeem_code(&tenant(), &ProjectId::System, "issued-before")
            .await
            .unwrap()
    );
    Ok(())
}
