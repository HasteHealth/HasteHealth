//! The repository's migrations: the `.sql` files of
//! `crates/repository/pg-migrations`, with the steps of those that have code.
//!
//! The step of a migration is a module of this one, named after the
//! migration with an `m` in front, and is listed in `STEPS`. No migration
//! has one yet.

use haste_fhir_operation_error::OperationOutcomeError;
use sqlx::PgPool;

use crate::Step;

/// The steps of the repository's migrations.
const STEPS: &[Step<()>] = &[];

/// Applies the repository's migrations that the database of `pool` lacks.
///
/// # Errors
///
/// Returns an error if a migration or its step fails (see [`crate::run`]).
pub async fn migrate(pool: &PgPool) -> Result<(), OperationOutcomeError> {
    crate::run(haste_repository::pg::migrator(), pool, STEPS, &()).await
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::STEPS;

    /// Every module of this folder but `mod.rs` is the step of the migration
    /// it is named after, and is listed in [`STEPS`].
    #[test]
    fn each_step_is_named_after_its_migration_and_listed() {
        let migrator = haste_repository::pg::migrator();
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/repository");

        let mut named: Vec<i64> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|file| file != "mod.rs")
            .map(|file| {
                let (version, name) = file
                    .strip_prefix('m')
                    .and_then(|file| file.strip_suffix(".rs"))
                    .and_then(|file| file.split_once('_'))
                    .unwrap_or_else(|| panic!("`{file}` is not named `m<version>_<name>.rs`"));
                let version: i64 = version
                    .parse()
                    .unwrap_or_else(|_| panic!("`{file}` does not start with a version"));
                assert!(
                    migrator.iter().any(|migration| migration.version == version
                        && migration.description == name.replace('_', " ")),
                    "`{file}` is not named after a migration of the repository"
                );
                version
            })
            .collect();
        named.sort_unstable();

        let mut listed: Vec<i64> = STEPS.iter().map(|step| step.version).collect();
        listed.sort_unstable();
        assert_eq!(
            listed, named,
            "the steps listed are not those of the step modules"
        );
    }
}
