//! Rotation of a tenant's key: a new key version, and the tenant's secrets
//! moved to it.
//!
//! [`TenantKeys::rotate`] makes a new version the active one. From then on
//! the retired version only decrypts. [`move_secrets`] then encrypts again,
//! under the active version, every secret still under another.
//!
//! A server keeps a tenant's unwrapped key in memory for
//! [`UNWRAPPED_KEY_LIFETIME`], so for that long after a rotation it stores
//! secrets under the retired version. [`SETTLED_AFTER`] a rotation, moving
//! the secrets once more leaves none behind.
//!
//! A retired version is never removed here: it reads the backups taken
//! before the rotation.

use crate::{
    tenant_keys::{TenantKeys, UNWRAPPED_KEY_LIFETIME},
    tenant_secrets,
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::TenantId;
use haste_repository::{
    tenant_key::TenantKeyProvider,
    tenant_key_rotation::{OwnedTenantSecret, TenantKeyRotation, TenantKeyState, TenantKeyStatus},
    tenant_secret::TenantSecretKind,
};
use sqlx::types::time::OffsetDateTime;
use std::time::Duration;
use tower_sessions::cookie::time::format_description::well_known::Rfc3339;

/// How long after a rotation a running server can still store a secret under
/// the retired key: the lifetime of its unwrapped key, and the time a request
/// that encrypted just before takes to store what it encrypted.
pub const SETTLED_AFTER: Duration = UNWRAPPED_KEY_LIFETIME.saturating_add(Duration::from_secs(30));

/// The secrets read at a time.
const BATCH: i64 = 500;

#[derive(OperationOutcomeError, Debug)]
pub enum RotationError {
    #[fatal(
        code = "exception",
        diagnostic = "A stored secret is of the kind '{arg0}', which this server does not know."
    )]
    UnknownKind(String),
    #[fatal(
        code = "exception",
        diagnostic = "The secret was encrypted again under the key version it was under."
    )]
    SameKeyVersion,
    #[fatal(
        code = "exception",
        diagnostic = "The secret did not read back from its new key version as it was."
    )]
    ReadBackDiffers,
}

/// Which tenants a rotation gives a new key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewKey {
    /// Every tenant.
    Always,
    /// A tenant whose active key is at least this old.
    OlderThan(Duration),
    /// None: only the secrets still under a retired key are moved.
    Never,
}

/// What one pass over a tenant's secrets did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// Secrets now under the active key.
    pub moved: u64,
    /// Secrets that could not be moved. Each is logged, and stays readable
    /// under the key version it was under.
    pub failed: u64,
}

/// What [`rotate`] did for a tenant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rotated {
    /// The version made active, when the tenant was given a new key.
    pub new_version: Option<i32>,
    pub moved: Moved,
}

/// Encrypts `held` again under the active key of `tenant` and stores that in
/// its place. `false` when the stored secret was replaced meanwhile: the new
/// one is left as it is.
async fn move_secret<Store>(
    tenant_keys: &TenantKeys<Store>,
    store: &Store,
    tenant: &TenantId,
    held: &OwnedTenantSecret,
) -> Result<bool, OperationOutcomeError>
where
    Store: TenantKeyProvider + TenantKeyRotation + Send + Sync + 'static,
{
    let kind = TenantSecretKind::parse(&held.kind)
        .ok_or_else(|| RotationError::UnknownKind(held.kind.clone()))?;

    let secret =
        tenant_secrets::decrypt(tenant_keys, tenant, kind, &held.owner, held.stored.clone())
            .await?;
    let moved = tenant_secrets::encrypt(
        tenant_keys,
        tenant,
        kind,
        &held.owner,
        secret.expose_bytes(),
    )
    .await?;
    if moved.key_version == held.stored.key_version {
        return Err(RotationError::SameKeyVersion.into());
    }

    // Read back, with its own label, before it replaces what is stored.
    let read_back =
        tenant_secrets::decrypt(tenant_keys, tenant, kind, &held.owner, moved.clone()).await?;
    if read_back.expose_bytes() != secret.expose_bytes() {
        return Err(RotationError::ReadBackDiffers.into());
    }

    store
        .reencrypt_tenant_secret(tenant, &held.kind, &held.owner, &held.stored, &moved)
        .await
}

/// Moves every secret of `tenant` that is not under its active key to it.
/// The time a secret was set stays, and a secret replaced while this runs is
/// left as it was replaced.
///
/// One secret that cannot be moved does not stop the others.
///
/// # Errors
///
/// Fails when the tenant's keys or secrets cannot be read.
pub async fn move_secrets<Store>(
    tenant_keys: &TenantKeys<Store>,
    store: &Store,
    tenant: &TenantId,
) -> Result<Moved, OperationOutcomeError>
where
    Store: TenantKeyProvider + TenantKeyRotation + Send + Sync + 'static,
{
    let Some(active) = store.active_tenant_key(tenant).await? else {
        return Ok(Moved::default());
    };

    let mut result = Moved::default();
    let mut after_kind_and_owner: Option<(String, String)> = None;
    loop {
        let batch = store
            .tenant_secrets_under_retired_keys(
                tenant,
                active.version,
                after_kind_and_owner
                    .as_ref()
                    .map(|(kind, owner)| (kind.as_str(), owner.as_str())),
                BATCH,
            )
            .await?;

        for held in &batch {
            match move_secret(tenant_keys, store, tenant, held).await {
                Ok(true) => result.moved += 1,
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(
                        tenant = %tenant,
                        kind = %held.kind,
                        owner = %held.owner,
                        key_version = held.stored.key_version,
                        ?error,
                        "A tenant secret could not be moved to the tenant's active key"
                    );
                    result.failed += 1;
                }
            }
        }

        match batch.into_iter().next_back() {
            Some(last) => after_kind_and_owner = Some((last.kind, last.owner)),
            None => return Ok(result),
        }
    }
}

/// Whether `new_key` gives a new key to a tenant whose active key is `active`.
fn wants_new_key(new_key: NewKey, active: &TenantKeyStatus) -> bool {
    match new_key {
        NewKey::Always => true,
        NewKey::OlderThan(age) => OffsetDateTime::now_utc() - active.created_at >= age,
        NewKey::Never => false,
    }
}

/// Rotates the key of `tenant`: gives it a new key when `new_key` says so,
/// then moves its secrets to the active key. `None` when the tenant has no
/// key.
///
/// # Errors
///
/// Fails as [`TenantKeys::rotate`] and [`move_secrets`] do.
pub async fn rotate<Store>(
    tenant_keys: &TenantKeys<Store>,
    store: &Store,
    tenant: &TenantId,
    new_key: NewKey,
) -> Result<Option<Rotated>, OperationOutcomeError>
where
    Store: TenantKeyProvider + TenantKeyRotation + Send + Sync + 'static,
{
    let status = store.tenant_key_status(Some(tenant)).await?;
    let Some(active) = status
        .iter()
        .find(|key| key.state == TenantKeyState::Active)
    else {
        return Ok(None);
    };

    let new_version = if wants_new_key(new_key, active) {
        tenant_keys.rotate(tenant).await?
    } else {
        None
    };

    Ok(Some(Rotated {
        new_version,
        moved: move_secrets(tenant_keys, store, tenant).await?,
    }))
}

/// `keys` as a table, one line per key version under a heading: what
/// `admin keys status` prints.
#[must_use]
pub fn status_table(keys: &[TenantKeyStatus]) -> String {
    let at = |at: OffsetDateTime| at.format(&Rfc3339).unwrap_or_else(|_| at.to_string());

    let heading = [
        "TENANT",
        "VERSION",
        "STATE",
        "WRAPPED BY",
        "WRAPPED",
        "CREATED",
        "RETIRED",
        "SECRETS",
    ]
    .map(str::to_string);
    let rows: Vec<[String; 8]> = std::iter::once(heading)
        .chain(keys.iter().map(|key| {
            [
                key.tenant.clone(),
                key.version.to_string(),
                key.state.as_str().to_string(),
                key.wrapped_by.clone(),
                at(key.wrapped_at),
                at(key.created_at),
                key.retired_at.map(at).unwrap_or_default(),
                key.secrets.to_string(),
            ]
        }))
        .collect();

    let widths: [usize; 8] =
        std::array::from_fn(|column| rows.iter().map(|row| row[column].len()).max().unwrap_or(0));

    rows.iter()
        .map(|row| {
            row.iter()
                .zip(widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect::<Vec<_>>()
                .join("  ")
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Against a real database. Requires a reachable Postgres instance with
/// `DATABASE_URL` set to an admin-capable connection string, as the tests of
/// `haste-repository` do.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tenant_keys::{
            Rewrapped,
            tests::{tenant, wrapper},
        },
        tenant_secrets::TenantSecrets,
    };
    use haste_repository::{
        pg::PGConnection,
        tenant_secret::TenantSecretKind::{IdpClientSecret, MfaTotp},
    };
    use sqlx::PgPool;
    use std::sync::Arc;

    const PLATFORM_KEY: &str = "PLATFORM_KEY";

    /// A server on a database with the tenants `acme` and `globex`.
    struct Server {
        pool: PgPool,
        repo: Arc<PGConnection>,
        tenant_keys: TenantKeys<PGConnection>,
    }

    impl Server {
        async fn new(pool: PgPool) -> Self {
            sqlx::query(
                "INSERT INTO tenants (id) VALUES ('acme'), ('globex') ON CONFLICT DO NOTHING",
            )
            .execute(&pool)
            .await
            .unwrap();
            Self::on(pool, PLATFORM_KEY)
        }

        /// Another server on the same database, with unwrapped keys of its
        /// own, configured with the platform key `platform_key`.
        fn on(pool: PgPool, platform_key: &str) -> Self {
            let repo = Arc::new(PGConnection::pool(pool.clone()));
            Self {
                pool,
                tenant_keys: TenantKeys::new(repo.clone(), Some(wrapper(platform_key))),
                repo,
            }
        }

        fn secrets(&self) -> TenantSecrets<'_, PGConnection, PGConnection> {
            TenantSecrets::new(&self.tenant_keys, self.repo.as_ref())
        }

        async fn put(&self, tenant_id: &str, kind: TenantSecretKind, owner: &str, secret: &str) {
            self.secrets()
                .put(&tenant(tenant_id), kind, owner, secret.as_bytes(), None)
                .await
                .unwrap();
        }

        async fn get(&self, tenant_id: &str, kind: TenantSecretKind, owner: &str) -> String {
            let secret = self
                .secrets()
                .get(&tenant(tenant_id), kind, owner, None)
                .await
                .unwrap()
                .expect("a secret");
            String::from_utf8(secret.expose_bytes().to_vec()).unwrap()
        }

        async fn rotate(&self, tenant_id: &str, new_key: NewKey) -> Option<Rotated> {
            rotate(
                &self.tenant_keys,
                self.repo.as_ref(),
                &tenant(tenant_id),
                new_key,
            )
            .await
            .unwrap()
        }

        /// The secrets of `tenant_id` under each of its key versions.
        async fn secrets_by_version(&self, tenant_id: &str) -> Vec<(i32, TenantKeyState, i64)> {
            self.repo
                .tenant_key_status(Some(&tenant(tenant_id)))
                .await
                .unwrap()
                .into_iter()
                .map(|key| (key.version, key.state, key.secrets))
                .collect()
        }

        async fn set_times(&self) -> Vec<(String, OffsetDateTime)> {
            sqlx::query_as("SELECT tenant || '/' || owner, set_at FROM tenant_secret ORDER BY 1")
                .fetch_all(&self.pool)
                .await
                .unwrap()
        }
    }

    use TenantKeyState::{Active, Retired};

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_rotation_moves_every_secret_to_the_new_key(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        server.put("acme", IdpClientSecret, "idp", "client").await;
        server.put("globex", MfaTotp, "credential", "theirs").await;
        let set = server.set_times().await;

        let rotated = server.rotate("acme", NewKey::Always).await;

        assert_eq!(
            rotated,
            Some(Rotated {
                new_version: Some(2),
                moved: Moved {
                    moved: 2,
                    failed: 0
                }
            })
        );
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 0), (2, Active, 2)]
        );
        // Another tenant's key and secrets are as they were.
        assert_eq!(server.secrets_by_version("globex").await, [(1, Active, 1)]);
        // A secret is set when it was, not when its key changed.
        assert_eq!(server.set_times().await, set);

        // A server that has unwrapped nothing yet reads them under the new
        // key, and stores under it.
        let other = Server::on(server.pool.clone(), PLATFORM_KEY);
        assert_eq!(other.get("acme", MfaTotp, "credential").await, "totp");
        assert_eq!(other.get("acme", IdpClientSecret, "idp").await, "client");
        assert_eq!(other.get("globex", MfaTotp, "credential").await, "theirs");
        other.put("acme", MfaTotp, "later", "later").await;
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 0), (2, Active, 3)]
        );
    }

    /// A server that unwrapped the key before the rotation stores under it
    /// until its copy expires. What it stores reads, and the next pass moves
    /// it.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn what_a_server_stores_under_the_retired_key_is_moved_by_the_next_pass(pool: PgPool) {
        let server = Server::new(pool).await;
        let running = Server::on(server.pool.clone(), PLATFORM_KEY);
        running.put("acme", MfaTotp, "before", "before").await;

        server.rotate("acme", NewKey::Always).await;
        running.put("acme", MfaTotp, "after", "after").await;
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 1), (2, Active, 1)]
        );
        assert_eq!(server.get("acme", MfaTotp, "after").await, "after");

        let finished = server.rotate("acme", NewKey::Never).await;

        assert_eq!(
            finished,
            Some(Rotated {
                new_version: None,
                moved: Moved {
                    moved: 1,
                    failed: 0
                }
            })
        );
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 0), (2, Active, 2)]
        );
        // The server with the retired key still reads both.
        assert_eq!(running.get("acme", MfaTotp, "before").await, "before");
        assert_eq!(running.get("acme", MfaTotp, "after").await, "after");
    }

    /// Run again after an interruption: the secrets still under any retired
    /// version go to the active one, whatever version that is by then.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn secrets_under_any_retired_version_are_moved(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "first", "first").await;
        // A rotation that stopped before it moved anything.
        server.tenant_keys.rotate(&tenant("acme")).await.unwrap();
        server.put("acme", MfaTotp, "second", "second").await;
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 1), (2, Active, 1)]
        );

        server.rotate("acme", NewKey::Always).await;

        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 0), (2, Retired, 0), (3, Active, 2)]
        );
        assert_eq!(server.get("acme", MfaTotp, "first").await, "first");
        assert_eq!(server.get("acme", MfaTotp, "second").await, "second");
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_new_key_is_given_only_as_asked(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        let day = Duration::from_secs(24 * 60 * 60);

        for kept in [NewKey::Never, NewKey::OlderThan(day)] {
            let rotated = server.rotate("acme", kept).await.unwrap();
            assert_eq!(rotated.new_version, None, "{kept:?}");
        }
        assert_eq!(server.secrets_by_version("acme").await, [(1, Active, 1)]);

        sqlx::query("UPDATE tenant_key SET created_at = now() - interval '25 hours'")
            .execute(&server.pool)
            .await
            .unwrap();
        let rotated = server.rotate("acme", NewKey::OlderThan(day)).await.unwrap();
        assert_eq!(rotated.new_version, Some(2));
        // The new key is not a day old.
        let rotated = server.rotate("acme", NewKey::OlderThan(day)).await.unwrap();
        assert_eq!(rotated.new_version, None);

        // A tenant without a key has nothing to rotate, and is given none.
        assert_eq!(server.rotate("globex", NewKey::Always).await, None);
        assert_eq!(server.secrets_by_version("globex").await, []);
    }

    /// A secret that does not decrypt stays where it is, readable or not as
    /// before, and the others are moved.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_secret_that_cannot_be_moved_does_not_stop_the_others(pool: PgPool) {
        let server = Server::new(pool).await;
        for owner in ["a", "b", "c"] {
            server.put("acme", MfaTotp, owner, owner).await;
        }
        // Stored for another owner: its label is not this row's.
        sqlx::query(
            r"
                UPDATE tenant_secret broken SET ciphertext = other.ciphertext, nonce = other.nonce
                FROM tenant_secret other
                WHERE broken.owner = 'b' AND other.owner = 'a'
            ",
        )
        .execute(&server.pool)
        .await
        .unwrap();

        let rotated = server.rotate("acme", NewKey::Always).await.unwrap();

        assert_eq!(
            rotated.moved,
            Moved {
                moved: 2,
                failed: 1
            }
        );
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 1), (2, Active, 2)]
        );
        assert_eq!(server.get("acme", MfaTotp, "a").await, "a");
        assert_eq!(server.get("acme", MfaTotp, "c").await, "c");
    }

    /// The key that is replaced has to unwrap, or what it encrypted could
    /// never be moved: a server with another platform key rotates nothing.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_key_that_does_not_unwrap_is_not_replaced(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        let other_platform = Server::on(server.pool.clone(), "OTHER_PLATFORM_KEY");
        let unconfigured = Server {
            pool: server.pool.clone(),
            repo: server.repo.clone(),
            tenant_keys: TenantKeys::new(server.repo.clone(), None),
        };

        for refused in [&other_platform, &unconfigured] {
            assert!(
                rotate(
                    &refused.tenant_keys,
                    refused.repo.as_ref(),
                    &tenant("acme"),
                    NewKey::Always
                )
                .await
                .is_err()
            );
        }
        assert_eq!(server.secrets_by_version("acme").await, [(1, Active, 1)]);
        assert_eq!(server.get("acme", MfaTotp, "credential").await, "totp");
    }

    /// More secrets than one read brings.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn every_page_of_secrets_is_moved(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "seed", "seed").await;
        sqlx::query(
            r"
                INSERT INTO tenant_secret (tenant, kind, owner, ciphertext, nonce, key_version)
                SELECT tenant, kind, 'copy-' || n, ciphertext, nonce, key_version
                FROM tenant_secret, generate_series(1, 1200) n
            ",
        )
        .execute(&server.pool)
        .await
        .unwrap();

        let rotated = server.rotate("acme", NewKey::Always).await.unwrap();

        // The copies carry the seed's label, so none of them decrypts: each
        // is read, fails and is passed, and the pass ends.
        assert_eq!(
            rotated.moved,
            Moved {
                moved: 1,
                failed: 1200
            }
        );
        assert_eq!(server.get("acme", MfaTotp, "seed").await, "seed");
    }

    /// Who wraps each key version of each tenant, and whether it was wrapped
    /// after it was created.
    async fn wrapped(server: &Server) -> Vec<(String, i32, String, bool)> {
        server
            .repo
            .tenant_key_status(None)
            .await
            .unwrap()
            .into_iter()
            .map(|key| {
                (
                    key.tenant,
                    key.version,
                    key.wrapped_by,
                    key.wrapped_at > key.created_at,
                )
            })
            .collect()
    }

    /// A server whose platform key is `OTHER_PLATFORM_KEY`, which replaced
    /// `PLATFORM_KEY`.
    fn changed(server: &Server) -> Server {
        Server {
            pool: server.pool.clone(),
            repo: server.repo.clone(),
            tenant_keys: TenantKeys::new(server.repo.clone(), Some(wrapper("OTHER_PLATFORM_KEY")))
                .with_retired_wrappers(vec![wrapper(PLATFORM_KEY)]),
        }
    }

    /// The platform key is changed: every tenant key, retired ones too, goes
    /// under the new one, and every secret reads as before without the old.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_rewrap_moves_every_tenant_key_to_the_configured_platform_key(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        server.put("globex", IdpClientSecret, "idp", "client").await;
        server.tenant_keys.rotate(&tenant("acme")).await.unwrap();
        server.put("acme", MfaTotp, "later", "later").await;
        let secrets = server.set_times().await;
        let changed = changed(&server);
        // Before the keys are moved, the retired platform key unwraps them.
        assert_eq!(changed.get("acme", MfaTotp, "credential").await, "totp");

        let rewrapped = changed.tenant_keys.rewrap().await.unwrap();

        assert_eq!(
            rewrapped,
            Rewrapped {
                rewrapped: 3,
                failed: 0
            }
        );
        let other = "OTHER_PLATFORM_KEY".to_string();
        assert_eq!(
            wrapped(&server).await,
            [
                ("acme".to_string(), 1, other.clone(), true),
                ("acme".to_string(), 2, other.clone(), true),
                ("globex".to_string(), 1, other.clone(), true),
            ]
        );
        // No secret was touched.
        assert_eq!(server.set_times().await, secrets);
        assert_eq!(
            server.secrets_by_version("acme").await,
            [(1, Retired, 1), (2, Active, 1)]
        );

        // A server with the new platform key alone reads everything.
        let new_only = Server::on(server.pool.clone(), "OTHER_PLATFORM_KEY");
        assert_eq!(new_only.get("acme", MfaTotp, "credential").await, "totp");
        assert_eq!(new_only.get("acme", MfaTotp, "later").await, "later");
        assert_eq!(
            new_only.get("globex", IdpClientSecret, "idp").await,
            "client"
        );
        // One with the old platform key alone reads nothing any more.
        let old_only = Server::on(server.pool.clone(), PLATFORM_KEY);
        assert!(
            old_only
                .secrets()
                .get(&tenant("acme"), MfaTotp, "later", None)
                .await
                .is_err()
        );

        // Nothing is left to do.
        assert_eq!(
            changed.tenant_keys.rewrap().await.unwrap(),
            Rewrapped::default()
        );
    }

    /// A tenant key whose platform key is not configured stays as it is, and
    /// the others are wrapped again.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_key_whose_platform_key_is_not_configured_is_left(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        server.put("globex", MfaTotp, "credential", "theirs").await;
        sqlx::query("UPDATE tenant_key SET wrapped_by = 'GONE' WHERE tenant = 'acme'")
            .execute(&server.pool)
            .await
            .unwrap();

        let rewrapped = changed(&server).tenant_keys.rewrap().await.unwrap();

        assert_eq!(
            rewrapped,
            Rewrapped {
                rewrapped: 1,
                failed: 1
            }
        );
        assert_eq!(
            wrapped(&server).await,
            [
                ("acme".to_string(), 1, "GONE".to_string(), false),
                (
                    "globex".to_string(),
                    1,
                    "OTHER_PLATFORM_KEY".to_string(),
                    true
                ),
            ]
        );

        // Without a platform key there is nothing to wrap with.
        let unconfigured = TenantKeys::new(server.repo.clone(), None);
        assert!(unconfigured.rewrap().await.is_err());
    }

    /// A tenant key that does not unwrap (it was wrapped for another tenant)
    /// is not stored under the new platform key.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_key_that_does_not_unwrap_is_not_wrapped_again(pool: PgPool) {
        let server = Server::new(pool).await;
        server.put("acme", MfaTotp, "credential", "totp").await;
        server.put("globex", MfaTotp, "credential", "theirs").await;
        sqlx::query(
            r"
                UPDATE tenant_key broken SET wrapped_key = other.wrapped_key
                FROM tenant_key other
                WHERE broken.tenant = 'acme' AND other.tenant = 'globex'
            ",
        )
        .execute(&server.pool)
        .await
        .unwrap();

        let rewrapped = changed(&server).tenant_keys.rewrap().await.unwrap();

        assert_eq!(
            rewrapped,
            Rewrapped {
                rewrapped: 1,
                failed: 1
            }
        );
        assert_eq!(
            wrapped(&server).await,
            [
                ("acme".to_string(), 1, PLATFORM_KEY.to_string(), false),
                (
                    "globex".to_string(),
                    1,
                    "OTHER_PLATFORM_KEY".to_string(),
                    true
                ),
            ]
        );
    }

    #[test]
    fn the_status_is_a_table() {
        let at = |seconds| OffsetDateTime::from_unix_timestamp(seconds).unwrap();
        let key = |tenant: &str, version, state, retired_at, secrets| TenantKeyStatus {
            tenant: tenant.to_string(),
            version,
            state,
            wrapped_by: "AES_KEY".to_string(),
            wrapped_at: at(1_800_007_200),
            created_at: at(1_800_000_000),
            retired_at,
            secrets,
        };

        assert_eq!(
            status_table(&[
                key("acme", 1, Retired, Some(at(1_800_003_600)), 0),
                key("acme", 2, Active, None, 12),
            ]),
            "\
TENANT  VERSION  STATE    WRAPPED BY  WRAPPED               CREATED               RETIRED               SECRETS
acme    1        retired  AES_KEY     2027-01-15T10:00:00Z  2027-01-15T08:00:00Z  2027-01-15T09:00:00Z  0
acme    2        active   AES_KEY     2027-01-15T10:00:00Z  2027-01-15T08:00:00Z                        12"
        );
        assert_eq!(
            status_table(&[]),
            "TENANT  VERSION  STATE  WRAPPED BY  WRAPPED  CREATED  RETIRED  SECRETS"
        );
    }
}
