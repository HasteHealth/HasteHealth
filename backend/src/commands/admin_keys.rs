//! `admin keys`: the keys that encrypt tenants' secrets.

use clap::Subcommand;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_repository::{
    pg::PGConnection,
    tenant_key_rotation::{TenantKeyRotation, TenantKeyState},
};
use haste_server::{
    config::ServerConfig,
    services,
    tenant_key_rotation::{self, Moved, NewKey, SETTLED_AFTER},
    tenant_keys::{Rewrapped, TenantKeys},
};
use std::{collections::BTreeMap, sync::Arc, time::Duration};

/// Manage the keys that encrypt tenants' secrets.
#[derive(Subcommand, Debug)]
pub(crate) enum KeysCommands {
    /// Give a tenant a new encryption key and move its secrets to it. The
    /// replaced key is retired and kept: it still reads earlier backups.
    ///
    /// A running server can store secrets under the retired key for five
    /// more minutes, so the command waits that long and moves the secrets
    /// once more before it reports. It can be run again after an
    /// interruption.
    Rotate {
        /// The tenant whose key to rotate.
        #[arg(short, long, required_unless_present = "all", conflicts_with = "all")]
        tenant: Option<String>,
        /// Rotate the key of every tenant that has one.
        #[arg(long)]
        all: bool,
        /// Give a new key only to a tenant whose key is at least this many
        /// days old. Secrets still under a retired key are moved either way.
        #[arg(long, default_value_t = 0, conflicts_with = "finish")]
        older_than_days: u64,
        /// Create no new key: only move the secrets still under a retired
        /// key, which finishes a rotation that was interrupted.
        #[arg(long)]
        finish: bool,
        /// Do not wait for running servers to stop using the retired key.
        /// Run again with --finish five minutes later.
        #[arg(long)]
        no_wait: bool,
    },
    /// Wrap every tenant key under the platform key the settings name
    /// (`security.platform_key`, or else `security.aes_key`). Run it after
    /// changing the platform key, with the key it replaced still in the
    /// settings as a retired one. No secret is touched.
    Rewrap,
    /// List each tenant's key versions, with their dates, the platform key
    /// that wraps each and how many secrets each encrypts.
    Status {
        /// Only this tenant's keys.
        #[arg(short, long)]
        tenant: Option<String>,
    },
}

fn refused(message: String) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message)
}

fn secrets(count: u64) -> String {
    match count {
        1 => "1 secret".to_string(),
        count => format!("{count} secrets"),
    }
}

/// Rotates each of `tenants` as `new_key` says, and says what it did.
/// Answers how many secrets could not be moved.
async fn rotate_each(
    keys: &TenantKeys<PGConnection>,
    repo: &PGConnection,
    tenants: &[TenantId],
    new_key: NewKey,
) -> Result<u64, OperationOutcomeError> {
    let mut failed = 0;
    for tenant in tenants {
        let Some(rotated) = tenant_key_rotation::rotate(keys, repo, tenant, new_key).await? else {
            continue;
        };
        let Moved {
            moved,
            failed: not_moved,
        } = rotated.moved;
        failed += not_moved;

        let new_key = rotated
            .new_version
            .map(|version| format!("key version {version} is now active, "))
            .unwrap_or_default();
        println!(
            "Tenant '{tenant}': {new_key}{} moved to the active key.",
            secrets(moved)
        );
    }
    Ok(failed)
}

/// Says, for each of the tenants in `tenant` (every tenant when `None`), how
/// many secrets are still under a retired key. Only when `settled`, when no
/// running server stores under a retired key any more, does none left mean
/// the retired keys are out of use.
async fn report(
    repo: &PGConnection,
    tenant: Option<&TenantId>,
    settled: bool,
) -> Result<(), OperationOutcomeError> {
    let unused = if settled {
        " No retired key is in use."
    } else {
        ""
    };
    let status = repo.tenant_key_status(tenant).await?;
    for active in status
        .iter()
        .filter(|key| key.state == TenantKeyState::Active)
    {
        let left: i64 = status
            .iter()
            .filter(|key| key.tenant == active.tenant && key.state == TenantKeyState::Retired)
            .map(|key| key.secrets)
            .sum();
        if left == 0 {
            println!(
                "Tenant '{}': every secret is under key version {}.{unused}",
                active.tenant, active.version
            );
        } else {
            println!(
                "Tenant '{}': {} still under a retired key.",
                active.tenant,
                secrets(left.unsigned_abs())
            );
        }
    }
    Ok(())
}

async fn rotate(
    config: &Arc<ServerConfig>,
    repo: Arc<PGConnection>,
    tenant: Option<TenantId>,
    new_key: NewKey,
    no_wait: bool,
) -> Result<(), OperationOutcomeError> {
    let keys = services::tenant_keys(config, &services::secret_provider(config)?, repo.clone());

    let tenants = repo
        .tenant_key_status(tenant.as_ref())
        .await?
        .into_iter()
        .filter(|key| key.state == TenantKeyState::Active)
        .map(|key| TenantId::new(key.tenant))
        .collect::<Result<Vec<_>, _>>()?;
    match (&tenant, tenants.is_empty()) {
        (Some(tenant), true) => {
            return Err(refused(format!(
                "Tenant '{tenant}' has no key. A tenant gets one when its first secret is stored."
            )));
        }
        (None, true) => {
            println!("No tenant has a key.");
            return Ok(());
        }
        _ => {}
    }

    let mut failed = rotate_each(&keys, &repo, &tenants, new_key).await?;

    // A server that unwrapped a key before it was retired encrypts under it
    // until its copy expires.
    let unsettled = repo
        .since_last_retirement(tenant.as_ref())
        .await?
        .and_then(|since| SETTLED_AFTER.checked_sub(since))
        .filter(|left| !left.is_zero());
    let settled = unsettled.is_none() || !no_wait;
    match unsettled {
        Some(left) if no_wait => println!(
            "A running server can store secrets under a retired key for {} more seconds. \
             Run `admin keys rotate --finish` after that.",
            left.as_secs() + 1
        ),
        Some(left) => {
            println!(
                "Waiting {} seconds: a running server can store secrets under a retired key \
                 for that long.",
                left.as_secs() + 1
            );
            tokio::time::sleep(left + Duration::from_secs(1)).await;
            failed = rotate_each(&keys, &repo, &tenants, NewKey::Never).await?;
        }
        None => {}
    }

    report(&repo, tenant.as_ref(), settled).await?;

    if failed == 0 {
        Ok(())
    } else {
        Err(OperationOutcomeError::error(
            IssueType::exception(),
            format!(
                "{} could not be moved and stay under the key they were under. \
                 The log names each.",
                secrets(failed)
            ),
        ))
    }
}

fn tenant_keys(count: u64) -> String {
    match count {
        1 => "1 tenant key".to_string(),
        count => format!("{count} tenant keys"),
    }
}

/// Wraps every tenant key under the configured platform key, and says what
/// is still wrapped by another.
async fn rewrap(
    config: &Arc<ServerConfig>,
    repo: Arc<PGConnection>,
) -> Result<(), OperationOutcomeError> {
    let keys = services::tenant_keys(config, &services::secret_provider(config)?, repo.clone());

    let Rewrapped { rewrapped, failed } = keys.rewrap().await?;
    let platform_key = keys.platform_key_id().unwrap_or_default();
    println!(
        "{} wrapped again, by the platform key '{platform_key}'.",
        tenant_keys(rewrapped)
    );

    let mut others = BTreeMap::<String, u64>::new();
    for key in repo.tenant_key_status(None).await? {
        if key.wrapped_by != platform_key {
            *others.entry(key.wrapped_by).or_default() += 1;
        }
    }
    for (other, count) in &others {
        println!(
            "{} still wrapped by the platform key '{other}'.",
            tenant_keys(*count)
        );
    }
    if others.is_empty() {
        println!(
            "Every tenant key is wrapped by '{platform_key}'. Once every server runs with it, \
             the platform keys it replaced can be taken out of the settings."
        );
    }

    if failed == 0 {
        Ok(())
    } else {
        Err(OperationOutcomeError::error(
            IssueType::exception(),
            format!(
                "{} could not be wrapped again and stay as they were. The log names each.",
                tenant_keys(failed)
            ),
        ))
    }
}

/// Runs the `admin keys` command group.
pub(crate) async fn run(
    config: &Arc<ServerConfig>,
    command: &KeysCommands,
) -> Result<(), OperationOutcomeError> {
    let repo = Arc::new(PGConnection::pool(services::get_pool(config).await.clone()));

    match command {
        KeysCommands::Rotate {
            tenant,
            all: _,
            older_than_days,
            finish,
            no_wait,
        } => {
            let tenant = tenant.clone().map(TenantId::new).transpose()?;
            let new_key = match (finish, older_than_days) {
                (true, _) => NewKey::Never,
                (false, 0) => NewKey::Always,
                (false, days) => {
                    NewKey::OlderThan(Duration::from_secs(days.saturating_mul(24 * 60 * 60)))
                }
            };
            rotate(config, repo, tenant, new_key, *no_wait).await
        }
        KeysCommands::Rewrap => rewrap(config, repo).await,
        KeysCommands::Status { tenant } => {
            let tenant = tenant.clone().map(TenantId::new).transpose()?;
            let keys = repo.tenant_key_status(tenant.as_ref()).await?;
            println!("{}", tenant_key_rotation::status_table(&keys));
            Ok(())
        }
    }
}
