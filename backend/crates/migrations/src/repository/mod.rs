//! The repository's migrations: the `.sql` files of
//! `crates/repository/pg-migrations`, with the steps of those that have code.
//!
//! The step of a migration is a module of this one, named after the
//! migration with an `m` in front, and is listed in `STEPS`.

use std::sync::Arc;

use haste_encryption::SecretsProvider;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_repository::pg::PGConnection;
use haste_server::tenant_keys::TenantKeys;
use sqlx::PgPool;

use crate::Step;

mod m20261127130000_copy_user_mfa_secrets;

/// What the steps of the repository's migrations are given: what `admin
/// migrate repo` has of the server.
pub struct Context {
    /// Encryption under each tenant's own key.
    pub tenant_keys: Arc<TenantKeys<PGConnection>>,
    /// Where the keys the configuration names are read from.
    pub secret_provider: Arc<dyn SecretsProvider + Send + Sync>,
    /// `security.aes_key`: the name of the key that encrypted MFA secrets
    /// before each tenant had a key of its own.
    pub aes_key: Option<String>,
}

/// The steps of the repository's migrations.
#[allow(clippy::unreadable_literal)] // A version as its file name has it.
const STEPS: &[Step<Context>] = &[Step {
    version: 20261127130000,
    run: m20261127130000_copy_user_mfa_secrets::run,
}];

/// Applies the repository's migrations that the database of `pool` lacks,
/// their steps given `context`.
///
/// # Errors
///
/// Returns an error if a migration or its step fails (see [`crate::run`]).
pub async fn migrate(pool: &PgPool, context: &Context) -> Result<(), OperationOutcomeError> {
    crate::run(haste_repository::pg::migrator(), pool, STEPS, context).await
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
