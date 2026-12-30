//! Repository configuration and construction.
//!
//! Lives here rather than in each binary so the server and the worker connect
//! to the same store described the same way — a second copy of these types is
//! a second thing to keep in step, and the two drifting apart is how a worker
//! ends up indexing into somewhere the server never reads.

use std::{sync::Arc, time::Duration};

use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use serde::{Deserialize, Serialize};
use sqlx::{Connection, postgres::PgPoolOptions};

use crate::pg::PGConnection;

/// Where the FHIR server stores its resources.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "backend", rename_all = "snake_case")]
pub enum RepoConfig {
    Postgres(PostgresRepoConfig),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PostgresRepoConfig {
    pub database_url: String,
    pub max_connections: u32,
}

impl Default for PostgresRepoConfig {
    fn default() -> Self {
        Self {
            database_url: "postgresql://postgres:postgres@127.0.0.1/haste_health".to_string(),
            max_connections: 20,
        }
    }
}

impl Default for RepoConfig {
    fn default() -> Self {
        RepoConfig::Postgres(PostgresRepoConfig::default())
    }
}

/// How long a connection sits idle in a pool before it is pinged on its way
/// out.
const PING_AFTER_IDLE: Duration = Duration::from_secs(5);

/// The options every pool of the server and the worker starts from.
///
/// sqlx by default pings a connection each time a pool hands it out, to
/// replace one that was closed while it sat idle: a round trip to the database
/// before every statement. Here only a connection that has sat idle is pinged.
/// One that is lost within `PING_AFTER_IDLE` of its last use fails the next
/// statement it is given, and the pool then discards it.
#[must_use]
pub fn pool_options(max_connections: u32) -> PgPoolOptions {
    pool_options_pinging_after(PING_AFTER_IDLE, max_connections)
}

fn pool_options_pinging_after(idle: Duration, max_connections: u32) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .test_before_acquire(false)
        .before_acquire(move |connection, meta| {
            Box::pin(async move {
                if meta.idle_for > idle {
                    connection.ping().await?;
                }
                Ok(true)
            })
        })
}

/// Opens a connection pool for `config`.
///
/// # Errors
///
/// Returns an error if the pool cannot open its first connection — an
/// unreachable host, bad credentials, or a malformed `database_url`.
pub async fn create_repo(config: &RepoConfig) -> Result<Arc<PGConnection>, OperationOutcomeError> {
    match config {
        RepoConfig::Postgres(pg_config) => {
            let pool = pool_options(pg_config.max_connections)
                .connect(&pg_config.database_url)
                .await
                .map_err(|e| {
                    OperationOutcomeError::fatal(
                        IssueType::exception(),
                        format!("Failed to connect to the repository database: {e}"),
                    )
                })?;

            Ok(Arc::new(PGConnection::pool(pool)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgConnectOptions;

    /// `sqlx::test` gives the database; the pool is one of this module's.
    #[sqlx::test(migrations = false)]
    async fn a_connection_closed_while_idle_is_replaced(
        _: PgPoolOptions,
        database: PgConnectOptions,
    ) -> sqlx::Result<()> {
        let idle = Duration::from_millis(100);
        let pool = pool_options_pinging_after(idle, 1)
            .connect_with(database.clone())
            .await?;
        let backend: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&pool)
            .await?;

        let mut outside = sqlx::PgConnection::connect_with(&database).await?;
        sqlx::query("SELECT pg_terminate_backend($1)")
            .bind(backend)
            .execute(&mut outside)
            .await?;
        tokio::time::sleep(idle * 2).await;

        let replacement: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&pool)
            .await?;
        assert_ne!(replacement, backend);
        Ok(())
    }
}
