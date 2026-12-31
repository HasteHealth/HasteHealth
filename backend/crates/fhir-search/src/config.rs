//! Search backend configuration and construction.
//!
//! Lives here rather than in each binary so the server and the indexing worker
//! describe and build the same engine from the same settings. When they each
//! owned a copy, the worker's only knew about Elasticsearch — so pointing the
//! server at PostgreSQL left the worker indexing somewhere the server never
//! read, with nothing to signal it.

use std::{path::PathBuf, sync::Arc};

use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::FPEngine;
use haste_repository::pg::PGConnection;
use haste_repository::types::SearchIndexBackend;
use serde::{Deserialize, Serialize};

use crate::{
    AnyOf, IndexOutcome, IndexResource, SearchEngine, SearchOptions, SearchReturn,
    elastic_search::{
        ElasticSearchEngine, IndexSettings, RefreshPolicy, create_es_client,
        search_parameter_resolver::{ElasticIndexSearch, ElasticSearchParameterResolver},
    },
    memory::SearchParametersIndex,
    pg_search::{
        PgSearchEngine, create_pg_search_pool,
        search_parameter_resolver::{PgIndexSearch, PgSearchParameterResolver},
    },
    project_parameters::ProjectParameterResolver,
};

/// Where the FHIR server stores its search index.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "backend", rename_all = "snake_case")]
pub enum SearchConfig {
    Elasticsearch(ElasticsearchConfig),
    Postgres(PostgresSearchConfig),
}

impl SearchConfig {
    /// Which consumer's `feed_cursors` rows hold this backend's indexing
    /// progress.
    #[must_use]
    pub const fn lock_kind(&self) -> SearchIndexBackend {
        match self {
            SearchConfig::Elasticsearch(_) => SearchIndexBackend::Elasticsearch,
            SearchConfig::Postgres(_) => SearchIndexBackend::Postgres,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ElasticsearchConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    /// A PEM file of CA certificates to trust, besides the system's, for the
    /// certificate an `https` cluster presents: a self-managed cluster signed
    /// by a private CA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_certificate: Option<PathBuf>,
    /// Leaves the cluster's certificate unchecked. For local development: the
    /// credentials then go to whatever answers at `url`.
    #[serde(default)]
    pub insecure_skip_tls_verify: bool,
    /// Lets `migrate search` rebuild the index when a search parameter is
    /// removed, dropping its mapping and already-indexed data. Elasticsearch
    /// mappings are append-only, so dropping one needs a reindex. Off by
    /// default: removed parameters are logged, never deleted.
    #[serde(default)]
    pub prune_removed_search_parameters: bool,
    /// When a bulk request of the indexing worker answers: `none` as soon as
    /// its documents are written, to be searchable at the index's next
    /// refresh; `wait_until` once that refresh has made them searchable;
    /// `immediate` after a refresh of its own. A project's cursor moves past
    /// a resource when the request that wrote it has answered.
    #[serde(default)]
    pub refresh_policy: RefreshPolicy,
    /// The index's `refresh_interval`, as Elasticsearch writes a time
    /// (`200ms`, `1s`): how often it makes what was written searchable.
    /// `migrate search` sets it. Unset, the index keeps the one it has,
    /// which is Elasticsearch's own for an index never given one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_interval: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PostgresSearchConfig {
    pub database_url: String,
    pub max_connections: u32,
}

impl Default for ElasticsearchConfig {
    fn default() -> Self {
        Self {
            url: "http://localhost:9200".to_string(),
            username: "elastic".to_string(),
            password: "elastic".to_string(),
            ca_certificate: None,
            insecure_skip_tls_verify: false,
            prune_removed_search_parameters: false,
            refresh_policy: RefreshPolicy::default(),
            refresh_interval: None,
        }
    }
}

impl Default for PostgresSearchConfig {
    fn default() -> Self {
        Self {
            database_url: "postgresql://postgres:postgres@127.0.0.1/haste_health_search"
                .to_string(),
            max_connections: 20,
        }
    }
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig::Postgres(PostgresSearchConfig::default())
    }
}

/// A configured search engine.
///
/// The concrete engines differ in their resolver type, so a caller holding one
/// generically would have to thread that type everywhere. This dispatches
/// instead, which is what lets the server and the worker switch backends by
/// configuration alone.
#[derive(Clone)]
pub enum SearchEngineBackend {
    Elasticsearch(ElasticSearchEngine<ElasticSearchParameterResolver<PGConnection>>),
    Postgres(PgSearchEngine<PgSearchParameterResolver<PGConnection>>),
}

impl SearchEngineBackend {
    /// Whether the backend is reachable, for a caller that waits on it at
    /// startup.
    ///
    /// # Errors
    ///
    /// Returns an error if the backend cannot be reached.
    pub async fn is_connected(&self) -> Result<(), OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(engine) => {
                engine.is_connected().await.map_err(|e| {
                    OperationOutcomeError::fatal(
                        IssueType::exception(),
                        format!("Elasticsearch is not reachable: {e:?}"),
                    )
                })
            }
            SearchEngineBackend::Postgres(engine) => engine.is_connected().await,
        }
    }

    /// What this backend is, for logging that has to say which one it waited
    /// on.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            SearchEngineBackend::Elasticsearch(_) => "Elasticsearch",
            SearchEngineBackend::Postgres(_) => "PostgreSQL search",
        }
    }

    /// Which consumer's `feed_cursors` rows hold this backend's indexing
    /// progress.
    #[must_use]
    pub const fn lock_kind(&self) -> SearchIndexBackend {
        match self {
            SearchEngineBackend::Elasticsearch(_) => SearchIndexBackend::Elasticsearch,
            SearchEngineBackend::Postgres(_) => SearchIndexBackend::Postgres,
        }
    }
}

impl SearchEngine for SearchEngineBackend {
    async fn search(
        &self,
        fhir_version: &haste_repository::types::SupportedFHIRVersions,
        tenant: &haste_jwt::TenantId,
        project: &haste_jwt::ProjectId,
        search_request: &haste_fhir_client::request::SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => {
                e.search(fhir_version, tenant, project, search_request, options)
                    .await
            }
            SearchEngineBackend::Postgres(e) => {
                e.search(fhir_version, tenant, project, search_request, options)
                    .await
            }
        }
    }

    async fn check_filter(
        &self,
        fhir_version: &haste_repository::types::SupportedFHIRVersions,
        tenant: &haste_jwt::TenantId,
        project: &haste_jwt::ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => {
                e.check_filter(fhir_version, tenant, project, resource_type, filter)
                    .await
            }
            SearchEngineBackend::Postgres(e) => {
                e.check_filter(fhir_version, tenant, project, resource_type, filter)
                    .await
            }
        }
    }

    async fn read_through(
        &self,
        fhir_version: &haste_repository::types::SupportedFHIRVersions,
        tenant: &haste_jwt::TenantId,
        project: &haste_jwt::ProjectId,
        resource_type: Option<&AnyResourceType>,
        parameters: &haste_fhir_client::url::ParsedParameters,
    ) -> Result<Vec<AnyResourceType>, OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => {
                e.read_through(fhir_version, tenant, project, resource_type, parameters)
                    .await
            }
            SearchEngineBackend::Postgres(e) => {
                e.read_through(fhir_version, tenant, project, resource_type, parameters)
                    .await
            }
        }
    }

    async fn index(
        &self,
        fhir_version: haste_repository::types::SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => {
                e.index(fhir_version, resources, own_parameters).await
            }
            SearchEngineBackend::Postgres(e) => {
                e.index(fhir_version, resources, own_parameters).await
            }
        }
    }

    async fn forget_deletes(
        &self,
        remembered_for: std::time::Duration,
    ) -> Result<u64, OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => e.forget_deletes(remembered_for).await,
            SearchEngineBackend::Postgres(e) => e.forget_deletes(remembered_for).await,
        }
    }

    async fn migrate(
        &self,
        fhir_version: &haste_repository::types::SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        match self {
            SearchEngineBackend::Elasticsearch(e) => e.migrate(fhir_version).await,
            SearchEngineBackend::Postgres(e) => e.migrate(fhir_version).await,
        }
    }
}

/// Builds the engine `config` describes, against `repo`.
///
/// `migrations` says whether this process is allowed to change the index's
/// shape. The indexing worker only ever writes documents, so it passes false
/// and never prunes a mapping out from under the server.
///
/// # Errors
///
/// Returns an error if the backend cannot be reached or configured.
pub async fn create_search_engine(
    config: &SearchConfig,
    repo: Arc<PGConnection>,
    migrations: bool,
) -> Result<Arc<SearchEngineBackend>, OperationOutcomeError> {
    match config {
        SearchConfig::Elasticsearch(es_config) => {
            let client = create_es_client(
                &es_config.url,
                es_config.username.clone(),
                es_config.password.clone(),
                es_config.ca_certificate.as_deref(),
                es_config.insecure_skip_tls_verify,
            )?;

            let engine = ElasticSearchEngine::new(
                Arc::new(ProjectParameterResolver::new(
                    ElasticIndexSearch::new(client.clone()),
                    repo,
                )),
                Arc::new(FPEngine::new()),
                client,
                IndexSettings {
                    prune_removed_search_parameters: migrations
                        && es_config.prune_removed_search_parameters,
                    refresh_policy: es_config.refresh_policy,
                    refresh_interval: es_config.refresh_interval.clone(),
                },
            );

            Ok(Arc::new(SearchEngineBackend::Elasticsearch(engine)))
        }
        SearchConfig::Postgres(pg_config) => {
            let pool =
                create_pg_search_pool(&pg_config.database_url, pg_config.max_connections).await?;

            let engine = PgSearchEngine::new(
                Arc::new(ProjectParameterResolver::new(
                    PgIndexSearch::new(pool.clone()),
                    repo,
                )),
                Arc::new(FPEngine::new()),
                pool,
            );

            Ok(Arc::new(SearchEngineBackend::Postgres(engine)))
        }
    }
}
