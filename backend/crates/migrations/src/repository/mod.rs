//! The repository's migrations: the `.sql` files of `sql/repository`, with
//! the steps of those that have code.
//!
//! The step of a migration is a module of this one, named after the
//! migration with an `m` in front, and is listed in `STEPS`.
//! `m20261126130000_example_step` is an example.

use std::sync::Arc;

use haste_encryption::SecretsProvider;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_repository::pg::PGConnection;
use haste_server::{config::ServerConfig, services, tenant_keys::TenantKeys};
use sqlx::{PgPool, migrate::Migrator};

use crate::Step;

mod m20261126130000_example_step;
mod m20261127130000_copy_user_mfa_secrets;
mod m20261202120000_copy_user_mfa_secrets_again;
mod m20261228130000_move_client_and_provider_secrets;
mod m20261228140000_move_client_and_provider_secrets_again;

/// What the steps of the repository's migrations are given: the server's
/// configuration and the keys it names.
pub struct Context {
    /// The server's configuration.
    pub config: Arc<ServerConfig>,
    /// Where the keys the configuration names are read from.
    pub secret_provider: Arc<dyn SecretsProvider + Send + Sync>,
    /// Encryption under each tenant's own key.
    pub tenant_keys: Arc<TenantKeys<PGConnection>>,
}

impl Context {
    /// What the steps are given for the server `config` describes, whose
    /// repository is the database of `pool`: its keys, as the server itself
    /// gets them.
    ///
    /// # Errors
    ///
    /// Returns an error if the configuration names a secret provider the
    /// server does not read from.
    pub fn new(config: Arc<ServerConfig>, pool: &PgPool) -> Result<Self, OperationOutcomeError> {
        let secret_provider = services::secret_provider(&config)?;
        let repository = Arc::new(PGConnection::pool(pool.clone()));
        Ok(Self {
            tenant_keys: services::tenant_keys(&config, &secret_provider, repository),
            secret_provider,
            config,
        })
    }
}

/// The steps of the repository's migrations.
#[allow(clippy::unreadable_literal)] // A version as its file name has it.
const STEPS: &[Step<Context>] = &[
    Step {
        version: 20261126130000,
        run: m20261126130000_example_step::run,
    },
    Step {
        version: 20261127130000,
        run: m20261127130000_copy_user_mfa_secrets::run,
    },
    Step {
        version: 20261202120000,
        run: m20261202120000_copy_user_mfa_secrets_again::run,
    },
    Step {
        version: 20261228130000,
        run: m20261228130000_move_client_and_provider_secrets::run,
    },
    Step {
        version: 20261228140000,
        run: m20261228140000_move_client_and_provider_secrets_again::run,
    },
];

/// The repository's migrations, which the build embeds.
///
/// [`migrate`] applies them with their steps. Applied by themselves, those
/// with a step are recorded without its work, which is right for a new, empty
/// database only.
#[must_use]
pub fn migrator() -> Migrator {
    sqlx::migrate!("./sql/repository")
}

/// Applies the repository's migrations that the database of `pool` lacks,
/// their steps given `context`.
///
/// # Errors
///
/// Returns an error if a migration or its step fails (see [`crate::run`]).
pub async fn migrate(pool: &PgPool, context: &Context) -> Result<(), OperationOutcomeError> {
    crate::run(migrator(), pool, STEPS, context).await
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{STEPS, migrator};

    /// Every module of this folder but `mod.rs` is the step of the migration
    /// it is named after, and is listed in [`STEPS`].
    #[test]
    fn each_step_is_named_after_its_migration_and_listed() {
        let migrator = migrator();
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
