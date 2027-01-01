//! Tests that run against a search engine's own store.

use sqlx::{PgPool, migrate::Migrator};

mod read_through;
mod stale_writes;

/// The search migrations, which a test here applies itself and does not
/// leave to `sqlx::test`: see [`migrated`].
static MIGRATIONS: Migrator = sqlx::migrate!("../migrations/sql/search");

/// `pool`, once the search migrations are applied to its database: to one
/// database at a time, whichever tests ask.
///
/// A migration of every search table takes about 5,700 locks until it
/// commits, and the lock table of a server left as it is installed
/// (`max_locks_per_transaction` 64) holds three such migrations. Four tests
/// that begin together, as many as run at once on a machine of four cores,
/// all failed with "out of shared memory" (53200).
async fn migrated(pool: PgPool) -> PgPool {
    /// Tests run on runtimes of their own; this is held across them.
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    let _held = ONE_AT_A_TIME.lock().await;
    MIGRATIONS
        .run(&pool)
        .await
        .expect("the search migrations are applied");
    pool
}
