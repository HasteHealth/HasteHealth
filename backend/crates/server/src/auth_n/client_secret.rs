//! A client's secret: stored as an Argon2id hash in `client_secret_hash`,
//! and checked against it.
//!
//! The client says which hash is its own. Its `secret` carries the time the
//! secret was set (`secret-set-at`), and the hash is stored under the same
//! time. A hash counts only for a client whose marker matches it, so a hash
//! left from a deleted client, or replaced since, never authenticates a
//! client written later with the same id.
//!
//! Argon2 takes tens of milliseconds and megabytes of memory by design. The
//! work runs off the async threads, and only as many at a time as there are
//! cores: a burst of requests waits its turn rather than taking a thread and
//! a hash's memory each.

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use haste_encryption::encryption::aes::AesGcmEncryptor;
use haste_fhir_model::{shared::generated::resources::ClientApplication, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    client_secret_hash::{ClientSecretHash, ClientSecretHashProvider},
    secret_elements,
};
use sqlx::types::time::OffsetDateTime;
use std::{
    sync::{Arc, LazyLock},
    thread::available_parallelism,
};
use tokio::sync::Semaphore;

static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| {
    Arc::new(Semaphore::new(
        available_parallelism().map_or(1, usize::from),
    ))
});

/// Runs `work` on a blocking thread once a worker is free. The worker stays
/// taken until `work` ends, also when the caller stops waiting for it.
async fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let worker = WORKERS.clone().acquire_owned().await.ok()?;

    tokio::task::spawn_blocking(move || {
        let _worker = worker;
        work()
    })
    .await
    .ok()
}

/// The hash `secret` is stored as.
///
/// # Errors
///
/// Returns an error when `secret` is empty, which no client could
/// authenticate with, or when it cannot be hashed.
pub async fn hash(secret: String) -> Result<String, OperationOutcomeError> {
    if secret.is_empty() {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "ClientApplication.secret may not be empty.".to_string(),
        ));
    }

    run(move || {
        Argon2::default()
            .hash_password(secret.as_bytes())
            .map(|hash| hash.to_string())
    })
    .await
    .and_then(Result::ok)
    .ok_or_else(|| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            "Failed to hash the client secret.".to_string(),
        )
    })
}

/// A new secret for a client: 256 random bits from the operating system, as
/// unpadded URL-safe base64, which goes into a form body, a Basic header or a
/// configuration file as it is.
#[must_use]
pub fn generate() -> String {
    URL_SAFE_NO_PAD.encode(AesGcmEncryptor::generate_key().expose_bytes())
}

/// The time a secret set now is stored under, in microseconds since the Unix
/// epoch: the precision the table keeps.
#[must_use]
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_micros()
}

/// `micros` since the Unix epoch, as the table stores it.
#[must_use]
pub fn offset_date_time(micros: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1000)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

fn micros(at: OffsetDateTime) -> i128 {
    at.unix_timestamp_nanos() / 1000
}

/// The hash of the secret `client`, as stored in `tenant`'s `project`, has
/// now: the one its marker names. `None` for a public client, and for one
/// whose marker names a hash that is not stored, which no secret matches.
///
/// # Errors
///
/// Returns an error when the hash cannot be read.
pub async fn current<Repo: ClientSecretHashProvider>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    client: &ClientApplication,
) -> Result<Option<ClientSecretHash>, OperationOutcomeError> {
    let set_at = secret_elements::of_client(client).and_then(secret_elements::set_at);
    let (Some(set_at), Some(id)) = (set_at, client.id.as_deref()) else {
        return Ok(None);
    };

    Ok(repo
        .client_secret_hash(tenant, project, id)
        .await?
        .filter(|stored| micros(stored.set_at) == i128::from(set_at)))
}

/// Whether `client` has a secret to authenticate with. A marker whose hash
/// is gone counts: the client is confidential, and no secret matches.
#[must_use]
pub fn has_secret(client: &ClientApplication) -> bool {
    secret_elements::of_client(client)
        .and_then(secret_elements::set_at)
        .is_some()
}

/// Whether `presented` is the secret `current` is the hash of. Two missing
/// secrets match: what a public client sends.
pub async fn matches(current: Option<&ClientSecretHash>, presented: Option<&str>) -> bool {
    match (current, presented) {
        (None, None) => true,
        (Some(stored), Some(presented)) => {
            let (hash, presented) = (stored.hash.clone(), presented.to_owned());
            run(move || {
                Argon2::default()
                    .verify_password(presented.as_bytes(), hash.as_str())
                    .is_ok()
            })
            .await
            .unwrap_or(false)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    //! The checks against a stored hash need a reachable Postgres instance,
    //! with `DATABASE_URL` set to an admin-capable connection string
    //! (`sqlx::test` creates and drops an ephemeral database per test).

    use super::*;
    use haste_repository::pg::PGConnection;
    use sqlx::PgPool;

    fn tenant() -> TenantId {
        TenantId::new("acme".to_string()).unwrap()
    }

    fn project() -> ProjectId {
        ProjectId::new("clinic".to_string()).unwrap()
    }

    fn client(secret: Option<haste_fhir_model::types::FHIRString>) -> ClientApplication {
        ClientApplication {
            id: Some("c1".to_string()),
            secret: secret.map(Box::new),
            ..Default::default()
        }
    }

    #[test]
    fn a_generated_secret_is_long_plain_text_and_new_each_time() {
        let (first, second) = (generate(), generate());

        assert_ne!(first, second);
        for secret in [first, second] {
            // 32 bytes, as unpadded base64.
            assert_eq!(secret.len(), 43);
            assert!(
                secret
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            );
        }
    }

    fn plain(secret: &str) -> ClientApplication {
        client(Some(haste_fhir_model::types::FHIRString {
            value: Some(secret.to_string()),
            ..Default::default()
        }))
    }

    async fn repo(pool: PgPool) -> sqlx::Result<PGConnection> {
        sqlx::query("INSERT INTO tenants (id) VALUES ('acme')")
            .execute(&pool)
            .await?;
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ('acme', 'clinic', 'r4')",
        )
        .execute(&pool)
        .await?;
        Ok(PGConnection::pool(pool))
    }

    async fn put(repo: &PGConnection, secret: &str, set_at: i64) {
        repo.put_client_secret_hash(
            &tenant(),
            &project(),
            "c1",
            &hash(secret.to_string()).await.unwrap(),
            offset_date_time(set_at),
        )
        .await
        .unwrap();
    }

    async fn authenticates(repo: &PGConnection, client: &ClientApplication, secret: &str) -> bool {
        let current = current(repo, &tenant(), &project(), client).await.unwrap();
        matches(current.as_ref(), Some(secret)).await
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_client_authenticates_with_the_secret_its_marker_names(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        let repo = repo(pool).await?;
        let set_at = now();
        put(&repo, "s3cret", set_at).await;
        let stored = client(Some(secret_elements::stored_secret(set_at)));

        assert!(has_secret(&stored));
        assert!(authenticates(&repo, &stored, "s3cret").await);
        assert!(!authenticates(&repo, &stored, "s3cre").await);
        assert!(!authenticates(&repo, &stored, "").await);
        // The hash is not a secret a client can send.
        let row = current(&repo, &tenant(), &project(), &stored)
            .await
            .unwrap()
            .expect("a hash");
        assert!(!authenticates(&repo, &stored, &row.hash).await);
        assert!(!matches(Some(&row), None).await);
        Ok(())
    }

    /// The cases where a client's marker and the stored hash disagree: none
    /// authenticates, whatever is sent.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_hash_counts_only_for_the_marker_it_was_stored_under(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        let repo = repo(pool).await?;
        let first = now();
        put(&repo, "old", first).await;

        // A client written with no secret, or with the marker of another
        // time, while the old hash is still there.
        for stored in [
            client(None),
            client(Some(secret_elements::stored_secret(first + 1))),
            client(Some(secret_elements::stored_secret(first - 1))),
        ] {
            assert!(!authenticates(&repo, &stored, "old").await);
        }

        // The secret is replaced: the old marker no longer names a hash, and
        // the new one names only the new secret.
        put(&repo, "new", first + 10).await;
        let old_marker = client(Some(secret_elements::stored_secret(first)));
        let new_marker = client(Some(secret_elements::stored_secret(first + 10)));
        assert!(!authenticates(&repo, &old_marker, "old").await);
        assert!(!authenticates(&repo, &old_marker, "new").await);
        assert!(!authenticates(&repo, &new_marker, "old").await);
        assert!(authenticates(&repo, &new_marker, "new").await);

        // The hash is deleted: the marker names nothing, the client stays
        // confidential, and no secret matches.
        repo.delete_client_secret_hash(&tenant(), &project(), "c1")
            .await
            .unwrap();
        assert!(has_secret(&new_marker));
        assert_eq!(
            current(&repo, &tenant(), &project(), &new_marker)
                .await
                .unwrap(),
            None
        );
        assert!(!authenticates(&repo, &new_marker, "new").await);
        Ok(())
    }

    /// A secret in the client itself, as a server from before the table
    /// stored it, is not one the client authenticates with: the migrations
    /// moved every such secret to the table.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_secret_in_the_client_itself_does_not_authenticate(pool: PgPool) -> sqlx::Result<()> {
        let repo = repo(pool).await?;
        put(&repo, "hashed", now()).await;

        assert!(!has_secret(&plain("testing")));
        assert!(!authenticates(&repo, &plain("testing"), "testing").await);
        assert!(!authenticates(&repo, &plain("testing"), "hashed").await);
        Ok(())
    }

    #[tokio::test]
    async fn a_public_client_sends_no_secret() {
        assert!(!has_secret(&client(None)));
        assert!(!has_secret(&plain("")));
        assert!(matches(None, None).await);
        assert!(!matches(None, Some("anything")).await);
    }

    #[tokio::test]
    async fn an_empty_secret_is_not_hashed() {
        let error = hash(String::new()).await.unwrap_err();

        assert_eq!(error.outcome().issue[0].code.as_str(), Some("invalid"));
    }

    #[tokio::test]
    async fn more_checks_than_workers_all_finish() {
        let stored = Arc::new(ClientSecretHash {
            hash: hash("secret".to_string()).await.unwrap(),
            set_at: offset_date_time(0),
        });
        let checks = (0..2 * WORKERS.available_permits() + 3).map(|index| {
            let stored = stored.clone();
            tokio::spawn(async move {
                let secret = if index % 2 == 0 { "secret" } else { "wrong" };
                (index, matches(Some(&stored), Some(secret)).await)
            })
        });

        for check in checks.collect::<Vec<_>>() {
            let (index, matched) = check.await.unwrap();
            assert_eq!(matched, index % 2 == 0);
        }
    }
}
