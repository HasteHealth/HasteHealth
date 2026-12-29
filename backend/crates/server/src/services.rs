use crate::config::{
    AwsKmsKeyConfig, LocalKeyConfig, PlatformKey, SecretProviderConfig, ServerConfig,
};
use crate::document_storage;
use crate::fhir_client::{
    CompiledPolicies, FHIRServerClient, ServerClientConfig, ServerPolicyCache,
};
use crate::tenant_keys::TenantKeys;
use crate::tenant_secrets::TenantSecrets;
use haste_document_storage::DocumentStorage;
use haste_encryption::{
    KeyWrapper,
    key_wrapper::{aws_kms::AwsKmsKeyWrapper, local::LocalKeyWrapper},
};
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::{FHIRTerminology, client::FHIRCanonicalTerminology};
use haste_repository::config::RepoConfig;
use haste_repository::{Repository, pg::PGConnection, tenant_key::TenantKeyProvider};
use sqlx::{Pool, Postgres};
use sqlx_postgres::PgPoolOptions;
use std::{env::VarError, sync::Arc};
use tokio::sync::OnceCell;
use tracing::info;

// Singleton for the database connection pool in postgres.
static POOL: OnceCell<Pool<Postgres>> = OnceCell::const_new();
pub async fn get_pool(config: &ServerConfig) -> &'static Pool<Postgres> {
    match &config.repo {
        RepoConfig::Postgres(pg_config) => {
            POOL.get_or_init(async || {
                info!("Connecting to postgres database");

                PgPoolOptions::new()
                    .max_connections(pg_config.max_connections)
                    .connect(&pg_config.database_url)
                    .await
                    .expect("Failed to create database connection pool")
            })
            .await
        }
    }
}

#[derive(OperationOutcomeError, Debug)]
pub enum ConfigError {
    #[error(code = "invalid", diagnostic = "Invalid environment!")]
    DotEnv(#[from] dotenvy::Error),
    #[error(code = "invalid", diagnostic = "Invalid session!")]
    Session(#[from] tower_sessions::session::Error),
    #[error(code = "invalid", diagnostic = "Database error")]
    Database(#[from] sqlx::Error),
    #[error(code = "invalid", diagnostic = "Environment variable not set {arg0}")]
    EnvironmentVariable(#[from] VarError),
    #[error(code = "invalid", diagnostic = "Failed to render template.")]
    TemplateRender,
}

#[derive(OperationOutcomeError, Debug)]
pub enum CustomOpError {
    #[error(code = "invalid", diagnostic = "FHIRPath error")]
    FHIRPath(#[from] haste_fhirpath::FHIRPathError),
    #[error(code = "invalid", diagnostic = "Failed to deserialize resource")]
    Deserialize(#[from] serde_json::Error),
    #[error(code = "invalid", diagnostic = "Internal server error")]
    InternalServerError,
}

#[derive(OperationOutcomeError, Debug)]
pub enum TransactionError {
    /// `Arc::try_unwrap` on the transaction's repository found another holder.
    #[fatal(code = "exception", diagnostic = "Transaction client is still in use.")]
    ClientStillShared,
}

pub struct ServerState<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> {
    pub terminology: Arc<Terminology>,
    pub search: Arc<Search>,
    pub repo: Arc<Repo>,
    pub rate_limit: Arc<dyn haste_rate_limit::RateLimit>,
    pub fhir_client: Arc<FHIRServerClient<Repo, Search, Terminology>>,
    pub secret_provider: Arc<dyn haste_encryption::SecretsProvider + Send + Sync>,
    /// Encryption under each tenant's own key. It keeps the repository it was
    /// built with, also inside a transaction: a tenant's key is created
    /// outside of the request's transaction.
    pub tenant_keys: Arc<TenantKeys<Repo>>,
    pub config: Arc<crate::config::ServerConfig>,
    /// Document storage for large `Binary.data`; `None` when it is off.
    pub binary_storage: Option<Arc<dyn DocumentStorage>>,
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> ServerState<Repo, Search, Terminology>
{
    /// The secrets of tenants, encrypted under each tenant's own key. They
    /// are read and written through `self.repo`: inside a transaction, a
    /// secret is stored or removed with the rest of the transaction.
    #[must_use]
    pub fn tenant_secrets(&self) -> TenantSecrets<'_, Repo, Repo> {
        TenantSecrets::new(&self.tenant_keys, self.repo.as_ref())
    }

    pub async fn transaction(&self) -> Result<Self, OperationOutcomeError> {
        let tx_repo = Arc::new(self.repo.transaction(true).await?);

        Ok(ServerState {
            terminology: self.terminology.clone(),
            search: self.search.clone(),
            repo: tx_repo.clone(),
            rate_limit: self.rate_limit.clone(),
            secret_provider: self.secret_provider.clone(),
            tenant_keys: self.tenant_keys.clone(),
            fhir_client: Arc::new(FHIRServerClient::new(
                ServerClientConfig::builder()
                    .repo(tx_repo)
                    .search(self.search.clone())
                    .terminology(self.terminology.clone())
                    .config(self.config.clone())
                    .deno_pool(self.fhir_client.deno_pool())
                    .binary_storage(self.binary_storage.clone())
                    .policy_cache(self.fhir_client.policy_cache())
                    .compiled_policies(self.fhir_client.compiled_policies())
                    .tenant_keys(self.tenant_keys.clone())
                    .build()?,
            )),
            config: self.config.clone(),
            binary_storage: self.binary_storage.clone(),
        })
    }

    pub async fn commit(self) -> Result<(), OperationOutcomeError> {
        let repo = self.repo.clone();
        drop(self);

        Arc::try_unwrap(repo)
            .map_err(|_| TransactionError::ClientStillShared)?
            .commit()
            .await?;

        Ok(())
    }
}

pub use haste_fhir_search::config::SearchEngineBackend;

/// Where the keys the configuration names are read from.
///
/// # Errors
///
/// Returns an error if the configuration names a provider the server does not
/// read from yet.
pub fn secret_provider(
    config: &ServerConfig,
) -> Result<Arc<dyn haste_encryption::SecretsProvider + Send + Sync>, OperationOutcomeError> {
    match &config.security.encryption {
        SecretProviderConfig::Environment { prefix } => Ok(haste_encryption::get_secrets_provider(
            haste_encryption::SecretsProviderKind::Environment {
                prefix: prefix.clone(),
            },
        )),
        _ => Err(OperationOutcomeError::fatal(
            IssueType::exception(),
            "Only environment encryption is supported for now.".to_string(),
        )),
    }
}

/// Encryption under each tenant's own key, the keys kept in `repo`.
///
/// Tenant keys are wrapped by the platform key the settings name
/// (`security.platform_key`).
/// Without one the server runs, and whatever needs a tenant key fails. A key
/// that a retired platform key wrapped is still unwrapped.
#[must_use]
pub fn tenant_keys<Repo: TenantKeyProvider + Send + Sync + 'static>(
    config: &ServerConfig,
    secret_provider: &Arc<dyn haste_encryption::SecretsProvider + Send + Sync>,
    repo: Arc<Repo>,
) -> Arc<TenantKeys<Repo>> {
    let wrapper = |platform_key: PlatformKey| -> Arc<dyn KeyWrapper> {
        match platform_key {
            PlatformKey::Local(LocalKeyConfig { name }) => {
                Arc::new(LocalKeyWrapper::new(secret_provider.clone(), name))
            }
            // A tenant key is wrapped for its tenant: KMS gets the tenant's
            // id as the encryption context `tenant`.
            PlatformKey::AwsKms(AwsKmsKeyConfig { key_id }) => {
                Arc::new(AwsKmsKeyWrapper::new(key_id, "tenant"))
            }
        }
    };
    let security = &config.security;

    Arc::new(
        TenantKeys::new(repo, security.platform_key.clone().map(wrapper)).with_retired_wrappers(
            security
                .retired_platform_keys
                .iter()
                .cloned()
                .map(wrapper)
                .collect(),
        ),
    )
}

/// The services of the HTTP server. Owns the search index's shape: this is the
/// one place that may migrate it.
pub async fn create_services(
    config: Arc<crate::config::ServerConfig>,
) -> Result<
    Arc<ServerState<PGConnection, SearchEngineBackend, FHIRCanonicalTerminology>>,
    OperationOutcomeError,
> {
    build_services(config, true).await
}

/// The same services for a worker process (one that runs asynchronous jobs):
/// everything a request has, so a job can go through the FHIR client exactly
/// as the request that queued it would have, but never a change to the index's
/// shape under the running server.
pub async fn create_worker_services(
    config: Arc<crate::config::ServerConfig>,
) -> Result<
    Arc<ServerState<PGConnection, SearchEngineBackend, FHIRCanonicalTerminology>>,
    OperationOutcomeError,
> {
    build_services(config, false).await
}

async fn build_services(
    config: Arc<crate::config::ServerConfig>,
    migrate_search: bool,
) -> Result<
    Arc<ServerState<PGConnection, SearchEngineBackend, FHIRCanonicalTerminology>>,
    OperationOutcomeError,
> {
    config.fhir.check_versions()?;
    let pool = Arc::new(PGConnection::pool(get_pool(config.as_ref()).await.clone()));
    let binary_storage = document_storage::connect(config.as_ref()).await?;

    let terminology = Arc::new(FHIRCanonicalTerminology::with_limits(
        config.terminology.expansion_limits(),
    ));

    let search_engine = haste_fhir_search::config::create_search_engine(
        &config.search,
        pool.clone(),
        migrate_search,
    )
    .await?;

    // [TODO] refactor later into generic operation executor.
    // Cannot just rebuild in each request because it would create multiple DenoPools,
    // which is expensive and can exhaust system resources.
    let deno_pool = Arc::new(
        haste_operation_executor::providers::deno_embedded::pool::DenoPool::new(
            config.operations.deno_pool_threads,
        )
        .expect("Failed to create DenoPool"),
    );

    // Reads through the pool, never a transaction, and is shared by every
    // client derived from this one.
    let policy_cache = Arc::new(ServerPolicyCache::new(
        pool.clone(),
        search_engine.clone(),
        config.access_control.policy_cache_lifetime(),
    ));

    let secret_provider = secret_provider(&config)?;
    let tenant_keys = tenant_keys(&config, &secret_provider, pool.clone());

    let fhir_client = Arc::new(FHIRServerClient::new(
        ServerClientConfig::builder()
            .repo(pool.clone())
            .audit_repo(if config.monitoring.audit_enabled {
                Some(pool.clone())
            } else {
                None
            })
            .search(search_engine.clone())
            .terminology(terminology.clone())
            .config(config.clone())
            .deno_pool(deno_pool)
            .binary_storage(binary_storage.clone())
            .policy_cache(policy_cache)
            .compiled_policies(Arc::new(CompiledPolicies::new(
                config.deidentify.policy_cache_lifetime(),
            )))
            .tenant_keys(tenant_keys.clone())
            .build()?,
    ));

    let shared_state = Arc::new(ServerState {
        config: config.clone(),
        binary_storage,
        rate_limit: pool.clone(),
        tenant_keys,
        repo: pool,
        terminology,
        search: search_engine,
        fhir_client,
        secret_provider,
    });

    Ok(shared_state)
}
