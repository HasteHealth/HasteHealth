//! Integration tests for which row a user update reaches: a user is
//! `(tenant, id)`, and two tenants may hold the same id. Also for what an
//! address has one of in the whole database: the tenant it creates by sign-up.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string, as `user_mfa_secret.rs` describes
//! (`sqlx::test` creates and drops an ephemeral database per test).

use haste_fhir_model::terminology::{BoundCode, IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    types::{
        tenant::{CreateTenant, Tenant},
        user::{AuthMethod, CreateUser, UpdateUser, User, UserRole},
    },
};
use sqlx::PgPool;
use std::time::Duration;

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
) -> Result<User, OperationOutcomeError> {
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

/// Creates the tenant `id`: by sign-up for `signup_email`, or as an operator
/// does with `None`.
async fn create_tenant(
    conn: &PGConnection,
    id: &str,
    signup_email: Option<&str>,
) -> Result<Tenant, OperationOutcomeError> {
    TenantModelAdmin::<_, Tenant, _, _, String>::create(
        conn,
        &TenantId::System,
        CreateTenant {
            id: Some(tenant(id)),
            subscription_tier: None,
            display_name: None,
            logo_data: None,
            logo_content_type: None,
            signup_email: signup_email.map(str::to_string),
        },
    )
    .await
}

/// Whether `result` is a refusal with the issue code `code`.
fn refused_as(result: &Result<Tenant, OperationOutcomeError>, code: &BoundCode<IssueType>) -> bool {
    result.as_ref().is_err_and(|error| {
        error
            .outcome()
            .issue
            .first()
            .is_some_and(|issue| &issue.code == code)
    })
}

/// Begins a sign-up of `email` that creates the tenant `id` and leaves it
/// open.
async fn open_sign_up(
    pool: &PgPool,
    id: &str,
    email: &str,
) -> sqlx::Result<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO tenants (id, signup_email) VALUES ($1, $2)")
        .bind(id)
        .bind(email)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// The address that created each tenant, if one did.
async fn signup_emails(pool: &PgPool) -> sqlx::Result<Vec<(String, Option<String>)>> {
    sqlx::query_as("SELECT id, signup_email FROM tenants ORDER BY id")
        .fetch_all(pool)
        .await
}

/// Sign-up creates one tenant for an address, however the address is cased,
/// and an operator creates any number. A taken id is told apart, also when
/// the address is the one that took it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn sign_up_creates_one_tenant_for_an_address(pool: PgPool) -> sqlx::Result<()> {
    let conn = PGConnection::pool(pool);

    let first = create_tenant(&conn, "alpha", Some("o@example.org")).await;
    assert!(first.is_ok());
    let another = create_tenant(&conn, "beta", Some("O@Example.org")).await;
    assert!(refused_as(&another, &IssueType::conflict()));

    let by_an_operator = create_tenant(&conn, "beta", None).await;
    assert!(by_an_operator.is_ok());
    let by_an_operator_again = create_tenant(&conn, "gamma", None).await;
    assert!(by_an_operator_again.is_ok());

    let taken = create_tenant(&conn, "beta", Some("p@example.org")).await;
    assert!(refused_as(&taken, &IssueType::duplicate()));
    let again = create_tenant(&conn, "alpha", Some("o@example.org")).await;
    assert!(refused_as(&again, &IssueType::duplicate()));
    Ok(())
}

/// A sign-up waits for one still open for the same address: it goes through
/// if that one is rolled back, and is refused once that one is stored.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_sign_up_waits_for_one_open_for_its_address(pool: PgPool) -> sqlx::Result<()> {
    const WAIT: Duration = Duration::from_millis(300);
    let conn = PGConnection::pool(pool.clone());

    let first = open_sign_up(&pool, "alpha", "o@example.org").await?;
    let second = create_tenant(&conn, "beta", Some("o@example.org"));
    tokio::pin!(second);
    assert!(tokio::time::timeout(WAIT, &mut second).await.is_err());
    first.rollback().await?;
    assert!(second.await.is_ok());

    let first = open_sign_up(&pool, "gamma", "p@example.org").await?;
    let second = create_tenant(&conn, "delta", Some("p@example.org"));
    tokio::pin!(second);
    assert!(tokio::time::timeout(WAIT, &mut second).await.is_err());
    first.commit().await?;
    assert!(refused_as(&second.await, &IssueType::conflict()));
    Ok(())
}

/// A tenant from before the migration takes the address of an owner who has
/// accepted, and sign-up then refuses that address another tenant. Of two
/// tenants with one address the first created takes it. A tenant without
/// such an owner has none.
#[sqlx::test(migrations = false)]
async fn a_tenant_from_before_takes_its_owners_address(pool: PgPool) -> sqlx::Result<()> {
    let migrator = sqlx::migrate!("../migrations/sql/repository");
    let migration = migrator
        .iter()
        .find(|migration| migration.description == "signup email replaces owner unique idx")
        .expect("the repository has the migration")
        .version;
    migrator.run_to(migration - 1, &pool).await?;
    sqlx::query(
        "INSERT INTO tenants (id, created_at) VALUES \
         ('alpha', DEFAULT), ('beta', DEFAULT), ('gamma', now() - interval '1 day'), \
         ('delta', DEFAULT), ('epsilon', DEFAULT), ('zeta', DEFAULT)",
    )
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO users (tenant, id, email, role, email_verified) VALUES \
         ('alpha', 'u1', 'o@example.org', 'owner', true), \
         ('alpha', 'u2', 'a@example.org', 'admin', true), \
         ('beta', 'u1', 'p@example.org', 'owner', true), \
         ('gamma', 'u1', 'P@Example.org', 'owner', true), \
         ('delta', 'u1', 'i@example.org', 'owner', false), \
         ('epsilon', 'u1', 'm@example.org', 'member', true)",
    )
    .execute(&pool)
    .await?;

    migrator.run(&pool).await?;

    let expected = [
        ("alpha", Some("o@example.org")),
        ("beta", None),
        ("delta", None),
        ("epsilon", None),
        ("gamma", Some("P@Example.org")),
        ("system", None),
        ("zeta", None),
    ]
    .map(|(id, email)| (id.to_string(), email.map(str::to_string)));
    assert_eq!(signup_emails(&pool).await?, expected);

    let conn = PGConnection::pool(pool);
    let another = create_tenant(&conn, "eta", Some("O@EXAMPLE.org")).await;
    assert!(refused_as(&another, &IssueType::conflict()));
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
