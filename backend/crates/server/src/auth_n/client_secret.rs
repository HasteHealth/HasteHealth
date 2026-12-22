//! A client's secret: stored as an Argon2id hash in `client_secret_hash`,
//! and checked against it.
//!
//! The client says which hash is its own. Its `secret` carries the time the
//! secret was set (`secret-set-at`), and the hash is stored under the same
//! time. A hash counts only for a client whose marker matches it, so a hash
//! left from a deleted client, or replaced since, never authenticates a
//! client written later with the same id.
//!
//! A client last written before secrets moved to the table still holds the
//! secret itself, and is checked against that until it is written again.
//!
//! Argon2 takes tens of milliseconds and megabytes of memory by design. The
//! work runs off the async threads, and only as many at a time as there are
//! cores: a burst of requests waits its turn rather than taking a thread and
//! a hash's memory each.

use crate::auth_n::constant_time;
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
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

/// The secret a client has now.
#[derive(Debug, PartialEq, Eq)]
pub enum Current {
    /// Its hash, the one its marker names.
    Hash(ClientSecretHash),
    /// The secret itself, in a client last written before secrets were
    /// hashed, or one the server's configuration holds.
    Plain(String),
    /// None: a public client, or one whose marker names a hash that is not
    /// stored, which no secret matches.
    None,
}

/// The secret `client`, as stored in `tenant`'s `project`, has now.
///
/// # Errors
///
/// Returns an error when the hash cannot be read.
pub async fn current<Repo: ClientSecretHashProvider>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    client: &ClientApplication,
) -> Result<Current, OperationOutcomeError> {
    let Some(element) = client.secret.as_deref() else {
        return Ok(Current::None);
    };

    match (secret_elements::set_at(element), client.id.as_deref()) {
        (Some(set_at), Some(id)) => Ok(repo
            .client_secret_hash(tenant, project, id)
            .await?
            .filter(|stored| micros(stored.set_at) == i128::from(set_at))
            .map_or(Current::None, Current::Hash)),
        (Some(_), None) => Ok(Current::None),
        (None, _) => Ok(element
            .value
            .clone()
            .filter(|secret| !secret.is_empty())
            .map_or(Current::None, Current::Plain)),
    }
}

/// Whether `client` has a secret to authenticate with. A marker whose hash
/// is gone counts: the client is confidential, and no secret matches.
#[must_use]
pub fn has_secret(client: &ClientApplication) -> bool {
    client.secret.as_deref().is_some_and(|element| {
        secret_elements::set_at(element).is_some()
            || element
                .value
                .as_deref()
                .is_some_and(|secret| !secret.is_empty())
    })
}

/// Whether `presented` is the secret `current` stands for. Two missing
/// secrets match: what a public client sends.
pub async fn matches(current: &Current, presented: Option<&str>) -> bool {
    match (current, presented) {
        (Current::None, None) => true,
        (Current::Plain(secret), Some(presented)) => constant_time::str_eq(secret, presented),
        (Current::Hash(stored), Some(presented)) => {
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
        matches(&current, Some(secret)).await
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_client_authenticates_with_the_secret_its_marker_names(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        let repo = repo(pool).await?;
        let set_at = now();
        put(&repo, "s3cret", set_at).await;
        let stored = client(Some(secret_elements::stored_client_secret(set_at)));

        assert!(has_secret(&stored));
        assert!(authenticates(&repo, &stored, "s3cret").await);
        assert!(!authenticates(&repo, &stored, "s3cre").await);
        assert!(!authenticates(&repo, &stored, "").await);
        // The hash is not a secret a client can send.
        let Current::Hash(row) = current(&repo, &tenant(), &project(), &stored)
            .await
            .unwrap()
        else {
            panic!("no hash");
        };
        assert!(!authenticates(&repo, &stored, &row.hash).await);
        assert!(!matches(&Current::Hash(row), None).await);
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
            client(Some(secret_elements::stored_client_secret(first + 1))),
            client(Some(secret_elements::stored_client_secret(first - 1))),
        ] {
            assert!(!authenticates(&repo, &stored, "old").await);
        }

        // The secret is replaced: the old marker no longer names a hash, and
        // the new one names only the new secret.
        put(&repo, "new", first + 10).await;
        let old_marker = client(Some(secret_elements::stored_client_secret(first)));
        let new_marker = client(Some(secret_elements::stored_client_secret(first + 10)));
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
            Current::None
        );
        assert!(!authenticates(&repo, &new_marker, "new").await);
        Ok(())
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_secret_stored_before_hashing_still_matches(pool: PgPool) -> sqlx::Result<()> {
        let repo = repo(pool).await?;
        // A hash left under the client's id does not count for it.
        put(&repo, "hashed", now()).await;

        assert!(authenticates(&repo, &plain("testing"), "testing").await);
        assert!(!authenticates(&repo, &plain("testing"), "testing2").await);
        assert!(!authenticates(&repo, &plain("testing"), "hashed").await);
        assert!(!authenticates(&repo, &plain("testing"), "").await);
        Ok(())
    }

    #[tokio::test]
    async fn a_public_client_sends_no_secret() {
        assert!(!has_secret(&client(None)));
        assert!(!has_secret(&plain("")));
        assert!(matches(&Current::None, None).await);
        assert!(!matches(&Current::None, Some("anything")).await);
        assert!(!matches(&Current::Plain("testing".to_string()), None).await);
    }

    #[tokio::test]
    async fn an_empty_secret_is_not_hashed() {
        let error = hash(String::new()).await.unwrap_err();

        assert_eq!(error.outcome().issue[0].code.as_str(), Some("invalid"));
    }

    #[tokio::test]
    async fn more_checks_than_workers_all_finish() {
        let stored = Current::Hash(ClientSecretHash {
            hash: hash("secret".to_string()).await.unwrap(),
            set_at: offset_date_time(0),
        });
        let stored = Arc::new(stored);
        let checks = (0..2 * WORKERS.available_permits() + 3).map(|index| {
            let stored = stored.clone();
            tokio::spawn(async move {
                let secret = if index % 2 == 0 { "secret" } else { "wrong" };
                (index, matches(&stored, Some(secret)).await)
            })
        });

        for check in checks.collect::<Vec<_>>() {
            let (index, matched) = check.await.unwrap();
            assert_eq!(matched, index % 2 == 0);
        }
    }
}
