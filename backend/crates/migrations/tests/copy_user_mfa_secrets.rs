//! The repository's migrations `20261127130000_copy_user_mfa_secrets`,
//! `20261202120000_copy_user_mfa_secrets_again` and
//! `20261202130000_drop_user_mfa_secret_columns`, run as `admin migrate repo`
//! runs them: the steps of the first two copy the MFA secrets held in the
//! credentials' own rows to the secret store, and the third drops the columns
//! that held them.
//!
//! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops a database
//! per test).

use std::{future::Future, pin::Pin, sync::Arc};

use haste_encryption::{Encryptor as _, Secret, SecretsProvider, encryption::aes::AesGcmEncryptor};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_migrations::repository::{Context, migrate, migrator};
use haste_repository::{pg::PGConnection, tenant_secret::TenantSecretKind::MfaTotp};
use haste_server::{
    config::{LocalKeyConfig, PlatformKey, SecurityConfig, ServerConfig},
    services,
    tenant_secrets::TenantSecrets,
};
use sqlx::PgPool;

/// The local key `security.platform_key` names: the key that encrypted MFA secrets
/// in the credentials' rows, and that wraps the tenant keys now.
const PLATFORM_KEY: &str = "PLATFORM_KEY";

/// Keys by name, in memory.
struct StaticSecrets;

impl SecretsProvider for StaticSecrets {
    fn get_secret<'a>(
        &'a self,
        name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, OperationOutcomeError>> + Send + 'a>> {
        Box::pin(async move {
            match name {
                "PLATFORM_KEY" => Ok(Secret::new(vec![1u8; 32])),
                "OTHER_PLATFORM_KEY" => Ok(Secret::new(vec![2u8; 32])),
                other => {
                    Err(haste_encryption::EncryptionError::SecretNotFound(other.to_string()).into())
                }
            }
        })
    }
}

/// What `admin migrate repo` gives the steps, with `security.platform_key`
/// set to the local key `platform_key` and the keys read from
/// [`StaticSecrets`].
fn context(pool: &PgPool, platform_key: Option<&str>) -> Context {
    let config = Arc::new(ServerConfig {
        security: SecurityConfig {
            platform_key: platform_key.map(|name| {
                PlatformKey::Local(LocalKeyConfig {
                    name: name.to_string(),
                })
            }),
            ..SecurityConfig::default()
        },
        ..ServerConfig::default()
    });
    let secret_provider: Arc<dyn SecretsProvider + Send + Sync> = Arc::new(StaticSecrets);
    Context {
        tenant_keys: services::tenant_keys(
            &config,
            &secret_provider,
            Arc::new(PGConnection::pool(pool.clone())),
        ),
        secret_provider,
        config,
    }
}

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

fn version_of(description: &str) -> i64 {
    migrator()
        .iter()
        .find(|migration| migration.description == description)
        .expect("the repository has the migration")
        .version
}

/// The version of the migration whose step copies the secrets.
fn copy() -> i64 {
    version_of("copy user mfa secrets")
}

/// The version of the migration whose step copies them a second time.
fn copy_again() -> i64 {
    version_of("copy user mfa secrets again")
}

/// The version of the migration that drops the columns the secrets were in.
fn drop_columns() -> i64 {
    version_of("drop user mfa secret columns")
}

/// Whether credentials still have the columns their secrets were in.
async fn has_secret_columns(pool: &PgPool) -> bool {
    let columns: i64 = sqlx::query_scalar(
        r"
            SELECT count(*) FROM information_schema.columns
            WHERE table_name = 'user_mfa_credential'
                AND column_name IN ('secret_ciphertext', 'secret_nonce', 'key_id')
        ",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(columns == 0 || columns == 3, "{columns} of the columns");
    columns == 3
}

/// Migrates a new database up to the copy, which is left to run: the database
/// of a server from before the secret store. Adds the tenants `acme` and
/// `globex`, each with a user `ann`.
async fn migrate_to_before_the_copy(pool: &PgPool) {
    migrate_to_before(pool, copy()).await;
}

/// Migrates a new database up to the migration `version`, which is left to
/// run. Adds the tenants `acme` and `globex`, each with a user `ann`.
async fn migrate_to_before(pool: &PgPool, version: i64) {
    migrator().run_to(version - 1, pool).await.unwrap();
    sqlx::query("INSERT INTO tenants (id) VALUES ('acme'), ('globex')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO users (tenant, id, email, role) VALUES ('acme', 'ann', 'ann@example.com', 'member'), ('globex', 'ann', 'ann@example.com', 'member')",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Creates a credential of `ann` as the server did before the secret store:
/// `secret` is in the credential's own row, encrypted with the key `key`
/// names. Answers the credential's id.
async fn create_credential_with_own_secret(
    pool: &PgPool,
    tenant_id: &str,
    secret: &[u8],
    key: &str,
) -> String {
    let key = StaticSecrets.get_secret(key).await.unwrap();
    let encrypted = AesGcmEncryptor::new(key.expose_bytes())
        .unwrap()
        .encrypt(secret)
        .unwrap();
    sqlx::query_scalar(
        r"
            INSERT INTO user_mfa_credential (tenant, user_id, credential_type, secret_ciphertext, secret_nonce, key_id)
            VALUES ($1, 'ann', 'totp', $2, $3, $4)
            RETURNING id::TEXT
        ",
    )
    .bind(tenant_id)
    .bind(encrypted.ciphertext)
    .bind(encrypted.nonce)
    .bind(PLATFORM_KEY)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The secret the store holds for the credential, as the server reads it.
async fn stored_secret(pool: &PgPool, tenant_id: &str, id: &str) -> Option<Vec<u8>> {
    let context = context(pool, Some(PLATFORM_KEY));
    let repo = PGConnection::pool(pool.clone());
    TenantSecrets::new(&context.tenant_keys, &repo)
        .get(&tenant(tenant_id), MfaTotp, id, None)
        .await
        .unwrap()
        .map(|secret| secret.expose_bytes().to_vec())
}

async fn is_applied(pool: &PgPool, version: i64) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version = $1)")
        .bind(version)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tenant_secret")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The step copies each secret, under its tenant's key, and what it stores
/// is what the server reads. With every secret in the store, the columns that
/// held them are dropped.
#[sqlx::test(migrations = false)]
async fn the_secrets_are_copied_and_their_columns_dropped(pool: PgPool) {
    migrate_to_before_the_copy(&pool).await;
    let mut before = Vec::new();
    for (tenant_id, secret) in [
        ("acme", &b"acme-one"[..]),
        ("acme", b"acme-two"),
        ("globex", b"globex-one"),
    ] {
        let id = create_credential_with_own_secret(&pool, tenant_id, secret, PLATFORM_KEY).await;
        before.push((tenant_id, id, secret));
    }

    migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap();

    for version in [copy(), copy_again(), drop_columns()] {
        assert!(is_applied(&pool, version).await);
    }
    for (tenant_id, id, secret) in &before {
        assert_eq!(
            stored_secret(&pool, tenant_id, id).await.as_deref(),
            Some(*secret)
        );
    }
    assert_eq!(stored_count(&pool).await, 3);
    assert!(!has_secret_columns(&pool).await);
    let keys: Vec<(String, i32)> =
        sqlx::query_as("SELECT tenant, version FROM tenant_key ORDER BY tenant")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(keys, [("acme".to_string(), 1), ("globex".to_string(), 1)]);

    // Nothing is left to run, and the credentials are as they were.
    migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap();
    let credentials: i64 = sqlx::query_scalar("SELECT count(*) FROM user_mfa_credential")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(credentials, 3);
    assert_eq!(stored_count(&pool).await, 3);
}

/// A secret that the local platform key does not decrypt, as when
/// that key was replaced at some time, is left in its row, and the others are
/// copied. The columns are not dropped while it is only there: that would be
/// the end of it. Once its credential is deleted, they are.
#[sqlx::test(migrations = false)]
async fn a_secret_the_key_does_not_decrypt_keeps_the_columns(pool: PgPool) {
    migrate_to_before_the_copy(&pool).await;
    let readable =
        create_credential_with_own_secret(&pool, "acme", b"old-secret", PLATFORM_KEY).await;
    let unreadable =
        create_credential_with_own_secret(&pool, "acme", b"lost-secret", "OTHER_PLATFORM_KEY")
            .await;

    let error = migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap_err();

    assert!(error.to_string().contains("1 MFA credential(s)"), "{error}");
    assert!(is_applied(&pool, copy()).await);
    assert!(is_applied(&pool, copy_again()).await);
    assert!(!is_applied(&pool, drop_columns()).await);
    assert!(has_secret_columns(&pool).await);
    assert_eq!(
        stored_secret(&pool, "acme", &readable).await.as_deref(),
        Some(&b"old-secret"[..])
    );
    assert_eq!(stored_secret(&pool, "acme", &unreadable).await, None);
    assert_eq!(stored_count(&pool).await, 1);

    sqlx::query("DELETE FROM user_mfa_credential WHERE id = $1::uuid")
        .bind(&unreadable)
        .execute(&pool)
        .await
        .unwrap();
    migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap();

    assert!(is_applied(&pool, drop_columns()).await);
    assert!(!has_secret_columns(&pool).await);
    assert_eq!(
        stored_secret(&pool, "acme", &readable).await.as_deref(),
        Some(&b"old-secret"[..])
    );
}

/// A secret put in a row after the copies, by a server that should no longer
/// run, also keeps the columns: nothing has copied it.
#[sqlx::test(migrations = false)]
async fn a_secret_put_in_a_row_after_the_copies_keeps_the_columns(pool: PgPool) {
    migrate_to_before(&pool, drop_columns()).await;
    let in_the_store =
        create_credential_with_own_secret(&pool, "acme", b"copied", PLATFORM_KEY).await;
    let context = context(&pool, Some(PLATFORM_KEY));
    let repo = PGConnection::pool(pool.clone());
    TenantSecrets::new(&context.tenant_keys, &repo)
        .put(&tenant("acme"), MfaTotp, &in_the_store, b"copied", None)
        .await
        .unwrap();
    create_credential_with_own_secret(&pool, "acme", b"late", PLATFORM_KEY).await;
    create_credential_with_own_secret(&pool, "globex", b"late", PLATFORM_KEY).await;

    let error = migrate(&pool, &context).await.unwrap_err();

    assert!(error.to_string().contains("2 MFA credential(s)"), "{error}");
    assert!(!is_applied(&pool, drop_columns()).await);
    assert!(has_secret_columns(&pool).await);
    assert_eq!(stored_count(&pool).await, 1);
}

/// Without the key, the step fails: nothing is stored and the migration is
/// left to run. Once the key is there, it runs and copies.
#[sqlx::test(migrations = false)]
async fn without_the_key_the_migration_is_left_to_run_again(pool: PgPool) {
    migrate_to_before_the_copy(&pool).await;
    let id = create_credential_with_own_secret(&pool, "acme", b"old-secret", PLATFORM_KEY).await;

    let error = migrate(&pool, &context(&pool, None)).await.unwrap_err();

    assert!(
        error.to_string().contains("security.platform_key"),
        "{error}"
    );
    assert!(!is_applied(&pool, copy()).await);
    assert_eq!(stored_count(&pool).await, 0);

    migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap();

    assert!(is_applied(&pool, copy()).await);
    assert_eq!(
        stored_secret(&pool, "acme", &id).await.as_deref(),
        Some(&b"old-secret"[..])
    );
}

/// A credential that is being deleted as the copy starts is not copied: the
/// copy waits for the delete, which would otherwise find no secret to delete
/// and leave the copied one behind.
#[sqlx::test(migrations = false)]
async fn a_credential_deleted_as_the_copy_starts_leaves_no_secret(pool: PgPool) {
    migrate_to_before_the_copy(&pool).await;
    let deleted = create_credential_with_own_secret(&pool, "acme", b"deleted", PLATFORM_KEY).await;
    let kept = create_credential_with_own_secret(&pool, "acme", b"kept", PLATFORM_KEY).await;
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM user_mfa_credential WHERE id = $1::uuid")
        .bind(&deleted)
        .execute(&mut *deleting)
        .await
        .unwrap();

    let context = context(&pool, Some(PLATFORM_KEY));
    let (migrated, ()) = tokio::join!(migrate(&pool, &context), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        deleting.commit().await.unwrap();
    });

    migrated.unwrap();
    assert_eq!(stored_secret(&pool, "acme", &deleted).await, None);
    assert_eq!(
        stored_secret(&pool, "acme", &kept).await.as_deref(),
        Some(&b"kept"[..])
    );
    assert_eq!(stored_count(&pool).await, 1);
}

/// A server from before the secret store went on putting secrets in rows
/// after the first copy. The second copy takes those to the store, and leaves
/// alone what the first copied.
#[sqlx::test(migrations = false)]
async fn the_second_copy_copies_what_a_row_was_given_since_the_first(pool: PgPool) {
    migrate_to_before(&pool, copy_again()).await;
    let copied_before =
        create_credential_with_own_secret(&pool, "acme", b"in-the-row", PLATFORM_KEY).await;
    let context = context(&pool, Some(PLATFORM_KEY));
    let repo = PGConnection::pool(pool.clone());
    TenantSecrets::new(&context.tenant_keys, &repo)
        .put(
            &tenant("acme"),
            MfaTotp,
            &copied_before,
            b"in-the-store",
            None,
        )
        .await
        .unwrap();
    let since = [
        (
            "acme",
            create_credential_with_own_secret(&pool, "acme", b"acme-late", PLATFORM_KEY).await,
            &b"acme-late"[..],
        ),
        (
            "globex",
            create_credential_with_own_secret(&pool, "globex", b"globex-late", PLATFORM_KEY).await,
            b"globex-late",
        ),
    ];

    migrate(&pool, &context).await.unwrap();

    assert!(is_applied(&pool, copy_again()).await);
    for (tenant_id, id, secret) in &since {
        assert_eq!(
            stored_secret(&pool, tenant_id, id).await.as_deref(),
            Some(*secret)
        );
    }
    assert_eq!(
        stored_secret(&pool, "acme", &copied_before)
            .await
            .as_deref(),
        Some(&b"in-the-store"[..])
    );
    assert_eq!(stored_count(&pool).await, 3);
}

/// The second copy needs the key as the first does: without it, it is left
/// to run.
#[sqlx::test(migrations = false)]
async fn without_the_key_the_second_copy_is_left_to_run_again(pool: PgPool) {
    migrate_to_before(&pool, copy_again()).await;
    let id = create_credential_with_own_secret(&pool, "acme", b"late-secret", PLATFORM_KEY).await;

    let error = migrate(&pool, &context(&pool, None)).await.unwrap_err();

    assert!(
        error.to_string().contains("security.platform_key"),
        "{error}"
    );
    assert!(!is_applied(&pool, copy_again()).await);
    assert_eq!(stored_count(&pool).await, 0);

    migrate(&pool, &context(&pool, Some(PLATFORM_KEY)))
        .await
        .unwrap();

    assert!(is_applied(&pool, copy_again()).await);
    assert_eq!(
        stored_secret(&pool, "acme", &id).await.as_deref(),
        Some(&b"late-secret"[..])
    );
}

/// A new database has nothing to copy: all of the repository's migrations
/// run, once, without the key. The context is the one `admin migrate repo`
/// builds, for a configuration that sets no `security.platform_key`.
#[sqlx::test(migrations = false)]
async fn a_new_database_migrates_without_the_key(pool: PgPool) {
    let context = Context::new(Arc::new(ServerConfig::default()), &pool).unwrap();
    migrate(&pool, &context).await.unwrap();
    migrate(&pool, &context).await.unwrap();

    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    let all: Vec<i64> = migrator()
        .iter()
        .map(|migration| migration.version)
        .collect();
    assert_eq!(applied, all);
}
