//! Integration tests for `TenantKeyRotation`: what a rotation of a tenant's
//! key reads and writes in `tenant_key` and `tenant_secret`.
//!
//! Requires a reachable Postgres instance with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops an
//! ephemeral database per test).

use haste_jwt::TenantId;
use haste_repository::{
    fhir::FHIRRepository,
    pg::PGConnection,
    tenant_key::TenantKeyProvider,
    tenant_key_rotation::{TenantKeyRotation, TenantKeyState},
    tenant_secret::{TenantSecret, TenantSecretKind, TenantSecretProvider},
};
use sqlx::{PgPool, types::time::OffsetDateTime};
use std::time::Duration;

use TenantSecretKind::{IdpClientSecret, MfaTotp};

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

fn encrypted(key_version: i32, ciphertext: &[u8]) -> TenantSecret {
    TenantSecret {
        key_version,
        nonce: vec![7; 12],
        ciphertext: ciphertext.to_vec(),
    }
}

/// A repository on a database with the tenants `acme` and `globex`, `acme`
/// with a first key.
async fn repository(pool: &PgPool) -> PGConnection {
    sqlx::query("INSERT INTO tenants (id) VALUES ('acme'), ('globex')")
        .execute(pool)
        .await
        .unwrap();
    let repo = PGConnection::pool(pool.clone());
    repo.create_first_tenant_key(&tenant("acme"), b"first", "platform")
        .await
        .unwrap();
    repo
}

async fn set_at(pool: &PgPool, owner: &str) -> OffsetDateTime {
    sqlx::query_scalar("SELECT set_at FROM tenant_secret WHERE tenant = 'acme' AND owner = $1")
        .bind(owner)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_rotation_retires_the_active_key_and_stores_the_next_version(pool: PgPool) {
    let repo = repository(&pool).await;

    let second = repo
        .rotate_tenant_key(&tenant("acme"), b"second", "platform")
        .await
        .unwrap()
        .expect("a new key");
    assert_eq!(
        (second.version, second.wrapped_key.as_slice()),
        (2, b"second".as_slice())
    );
    assert_eq!(
        repo.active_tenant_key(&tenant("acme")).await.unwrap(),
        Some(second)
    );
    // The retired key still reads what it encrypted.
    assert_eq!(
        repo.tenant_key(&tenant("acme"), 1)
            .await
            .unwrap()
            .map(|key| key.wrapped_key),
        Some(b"first".to_vec())
    );

    let status = repo.tenant_key_status(Some(&tenant("acme"))).await.unwrap();
    assert_eq!(
        status
            .iter()
            .map(|key| (key.version, key.state, key.retired_at.is_some()))
            .collect::<Vec<_>>(),
        [
            (1, TenantKeyState::Retired, true),
            (2, TenantKeyState::Active, false)
        ]
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_tenant_without_a_key_is_given_none(pool: PgPool) {
    let repo = repository(&pool).await;

    assert_eq!(
        repo.rotate_tenant_key(&tenant("globex"), b"key", "platform")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        repo.tenant_key_status(Some(&tenant("globex")))
            .await
            .unwrap(),
        []
    );
}

/// Each rotation replaces the key the one before it made active: the versions
/// have no gap and one is active.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn rotations_at_once_follow_one_another(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");

    let rotations = (0..8u8).map(|caller| {
        let (repo, acme) = (repo.clone(), acme.clone());
        tokio::spawn(async move {
            repo.rotate_tenant_key(&acme, &[caller], "platform")
                .await
                .unwrap()
                .expect("a new key")
                .version
        })
    });
    let mut versions = Vec::new();
    for rotation in rotations.collect::<Vec<_>>() {
        versions.push(rotation.await.unwrap());
    }
    versions.sort_unstable();
    assert_eq!(versions, (2..=9).collect::<Vec<_>>());

    let status = repo.tenant_key_status(None).await.unwrap();
    assert_eq!(
        status
            .iter()
            .filter(|key| key.state == TenantKeyState::Active)
            .map(|key| key.version)
            .collect::<Vec<_>>(),
        [9]
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_transaction_does_not_rotate(pool: PgPool) {
    let repo = repository(&pool).await;
    let tx = repo.transaction(true).await.unwrap();

    assert!(
        tx.rotate_tenant_key(&tenant("acme"), b"second", "platform")
            .await
            .is_err()
    );
    tx.rollback().await.unwrap();
    assert_eq!(
        repo.active_tenant_key(&tenant("acme"))
            .await
            .unwrap()
            .map(|key| key.version),
        Some(1)
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_status_counts_the_secrets_under_each_version(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    repo.create_first_tenant_key(&tenant("globex"), b"theirs", "other-platform")
        .await
        .unwrap();
    for owner in ["a", "b"] {
        repo.put_tenant_secret(&acme, MfaTotp, owner, &encrypted(1, b"old"), None)
            .await
            .unwrap();
    }
    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();
    repo.put_tenant_secret(&acme, IdpClientSecret, "idp", &encrypted(2, b"new"), None)
        .await
        .unwrap();

    let counts = |status: Vec<haste_repository::tenant_key_rotation::TenantKeyStatus>| {
        status
            .into_iter()
            .map(|key| (key.tenant, key.version, key.wrapped_by, key.secrets))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        counts(repo.tenant_key_status(None).await.unwrap()),
        [
            ("acme".to_string(), 1, "platform".to_string(), 2),
            ("acme".to_string(), 2, "platform".to_string(), 1),
            ("globex".to_string(), 1, "other-platform".to_string(), 0),
        ]
    );
    assert_eq!(
        counts(repo.tenant_key_status(Some(&acme)).await.unwrap()).len(),
        2
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_last_retirement_is_recent_after_a_rotation(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    assert_eq!(repo.since_last_retirement(None).await.unwrap(), None);

    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();

    for scope in [None, Some(&acme)] {
        let since = repo.since_last_retirement(scope).await.unwrap();
        assert!(since.is_some_and(|since| since < Duration::from_secs(60)));
    }
    assert_eq!(
        repo.since_last_retirement(Some(&tenant("globex")))
            .await
            .unwrap(),
        None
    );

    sqlx::query("UPDATE tenant_key SET retired_at = now() - interval '1 hour' WHERE version = 1")
        .execute(&pool)
        .await
        .unwrap();
    let since = repo.since_last_retirement(Some(&acme)).await.unwrap();
    assert!(since.is_some_and(|since| since >= Duration::from_secs(3600)));
}

/// The secrets a rotation has left to move: every one of the tenant not
/// under the active version, in pages by kind and owner.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_secrets_not_under_the_active_key_are_read_in_pages(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    repo.create_first_tenant_key(&tenant("globex"), b"theirs", "platform")
        .await
        .unwrap();
    repo.put_tenant_secret(&tenant("globex"), MfaTotp, "a", &encrypted(1, b"x"), None)
        .await
        .unwrap();
    for (kind, owner) in [(MfaTotp, "b"), (MfaTotp, "a"), (IdpClientSecret, "z")] {
        repo.put_tenant_secret(&acme, kind, owner, &encrypted(1, owner.as_bytes()), None)
            .await
            .unwrap();
    }
    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();
    repo.put_tenant_secret(&acme, MfaTotp, "new", &encrypted(2, b"new"), None)
        .await
        .unwrap();

    let found = |page: Vec<haste_repository::tenant_key_rotation::OwnedTenantSecret>| {
        page.into_iter()
            .map(|held| (held.kind, held.owner, held.stored.ciphertext))
            .collect::<Vec<_>>()
    };
    let first = found(
        repo.tenant_secrets_under_retired_keys(&acme, 2, None, 2)
            .await
            .unwrap(),
    );
    assert_eq!(
        first,
        [
            (
                "idp_client_secret".to_string(),
                "z".to_string(),
                b"z".to_vec()
            ),
            ("mfa_totp".to_string(), "a".to_string(), b"a".to_vec()),
        ]
    );
    let rest = found(
        repo.tenant_secrets_under_retired_keys(&acme, 2, Some(("mfa_totp", "a")), 2)
            .await
            .unwrap(),
    );
    assert_eq!(
        rest,
        [("mfa_totp".to_string(), "b".to_string(), b"b".to_vec())]
    );
    assert_eq!(
        repo.tenant_secrets_under_retired_keys(&acme, 2, Some(("mfa_totp", "b")), 2)
            .await
            .unwrap(),
        []
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_secret_is_stored_again_under_another_key_and_keeps_its_time(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    let (old, new) = (encrypted(1, b"old"), encrypted(2, b"new"));
    repo.put_tenant_secret(&acme, MfaTotp, "a", &old, None)
        .await
        .unwrap();
    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();
    let set = set_at(&pool, "a").await;

    assert!(
        repo.reencrypt_tenant_secret(&acme, "mfa_totp", "a", &old, &new)
            .await
            .unwrap()
    );
    assert_eq!(
        repo.tenant_secret(&acme, MfaTotp, "a", None).await.unwrap(),
        Some(new)
    );
    assert_eq!(set_at(&pool, "a").await, set);
}

/// A secret replaced or removed while the rotation held the old one is left
/// as it is.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_secret_replaced_meanwhile_is_not_overwritten(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    let (old, new) = (encrypted(1, b"old"), encrypted(2, b"new"));
    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();

    for replacement in [
        encrypted(1, b"replaced"),
        encrypted(2, b"replaced"),
        TenantSecret {
            nonce: vec![8; 12],
            ..old.clone()
        },
    ] {
        repo.put_tenant_secret(&acme, MfaTotp, "a", &old, None)
            .await
            .unwrap();
        repo.put_tenant_secret(&acme, MfaTotp, "a", &replacement, None)
            .await
            .unwrap();
        assert!(
            !repo
                .reencrypt_tenant_secret(&acme, "mfa_totp", "a", &old, &new)
                .await
                .unwrap()
        );
        assert_eq!(
            repo.tenant_secret(&acme, MfaTotp, "a", None).await.unwrap(),
            Some(replacement)
        );
    }

    repo.delete_tenant_secret(&acme, MfaTotp, "a")
        .await
        .unwrap();
    assert!(
        !repo
            .reencrypt_tenant_secret(&acme, "mfa_totp", "a", &old, &new)
            .await
            .unwrap()
    );
    // Another owner's, or another kind's, with the same bytes is not it.
    repo.put_tenant_secret(&acme, MfaTotp, "b", &old, None)
        .await
        .unwrap();
    for (kind, owner) in [("mfa_totp", "a"), ("idp_client_secret", "b")] {
        assert!(
            !repo
                .reencrypt_tenant_secret(&acme, kind, owner, &old, &new)
                .await
                .unwrap()
        );
    }
}

async fn wrapped_at(pool: &PgPool, tenant: &str, version: i32) -> (OffsetDateTime, OffsetDateTime) {
    sqlx::query_as(
        "SELECT wrapped_at, created_at FROM tenant_key WHERE tenant = $1 AND version = $2",
    )
    .bind(tenant)
    .bind(version)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// What a change of the platform key has left to wrap again: every key
/// version another platform key wraps, retired ones too, in pages by tenant
/// and version.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn the_keys_another_platform_key_wraps_are_read_in_pages(pool: PgPool) {
    let repo = repository(&pool).await;
    let (acme, globex) = (tenant("acme"), tenant("globex"));
    repo.rotate_tenant_key(&acme, b"second", "platform")
        .await
        .unwrap();
    repo.rotate_tenant_key(&acme, b"third", "new-platform")
        .await
        .unwrap();
    repo.create_first_tenant_key(&globex, b"theirs", "platform")
        .await
        .unwrap();

    let found = |page: Vec<haste_repository::tenant_key_rotation::OwnedTenantKey>| {
        page.into_iter()
            .map(|held| (held.tenant, held.key.version, held.key.wrapped_key))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found(
            repo.tenant_keys_not_wrapped_by("new-platform", None, 2)
                .await
                .unwrap()
        ),
        [
            ("acme".to_string(), 1, b"first".to_vec()),
            ("acme".to_string(), 2, b"second".to_vec()),
        ]
    );
    assert_eq!(
        found(
            repo.tenant_keys_not_wrapped_by("new-platform", Some(("acme", 2)), 2)
                .await
                .unwrap()
        ),
        [("globex".to_string(), 1, b"theirs".to_vec())]
    );
    assert_eq!(
        repo.tenant_keys_not_wrapped_by("new-platform", Some(("globex", 1)), 2)
            .await
            .unwrap(),
        []
    );
}

#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_key_is_stored_wrapped_by_another_platform_key(pool: PgPool) {
    let repo = repository(&pool).await;
    let acme = tenant("acme");
    let first = repo.active_tenant_key(&acme).await.unwrap().unwrap();
    let (wrapped, created) = wrapped_at(&pool, "acme", 1).await;
    assert_eq!(wrapped, created);

    assert!(
        repo.rewrap_tenant_key(&acme, &first, b"rewrapped", "new-platform")
            .await
            .unwrap()
    );

    let stored = repo.active_tenant_key(&acme).await.unwrap().unwrap();
    assert_eq!(
        (
            stored.version,
            stored.wrapped_key.as_slice(),
            stored.wrapped_by.as_str()
        ),
        (1, b"rewrapped".as_slice(), "new-platform")
    );
    let (wrapped, created_after) = wrapped_at(&pool, "acme", 1).await;
    assert!(wrapped > created);
    assert_eq!(created_after, created);

    // The key it replaced is no longer what is stored: a second caller with
    // the same key, or one for another tenant or version, stores nothing.
    assert!(
        !repo
            .rewrap_tenant_key(&acme, &first, b"again", "new-platform")
            .await
            .unwrap()
    );
    assert!(
        !repo
            .rewrap_tenant_key(&tenant("globex"), &stored, b"again", "platform")
            .await
            .unwrap()
    );
    assert_eq!(repo.active_tenant_key(&acme).await.unwrap(), Some(stored));
}
