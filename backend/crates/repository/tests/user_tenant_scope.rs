//! Integration tests for which row a user update reaches: a user is
//! `(tenant, id)`, and two tenants may hold the same id.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string, as `user_mfa_secret.rs` describes
//! (`sqlx::test` creates and drops an ephemeral database per test).

use haste_jwt::TenantId;
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    types::user::{AuthMethod, CreateUser, UpdateUser, User, UserRole},
};
use sqlx::PgPool;

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

/// The tenants `alpha` and `beta`, and a connection to them.
async fn two_tenants(pool: PgPool) -> sqlx::Result<PGConnection> {
    sqlx::query("INSERT INTO tenants (id) VALUES ('alpha'), ('beta')")
        .execute(&pool)
        .await?;
    Ok(PGConnection::pool(pool))
}

async fn create_as(
    conn: &PGConnection,
    tenant_id: &str,
    id: &str,
    email: &str,
    role: UserRole,
) -> Result<User, haste_fhir_operation_error::OperationOutcomeError> {
    TenantModelAdmin::<CreateUser, _, _, _, String>::create(
        conn,
        &tenant(tenant_id),
        CreateUser {
            id: id.to_string(),
            email: Some(email.to_string()),
            role,
            method: AuthMethod::EmailPassword,
            provider_id: None,
            password: None,
            email_verified: false,
        },
    )
    .await
}

async fn create(conn: &PGConnection, tenant_id: &str, id: &str, email: &str) -> User {
    create_as(conn, tenant_id, id, email, UserRole::Member)
        .await
        .expect("the user is created")
}

async fn read(conn: &PGConnection, tenant_id: &str, id: &str) -> Option<User> {
    TenantModelAdmin::<CreateUser, _, _, _, _>::read(conn, &tenant(tenant_id), &id.to_string())
        .await
        .expect("the read runs")
}

async fn set_email(
    conn: &PGConnection,
    tenant_id: &str,
    id: &str,
    email: &str,
) -> Result<User, haste_fhir_operation_error::OperationOutcomeError> {
    TenantModelAdmin::<CreateUser, _, _, _, String>::update(
        conn,
        &tenant(tenant_id),
        UpdateUser {
            id: id.to_string(),
            email: Some(email.to_string()),
            role: None,
            method: None,
            provider_id: None,
            password: None,
            email_verified: Some(true),
        },
    )
    .await
}

/// An address is one user of a tenant, and what it is in another tenant does
/// not count: each of two tenants may have it as an owner.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn an_address_is_unique_in_its_tenant_only(pool: PgPool) -> sqlx::Result<()> {
    let conn = two_tenants(pool).await?;
    let owner = |tenant_id, id| create_as(&conn, tenant_id, id, "o@example.org", UserRole::Owner);

    assert!(owner("alpha", "u1").await.is_ok());
    assert!(owner("beta", "u2").await.is_ok());
    assert!(owner("beta", "u3").await.is_err());
    Ok(())
}

/// An update changes the acting tenant's user and not the user another
/// tenant holds under the same id.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn an_update_reaches_the_acting_tenants_user_only(pool: PgPool) -> sqlx::Result<()> {
    let conn = two_tenants(pool).await?;
    create(&conn, "alpha", "shared", "alpha@example.com").await;
    create(&conn, "beta", "shared", "beta@example.com").await;

    let updated = set_email(&conn, "alpha", "shared", "new@example.com")
        .await
        .expect("the update runs");
    assert_eq!(updated.tenant, tenant("alpha"));
    assert_eq!(updated.email.as_deref(), Some("new@example.com"));

    let beta = read(&conn, "beta", "shared").await.expect("beta's user");
    assert_eq!(beta.email.as_deref(), Some("beta@example.com"));
    assert!(!beta.email_verified);
    Ok(())
}

/// An update of an id the acting tenant does not hold changes nothing.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn an_update_of_an_id_the_tenant_lacks_changes_no_row(pool: PgPool) -> sqlx::Result<()> {
    let conn = two_tenants(pool).await?;
    create(&conn, "alpha", "only-alpha", "alpha@example.com").await;

    assert!(
        set_email(&conn, "beta", "only-alpha", "new@example.com")
            .await
            .is_err()
    );

    let alpha = read(&conn, "alpha", "only-alpha")
        .await
        .expect("alpha's user");
    assert_eq!(alpha.email.as_deref(), Some("alpha@example.com"));
    assert!(read(&conn, "beta", "only-alpha").await.is_none());
    Ok(())
}
