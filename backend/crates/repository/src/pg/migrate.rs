//! The repository's schema, as sqlx migrations.

use sqlx::migrate::Migrator;

/// The repository's migrations: the `.sql` files of `pg-migrations`, which
/// the build embeds.
///
/// Haste Health applies them with `admin migrate repo`, which also runs the
/// Rust code some migrations have (the `haste-migrations` crate). Applied by
/// themselves, such migrations are recorded without that code's work, which
/// is right for a new, empty database only.
#[must_use]
pub fn migrator() -> Migrator {
    sqlx::migrate!("./pg-migrations")
}
