//! The search migrations against the search schema.
//!
//! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops a database
//! per test), as `run.rs` does.

use sqlx::PgPool;

/// The checked-in migrations create every table, column and index the search
/// schema needs, under the names it gives them, for each FHIR version a
/// project can be of. A schema that named a table another way would ask for
/// a migration creating it.
#[sqlx::test(migrations = false)]
async fn the_search_migrations_create_all_the_schema_needs(pool: PgPool) {
    let pending = haste_migrations::search::pending_migration(&pool)
        .await
        .expect("the search migrations apply");

    assert_eq!(pending, None);

    haste_migrations::search::migrate(&pool)
        .await
        .expect("a migrated database passes the schema's check");
}
