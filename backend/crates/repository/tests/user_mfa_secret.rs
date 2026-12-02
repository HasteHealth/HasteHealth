//! Integration tests for where a TOTP credential's secret is stored
//! (see `../migrations/sql/repository/20261127120000_user_mfa_secret_store.sql`): the
//! trigger that removes it with the credential.
//!
//! Requires a reachable Postgres instance, e.g. `docker-services-compose.yml`'s
//! `postgres` service, with `DATABASE_URL` set to an admin-capable connection
//! string (`sqlx::test` creates and drops an ephemeral database per test):
//!
//! ```sh
//! DATABASE_URL=postgresql://postgres:postgres@127.0.0.1/haste_health cargo test -p haste-repository
//! ```

use haste_jwt::TenantId;
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    tenant_key::TenantKeyProvider,
    tenant_secret::{TenantSecret, TenantSecretKind, TenantSecretProvider},
    types::{
        mfa::{MFACredentialType, MFAKey, UserMFACredential, UserMFACredentialCreate},
        scope::UserId,
    },
};
use sqlx::PgPool;

use TenantSecretKind::{IdpClientSecret, MfaTotp};

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

/// A tenant with its first key and the users `users`.
async fn create_tenant(pool: &PgPool, id: &str, users: &[&str]) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(id)
        .execute(pool)
        .await?;
    PGConnection::pool(pool.clone())
        .create_first_tenant_key(&tenant(id), b"wrapped", "platform")
        .await
        .unwrap();
    for user in users {
        sqlx::query(
            "INSERT INTO users (tenant, id, email, role) VALUES ($1, $2, $2 || '@example.com', 'member')",
        )
        .bind(id)
        .bind(user)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// A credential as it is created now, with its secret in the secret store.
async fn create_credential(repo: &PGConnection, tenant_id: &str, user: &str) -> UserMFACredential {
    let credential = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::create(
        repo,
        &tenant(tenant_id),
        UserMFACredentialCreate {
            user_id: UserId::new(user.to_string()),
            credential_type: MFACredentialType::TOTP,
            totp_algorithm: None,
            totp_digits: None,
            totp_period: None,
            totp_skew: None,
        },
    )
    .await
    .unwrap();
    store_secret(repo, tenant_id, MfaTotp, credential.id.as_deref().unwrap()).await;
    credential
}

async fn store_secret(repo: &PGConnection, tenant_id: &str, kind: TenantSecretKind, owner: &str) {
    let secret = TenantSecret {
        key_version: 1,
        nonce: b"nonce".to_vec(),
        ciphertext: b"ciphertext".to_vec(),
    };
    repo.put_tenant_secret(&tenant(tenant_id), kind, owner, &secret)
        .await
        .unwrap();
}

/// A credential as it was created before the secret store: the secret is in
/// its own row. Answers its id.
async fn create_credential_with_own_secret(
    pool: &PgPool,
    tenant_id: &str,
    user: &str,
    ciphertext: &[u8],
) -> sqlx::Result<String> {
    sqlx::query_scalar(
        r"
            INSERT INTO user_mfa_credential (tenant, user_id, credential_type, secret_ciphertext, secret_nonce, key_id)
            VALUES ($1, $2, 'totp', $3, 'nonce', 'AES_KEY')
            RETURNING id::TEXT
        ",
    )
    .bind(tenant_id)
    .bind(user)
    .bind(ciphertext)
    .fetch_one(pool)
    .await
}

async fn has_secret(
    repo: &PGConnection,
    tenant_id: &str,
    kind: TenantSecretKind,
    owner: &str,
) -> bool {
    repo.tenant_secret(&tenant(tenant_id), kind, owner)
        .await
        .unwrap()
        .is_some()
}

/// The rows of `user_mfa_credential`, `tenant_secret` and `tenant_key`.
async fn row_counts(pool: &PgPool) -> sqlx::Result<(i64, i64, i64)> {
    sqlx::query_as(
        r"
            SELECT
                (SELECT count(*) FROM user_mfa_credential),
                (SELECT count(*) FROM tenant_secret),
                (SELECT count(*) FROM tenant_key)
        ",
    )
    .fetch_one(pool)
    .await
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_new_credential_holds_no_secret_in_its_row(pool: PgPool) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann"]).await?;
    let repo = PGConnection::pool(pool.clone());

    let created = create_credential(&repo, "acme", "ann").await;
    let read = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::read(
        &repo,
        &tenant("acme"),
        &MFAKey::new(UserId::new("ann".to_string()), created.id.clone().unwrap()),
    )
    .await
    .unwrap()
    .unwrap();

    for credential in [created, read] {
        assert_eq!(credential.credential_type, "totp");
        assert!(!credential.is_active);
    }
    let row_is_empty: bool = sqlx::query_scalar(
        "SELECT secret_ciphertext IS NULL AND secret_nonce IS NULL AND key_id IS NULL FROM user_mfa_credential",
    )
    .fetch_one(&pool)
    .await?;
    assert!(row_is_empty);
    Ok(())
}

/// A credential created before the secret store is still read. The secret
/// its row holds is no part of what is read.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_credential_with_a_secret_in_its_row_is_still_read(pool: PgPool) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann"]).await?;
    let id = create_credential_with_own_secret(&pool, "acme", "ann", b"old-ciphertext").await?;
    let repo = PGConnection::pool(pool);

    let credential = TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::read(
        &repo,
        &tenant("acme"),
        &MFAKey::new(UserId::new("ann".to_string()), id.clone()),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(credential.id, Some(id));
    assert_eq!(credential.user_id, "ann");
    assert_eq!(credential.credential_type, "totp");
    Ok(())
}

/// The row holds the whole of a secret or none of it.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_row_holds_a_whole_secret_or_none(pool: PgPool) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann"]).await?;
    create_credential_with_own_secret(&pool, "acme", "ann", b"old-ciphertext").await?;

    for update in [
        "UPDATE user_mfa_credential SET secret_ciphertext = NULL",
        "UPDATE user_mfa_credential SET secret_nonce = NULL",
        "UPDATE user_mfa_credential SET key_id = NULL",
    ] {
        let refused = sqlx::query(update).execute(&pool).await.unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("user_mfa_credential_own_secret"),
            "{update}: {refused}"
        );
    }
    sqlx::query(
        "UPDATE user_mfa_credential SET secret_ciphertext = NULL, secret_nonce = NULL, key_id = NULL",
    )
    .execute(&pool)
    .await?;
    Ok(())
}

/// Only the deleted credential's own secret goes: not another credential's,
/// and not a secret of another kind or tenant that has the same owner.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn deleting_a_credential_deletes_its_secret(pool: PgPool) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann"]).await?;
    create_tenant(&pool, "globex", &[]).await?;
    let repo = PGConnection::pool(pool);
    let deleted = create_credential(&repo, "acme", "ann").await.id.unwrap();
    let kept = create_credential(&repo, "acme", "ann").await.id.unwrap();
    store_secret(&repo, "acme", IdpClientSecret, &deleted).await;
    store_secret(&repo, "globex", MfaTotp, &deleted).await;

    TenantModelAdmin::<UserMFACredentialCreate, _, _, _, _>::delete(
        &repo,
        &tenant("acme"),
        &MFAKey::new(UserId::new("ann".to_string()), deleted.clone()),
    )
    .await
    .unwrap();

    assert!(!has_secret(&repo, "acme", MfaTotp, &deleted).await);
    assert!(has_secret(&repo, "acme", MfaTotp, &kept).await);
    assert!(has_secret(&repo, "acme", IdpClientSecret, &deleted).await);
    assert!(has_secret(&repo, "globex", MfaTotp, &deleted).await);
    Ok(())
}

/// No code deletes these credentials: the database removes them with the
/// user, and their secrets have to go too.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn deleting_a_user_deletes_the_secrets_of_their_credentials(
    pool: PgPool,
) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann", "bob"]).await?;
    let repo = PGConnection::pool(pool.clone());
    let of_ann = [
        create_credential(&repo, "acme", "ann").await.id.unwrap(),
        create_credential(&repo, "acme", "ann").await.id.unwrap(),
    ];
    let of_bob = create_credential(&repo, "acme", "bob").await.id.unwrap();

    sqlx::query("DELETE FROM users WHERE tenant = 'acme' AND id = 'ann'")
        .execute(&pool)
        .await?;

    for id in &of_ann {
        assert!(!has_secret(&repo, "acme", MfaTotp, id).await);
    }
    assert!(has_secret(&repo, "acme", MfaTotp, &of_bob).await);
    Ok(())
}

/// A tenant's users, credentials, secrets and keys are all removed with it,
/// and the trigger does not get in the way of that.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn deleting_a_tenant_deletes_credentials_and_secrets(pool: PgPool) -> sqlx::Result<()> {
    create_tenant(&pool, "acme", &["ann"]).await?;
    create_tenant(&pool, "globex", &["ann"]).await?;
    let repo = PGConnection::pool(pool.clone());
    create_credential(&repo, "acme", "ann").await;
    create_credential_with_own_secret(&pool, "acme", "ann", b"old-ciphertext").await?;
    let of_globex = create_credential(&repo, "globex", "ann").await.id.unwrap();
    assert_eq!(row_counts(&pool).await?, (3, 2, 2));

    sqlx::query("DELETE FROM tenants WHERE id = 'acme'")
        .execute(&pool)
        .await?;

    assert_eq!(row_counts(&pool).await?, (1, 1, 1));
    assert!(has_secret(&repo, "globex", MfaTotp, &of_globex).await);
    Ok(())
}
