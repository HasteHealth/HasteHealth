use crate::{
    indexing_lock::{IndexLockProvider, postgres::ProjectLockIndex},
    traits::Worker,
};
use haste_fhir_model::ResourceTypeError;
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::config::{SearchConfig, SearchEngineBackend};
use haste_fhir_search::project_parameters::ParametersByProject;
use haste_fhir_search::{IndexOutcome, IndexResource, SearchEngine};
use haste_fhirpath::FHIRPathError;
use haste_jwt::{ProjectId, TenantId, VersionId};
use haste_repository::config::{RepoConfig, create_repo};
use haste_repository::{
    failed_indexing::{FailedIndexRecord, FailedIndexingProvider},
    fhir::FHIRRepository,
    pg::PGConnection,
    sequence::{ResourcePollingValue, ResourceSequential},
    types::{SearchIndexBackend, SupportedFHIRVersions},
};
use serde::{Deserialize, Serialize};
use sqlx::{Acquire, query_as};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex, OwnedSemaphorePermit, Semaphore},
    task::{JoinError, JoinHandle, JoinSet},
};

#[derive(OperationOutcomeError, Debug)]
pub enum IndexingWorkerError {
    #[fatal(code = "exception", diagnostic = "Database error: '{arg0}'")]
    DatabaseConnectionError(#[from] sqlx::Error),
    #[fatal(code = "exception", diagnostic = "Lock error: '{arg0}'")]
    OperationError(#[from] OperationOutcomeError),
    #[fatal(code = "exception", diagnostic = "Elasticsearch error: '{arg0}'")]
    ElasticsearchError(#[from] elasticsearch::Error),
    #[fatal(code = "exception", diagnostic = "FHIRPath error: '{arg0}'")]
    FHIRPathError(#[from] FHIRPathError),
    #[fatal(
        code = "exception",
        diagnostic = "Missing search parameters for resource: '{arg0}'"
    )]
    MissingSearchParameters(String),
    #[fatal(
        code = "exception",
        diagnostic = "Fatal error occurred during indexing"
    )]
    Fatal,
    #[fatal(
        code = "exception",
        diagnostic = "Artifact error: Invalid resource type '{arg0}'"
    )]
    ResourceTypeError(#[from] ResourceTypeError),
}

/// What a process indexes with: the search engine, and each project's own
/// `SearchParameter`s as it has read them from the repository.
struct Indexer<Engine> {
    engine: Arc<Engine>,
    parameters: ParametersByProject,
}

impl<Engine: SearchEngine> Indexer<Engine> {
    fn new(engine: Arc<Engine>) -> Self {
        Indexer {
            engine,
            parameters: ParametersByProject::default(),
        }
    }

    /// Indexes `rows` with the parameters of the project's release and the
    /// project's own as of these rows. `rows` are every row of the project
    /// above `indexed_to` up to their last, read from `repo` up to the
    /// watermark `safe_sequence`.
    async fn index<Repo: ResourceSequential + Sync>(
        &self,
        repo: &Repo,
        project: &ProjectReturn,
        indexed_to: i64,
        safe_sequence: i64,
        rows: Vec<ResourcePollingValue>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        let resources: Vec<IndexResource> = rows
            .into_iter()
            .map(|r| IndexResource {
                tenant: r.tenant,
                id: r.id,
                version_id: VersionId::new(r.version_id),
                project: r.project,
                fhir_method: r.fhir_method,
                resource_type: r.resource_type,
                resource: r.resource.0,
                sequence: r.sequence,
            })
            .collect();
        // Read on the caller's transaction: each project in flight holds one
        // of the pool's connections, and there may be no second one to wait
        // for.
        let own_parameters = self
            .parameters
            .of_batch(
                repo,
                &project.tenant,
                &project.project,
                indexed_to,
                safe_sequence,
                &resources,
            )
            .await?;
        self.engine
            .index(
                project.fhir_version.clone(),
                resources,
                own_parameters.as_deref(),
            )
            .await
    }
}

struct ProjectReturn {
    tenant: TenantId,
    project: ProjectId,
    /// What the project's resources are indexed as.
    fhir_version: SupportedFHIRVersions,
}

/// Reads projects in primary key order, `page_size` at a time, reading the
/// next page only once the current one has been handed out. Each page starts
/// after the last project of the one before rather than at an offset, so a
/// project created or deleted meanwhile moves no other project across a page
/// boundary.
struct ProjectPages {
    page_size: u64,
    page: std::vec::IntoIter<ProjectReturn>,
    after: Option<(TenantId, ProjectId)>,
    read_all: bool,
}

impl ProjectPages {
    fn new(page_size: u64) -> Self {
        Self {
            page_size,
            page: Vec::new().into_iter(),
            after: None,
            read_all: false,
        }
    }

    /// Returns the next project, or `None` once every project has been
    /// returned.
    async fn next(
        &mut self,
        repo: &PGConnection,
    ) -> Result<Option<ProjectReturn>, OperationOutcomeError> {
        loop {
            if let Some(project) = self.page.next() {
                return Ok(Some(project));
            }
            if self.read_all {
                return Ok(None);
            }
            let after = self
                .after
                .as_ref()
                .map(|(tenant, project)| (tenant, project));
            let page = get_projects(repo, after, self.page_size.cast_signed()).await?;
            // A short page is the last one. A full one may be followed by an empty one.
            self.read_all = page.is_empty() || (page.len() as u64) < self.page_size;
            if let Some(last) = page.last() {
                self.after = Some((last.tenant.clone(), last.project.clone()));
            }
            self.page = page.into_iter();
        }
    }
}

/// Returns up to `count` projects in primary key order, starting after
/// `after`, or from the first project when it is `None`.
async fn get_projects(
    repo: &PGConnection,
    after: Option<(&TenantId, &ProjectId)>,
    count: i64,
) -> Result<Vec<ProjectReturn>, OperationOutcomeError> {
    // Tenant and project ids are never empty, so ('', '') sorts before every
    // project and the first page needs no query of its own.
    let (after_tenant, after_project) = after.map_or(("", ""), |(tenant, project)| {
        (tenant.as_ref(), project.as_ref())
    });
    match repo {
        PGConnection::Pool(pool, _) => {
            let mut connection = pool.acquire().await.map_err(IndexingWorkerError::from)?;
            let conn = connection
                .acquire()
                .await
                .map_err(IndexingWorkerError::from)?;
            let result = query_as!(
                ProjectReturn,
                r#"SELECT tenant as "tenant: TenantId", id as "project: ProjectId", fhir_version as "fhir_version: SupportedFHIRVersions" FROM projects WHERE (tenant, id) > ($1, $2) ORDER BY tenant, id LIMIT $3"#,
                after_tenant,
                after_project,
                count
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(IndexingWorkerError::from)?;

            Ok(result)
        }
        PGConnection::Transaction(tx, _, _) => {
            let mut connection = tx.lock().await;
            let conn = connection
                .acquire()
                .await
                .map_err(IndexingWorkerError::from)?;
            let result = query_as!(
                ProjectReturn,
                r#"SELECT tenant as "tenant: TenantId", id as "project: ProjectId", fhir_version as "fhir_version: SupportedFHIRVersions" FROM projects WHERE (tenant, id) > ($1, $2) ORDER BY tenant, id LIMIT $3"#,
                after_tenant,
                after_project,
                count
            )
            .fetch_all(&mut *conn)
            .await
            .map_err(IndexingWorkerError::from)?;

            Ok(result)
        }
    }
}

/// Records in `FailedIndexingProvider` if any resources failed to index. This is a no-op if the list is empty.
async fn record_failures(
    tenant: &TenantId,
    project: &ProjectId,
    indexing_error_provider: &impl FailedIndexingProvider,
    failures: &[FailedIndexRecord],
) -> Result<(), IndexingWorkerError> {
    if failures.is_empty() {
        return Ok(());
    }

    tracing::warn!(
        "Parking {} resource(s) that failed indexing for tenant '{}' project '{}'.",
        failures.len(),
        tenant,
        project.as_ref()
    );

    for failure in failures {
        tracing::error!(
            tenant = %tenant,
            project = %project.as_ref(),
            resource_type = %failure.resource_type,
            version_id = failure.version_id.as_ref(),
            fhir_method = failure.fhir_method.as_str(),
            error = %failure.error_message,
            "Search indexing failed for resource"
        );
    }

    indexing_error_provider.record_failures(failures).await?;

    Ok(())
}

/// The batch of resources indexed in one `index_project_next_sequence` pass,
/// as measured just before and after the indexing call.
struct IndexingBatchStats {
    start_sequence: Option<i64>,
    resources_total: usize,
    start: Instant,
    last_polling_value: ResourcePollingValue,
}

async fn update_lock_sequence_position<
    Repo: ResourceSequential + IndexLockProvider<(TenantId, ProjectId), ProjectLockIndex>,
>(
    tenant_id: &TenantId,
    project_id: &ProjectId,
    backend: SearchIndexBackend,
    repo: &Repo,
    batch: IndexingBatchStats,
) -> Result<(), OperationOutcomeError> {
    let IndexingBatchStats {
        start_sequence,
        resources_total,
        start,
        last_polling_value,
    } = batch;
    let diff = (last_polling_value.sequence + 1) - start_sequence.unwrap_or(0);
    let total = resources_total;

    if total as u64 != diff.unsigned_abs() {
        tracing::event!(
            tracing::Level::WARN,
            // safe_seq = resource.max_safe_seq.unwrap_or(0),
            first_seq = start_sequence.unwrap_or(0),
            last_seq = last_polling_value.sequence,
            total = resources_total,
            diff = (last_polling_value.sequence + 1) - start_sequence.unwrap_or(0),
            "Sequence gap detected while indexing tenant '{}' project '{}' ({}) - resources may have been skipped.",
            tenant_id,
            project_id.as_ref(),
            backend
        );
    }

    tracing::trace!(
        "Updating {} lock for tenant '{}' project '{}' to sequence position {}.",
        backend,
        tenant_id,
        project_id.as_ref(),
        last_polling_value.sequence
    );

    repo.update_lock(
        backend,
        &(tenant_id.clone(), project_id.clone()),
        ProjectLockIndex {
            tenant: tenant_id.clone(),
            project: project_id.clone(),
            index_sequence_position: last_polling_value.sequence,
        },
    )
    .await?;

    tracing::trace!(
        "Indexed {} resources for tenant '{}' project '{}' in {:.2?} (up to sequence {})",
        resources_total,
        tenant_id.as_ref(),
        project_id.as_ref(),
        start.elapsed(),
        last_polling_value.sequence
    );

    Ok(())
}

static TOTAL_INDEXED: std::sync::LazyLock<Mutex<usize>> =
    std::sync::LazyLock::new(|| Mutex::new(0));

async fn index_project_next_sequence<
    Repo: ResourceSequential
        + IndexLockProvider<(TenantId, ProjectId), ProjectLockIndex>
        + FailedIndexingProvider
        + Sync,
    Engine: SearchEngine,
>(
    max_concurrent_limit: u64,
    backend: SearchIndexBackend,
    indexer: &Indexer<Engine>,
    repo: &Repo,
    project: &ProjectReturn,
    safe_sequence: i64,
) -> Result<usize, IndexingWorkerError> {
    let (tenant_id, project_id) = (&project.tenant, &project.project);
    let start = std::time::Instant::now();
    let lock_key = (tenant_id.clone(), project_id.clone());
    let project_locks = repo.get_available_locks(backend, vec![&lock_key]).await?;

    if project_locks.is_empty() {
        tracing::info!(
            "No available {} lock for tenant '{}' project '{}', skipping indexing.",
            backend,
            tenant_id,
            project_id.as_ref()
        );
        return Ok(0);
    }

    tracing::trace!(
        "Acquired {} lock for tenant '{}' project '{}', starting indexing from sequence {}.",
        backend,
        tenant_id,
        project_id.as_ref(),
        project_locks[0].index_sequence_position
    );

    let indexed_to = project_locks[0].index_sequence_position;
    let resources = repo
        .get_sequence(
            tenant_id,
            project_id,
            indexed_to.cast_unsigned(),
            safe_sequence,
            Some(max_concurrent_limit),
        )
        .await?;

    let resources_total = resources.len();
    let start_sequence = resources.first().map(|r| r.sequence);
    let last_value = resources.last().cloned();

    // Perform indexing if there are resources to index.
    if !resources.is_empty() {
        let outcome = indexer
            .index(repo, project, indexed_to, safe_sequence, resources)
            .await?;
        let resources_attempted_to_index_count = outcome.succeeded + outcome.failed.len();

        if resources_attempted_to_index_count != resources_total {
            tracing::error!(
                "Indexed+failed resource count '{}' does not match retrieved resource count '{}' for tenant '{}' project '{}'",
                resources_attempted_to_index_count,
                resources_total,
                tenant_id,
                project_id.as_ref()
            );
            return Err(IndexingWorkerError::Fatal);
        }

        let failures = outcome
            .failed
            .into_iter()
            .map(|failure| FailedIndexRecord {
                tenant: failure.resource.tenant,
                project: failure.resource.project,
                version_id: failure.resource.version_id,
                resource_type: failure.resource.resource_type.as_ref().to_string(),
                fhir_method: failure.resource.fhir_method,
                error_message: failure.error.to_string(),
            })
            .collect::<Vec<_>>();

        record_failures(tenant_id, project_id, repo, &failures).await?;

        if let Some(last_polling_value) = last_value {
            update_lock_sequence_position(
                tenant_id,
                project_id,
                backend,
                repo,
                IndexingBatchStats {
                    start_sequence,
                    resources_total,
                    start,
                    last_polling_value,
                },
            )
            .await?;
        }

        *(TOTAL_INDEXED.lock().await) += outcome.succeeded;
    }

    Ok(resources_total)
}

async fn index_for_project<
    Search: SearchEngine,
    Repository: FHIRRepository
        + ResourceSequential
        + IndexLockProvider<(TenantId, ProjectId), ProjectLockIndex>
        + FailedIndexingProvider
        + Sync,
>(
    max_concurrent_limit: u64,
    backend: SearchIndexBackend,
    repo: Arc<Repository>,
    indexer: &Indexer<Search>,
    project: &ProjectReturn,
    safe_sequence: i64,
) -> Result<usize, IndexingWorkerError> {
    let tx = repo
        .transaction(false)
        .await
        .map_err(IndexingWorkerError::from)?;
    let res = index_project_next_sequence(
        max_concurrent_limit,
        backend,
        indexer,
        &tx,
        project,
        safe_sequence,
    )
    .await;

    match res {
        Ok(res) => {
            tx.commit().await?;
            Ok(res)
        }
        Err(e) => {
            if let Err(rollback_err) = tx.rollback().await {
                tracing::error!(
                    "Failed to roll back transaction for tenant '{}' project '{}' (original error: '{:?}'): '{:?}'",
                    project.tenant,
                    project.project.as_ref(),
                    e,
                    rollback_err
                );
                return Err(rollback_err.into());
            }
            Err(e)
        }
    }
}

/// Indexes every project up to `safe_sequence`. A project is read and its task
/// spawned only once a permit of `semaphore` is free, so however many projects
/// there are, at most that many are in flight and one page of them is held,
/// and a slow project holds one permit while the others move on through the
/// pages. Returns how many projects there were and the rows handed to the
/// search engine across all of them; zero rows means every project was
/// already caught up to the watermark (or locked by another worker). A failed
/// page read is returned once the projects already started have finished.
async fn index_all_projects(
    repo: &Arc<PGConnection>,
    indexer: &Arc<Indexer<SearchEngineBackend>>,
    semaphore: &Arc<Semaphore>,
    max_concurrent_limit: u64,
    backend: SearchIndexBackend,
    safe_sequence: i64,
    page_size: u64,
) -> Result<(usize, usize), OperationOutcomeError> {
    let mut pages = ProjectPages::new(page_size);
    let mut in_flight = JoinSet::new();
    let mut projects = 0usize;
    let mut fetched = 0usize;

    let read = loop {
        let Ok(permit) = semaphore.clone().acquire_owned().await else {
            tracing::warn!("Project semaphore closed; ending the indexing pass early.");
            break Ok(());
        };
        let project = match pages.next(repo).await {
            Ok(Some(project)) => project,
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        };
        projects += 1;
        in_flight.spawn(index_one_project(
            project,
            permit,
            repo.clone(),
            indexer.clone(),
            max_concurrent_limit,
            backend,
            safe_sequence,
        ));
        // Collect finished projects as we go, so the set holds little more
        // than the projects in flight.
        while let Some(joined) = in_flight.try_join_next() {
            fetched += rows_fetched(joined);
        }
    };

    while let Some(joined) = in_flight.join_next().await {
        fetched += rows_fetched(joined);
    }
    read.map(|()| (projects, fetched))
}

/// The rows a project's indexing task handed to the search engine, or zero
/// if it panicked, which is logged.
fn rows_fetched(joined: Result<usize, JoinError>) -> usize {
    joined.unwrap_or_else(|join_error| {
        tracing::error!("Project indexing task panicked: '{:?}'", join_error);
        0
    })
}

/// Indexes one project up to `safe_sequence`, holding `_permit` until it is
/// done, and returns the rows handed to the search engine (zero on failure,
/// which is logged).
async fn index_one_project(
    project: ProjectReturn,
    _permit: OwnedSemaphorePermit,
    repo: Arc<PGConnection>,
    indexer: Arc<Indexer<SearchEngineBackend>>,
    max_concurrent_limit: u64,
    backend: SearchIndexBackend,
    safe_sequence: i64,
) -> usize {
    tracing::trace!(
        "Indexing tenant: '{}' project: '{}'",
        &project.tenant,
        project.project.as_ref()
    );

    // Boxed: the search engine's indexing future is large, and this one is
    // spawned per project.
    let result = Box::pin(index_for_project(
        max_concurrent_limit,
        backend,
        repo,
        &indexer,
        &project,
        safe_sequence,
    ))
    .await;

    match result {
        Ok(fetched) => fetched,
        Err(error) => {
            tracing::error!(
                "Failed to index tenant: '{}' project: '{}' cause: '{:?}'",
                &project.tenant,
                project.project.as_ref(),
                error
            );
            0
        }
    }
}

/// Default `poll_interval_ms`: short enough that a write is searchable within
/// one poll of the `TestScript` runner's 100 ms wait, long enough to cap idle
/// polling (and with it the watermark scans) at ten passes a second.
const DEFAULT_POLL_INTERVAL_MS: u64 = 100;

pub struct IndexingWorker {
    max_concurrent_limit: Option<u64>,
    tenant_concurrency: Option<u64>,
    poll_interval: Duration,
    running: Arc<tokio::sync::Mutex<bool>>,
    repo: Arc<PGConnection>,
    indexer: Arc<Indexer<SearchEngineBackend>>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct WorkerEnvironment {
    pub max_concurrent_limit: Option<u64>,
    /// Maximum number of projects indexed concurrently within one poll.
    /// Field name kept as `tenant_concurrency` for config compatibility -
    /// locking moved from tenant- to project-level, but this still bounds
    /// the same underlying semaphore.
    pub tenant_concurrency: Option<u64>,
    /// How long a pass sleeps before polling again when no project had
    /// anything new to index. Bounds the idle poll rate, and with it the
    /// `max_safe_seq` watermark scans; passes that found rows run back to
    /// back.
    pub poll_interval_ms: Option<u64>,
    pub repo: RepoConfig,
    pub search: SearchConfig,
}

impl Default for WorkerEnvironment {
    fn default() -> Self {
        Self {
            max_concurrent_limit: Some(1000),
            // Matches `PostgresRepoConfig::default`'s `max_connections`.
            tenant_concurrency: Some(10),
            poll_interval_ms: Some(DEFAULT_POLL_INTERVAL_MS),
            repo: RepoConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

impl IndexingWorker {
    /// Creates and initializes a new worker.
    ///
    /// This initializes the repository and search engine using the provided
    /// configuration, then waits for the search engine to become available.
    /// The search engine connection is retried up to 5 times, with a 5-second
    /// delay between attempts.
    ///
    /// # Arguments
    ///
    /// * `config` - Shared worker configuration containing the repository,
    ///   search engine, and concurrency settings.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - creating the repository fails.
    /// - creating the search engine fails.
    /// - the search engine remains unavailable after 5 connection attempts.
    ///
    /// # Returns
    ///
    /// Returns an initialized [`Self`] with the repository and search engine
    /// ready for use.
    pub async fn new(config: Arc<WorkerEnvironment>) -> Result<Self, OperationOutcomeError> {
        let repo = create_repo(&config.repo).await?;

        // This worker only writes documents, so it is never allowed to change
        // the index's shape out from under a running server.
        let search_engine =
            haste_fhir_search::config::create_search_engine(&config.search, repo.clone(), false)
                .await?;

        let mut attempts = 0;
        while search_engine.is_connected().await.is_err() && attempts < 5 {
            tracing::error!(
                "{} is not connected, retrying in 5 seconds...",
                search_engine.name()
            );
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            attempts += 1;
        }

        search_engine.is_connected().await?;

        Ok(Self {
            max_concurrent_limit: config.max_concurrent_limit,
            tenant_concurrency: config.tenant_concurrency,
            poll_interval: Duration::from_millis(
                config.poll_interval_ms.unwrap_or(DEFAULT_POLL_INTERVAL_MS),
            ),
            running: Arc::new(tokio::sync::Mutex::new(true)),
            repo,
            indexer: Arc::new(Indexer::new(search_engine)),
        })
    }
}

impl Worker for IndexingWorker {
    async fn run(&self) -> Result<JoinHandle<()>, OperationOutcomeError> {
        let projects_page_size: u64 = 100;

        tracing::info!("Starting indexing worker...");

        let mut k = *TOTAL_INDEXED.lock().await;

        let repo = self.repo.clone();
        let indexer = self.indexer.clone();
        let backend = indexer.engine.lock_kind();
        let running = self.running.clone();
        let max_concurrent_limit = self.max_concurrent_limit.unwrap_or(1000);
        let poll_interval = self.poll_interval;
        // With nothing to poll at all (no projects, or the fetch failed) there
        // is no reason to look again soon.
        let idle_backoff = Duration::from_secs(1);
        let project_semaphore = Arc::new(Semaphore::new(
            usize::try_from(self.tenant_concurrency.unwrap_or(10).max(1)).unwrap_or(usize::MAX),
        ));

        let spawned = tokio::spawn(async move {
            while *running.lock().await {
                // One watermark per pass. It is a property of the sequence, not
                // of a project, and it is the expensive half of a poll (a scan
                // of `pg_locks`), so every project in this pass reads up to the
                // same value.
                let safe_sequence = match repo.max_safe_sequence().await {
                    Ok(safe_sequence) => safe_sequence,
                    Err(error) => {
                        tracing::error!("Failed to read the safe sequence watermark: {:?}", error);
                        tokio::time::sleep(idle_backoff).await;
                        continue;
                    }
                };

                // Every pass polls every project.
                let pass = index_all_projects(
                    &repo,
                    &indexer,
                    &project_semaphore,
                    max_concurrent_limit,
                    backend,
                    safe_sequence,
                    projects_page_size,
                )
                .await;

                // How long to wait before the next pass: `idle_backoff` with
                // nothing to poll (no projects, or the fetch failed), the poll
                // interval when the projects had nothing new, and none at all
                // while rows are flowing.
                let backoff = match pass {
                    Ok((0, _)) => Some(idle_backoff),
                    Ok((_, 0)) => Some(poll_interval),
                    Ok(_) => None,
                    Err(error) => {
                        tracing::error!("Failed to retrieve projects: {:?}", error);
                        Some(idle_backoff)
                    }
                };

                if k != *TOTAL_INDEXED.lock().await {
                    k = *TOTAL_INDEXED.lock().await;
                    tracing::info!("TOTAL INDEXED SO FAR: {}", k);
                }

                if let Some(backoff) = backoff {
                    tokio::time::sleep(backoff).await;
                }
            }
        });

        Ok(spawned)
    }

    async fn stop(&mut self) -> Result<(), OperationOutcomeError> {
        let mut running = self.running.lock().await;
        *running = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::{
        request::{FHIRSearchTypeRequest, SearchRequest},
        url::ParsedParameters,
    };
    use haste_fhir_model::AnyResourceType;
    use haste_fhir_search::{
        pg_search::{PgSearchEngine, search_parameter_resolver::PgIndexSearch},
        project_parameters::ProjectParameterResolver,
    };
    use haste_fhirpath::FPEngine;
    use haste_repository::types::FHIRMethod;
    use sqlx::PgPool;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const TENANT: &str = "tenant";
    const PROJECT: &str = "project";

    /// A `SearchParameter` of the project's own: a Patient's nicknames.
    const NICKNAME: &str = r#"{"resourceType":"SearchParameter","id":"nickname","url":"http://example.org/SearchParameter/nickname","name":"nickname","status":"active","description":"A nickname","code":"nickname","base":["Patient"],"type":"string","expression":"Patient.name.where(use = 'nickname').given"}"#;

    /// A Patient with id `id` that a search for the nickname `Bo` finds.
    fn nicknamed(id: &str) -> String {
        format!(
            r#"{{"resourceType":"Patient","id":"{id}","name":[{{"use":"nickname","given":["Bo"]}}]}}"#
        )
    }

    /// A search engine as a process builds it for Postgres, with a copy of
    /// its own of each project's parameters to search with.
    fn engine(pool: &PgPool) -> Arc<SearchEngineBackend> {
        Arc::new(SearchEngineBackend::Postgres(PgSearchEngine::new(
            Arc::new(ProjectParameterResolver::new(
                PgIndexSearch::new(pool.clone()),
                Arc::new(PGConnection::pool(pool.clone())),
            )),
            Arc::new(FPEngine::new()),
            pool.clone(),
        )))
    }

    /// One process that indexes.
    fn worker(pool: &PgPool) -> Indexer<SearchEngineBackend> {
        Indexer::new(engine(pool))
    }

    /// One poll of the project by `worker`, of at most `rows` rows. Returns
    /// how many it indexed.
    async fn poll(
        worker: &Indexer<SearchEngineBackend>,
        repo: &Arc<PGConnection>,
        rows: u64,
    ) -> usize {
        let project = ProjectReturn {
            tenant: TenantId::new(TENANT.to_string()).unwrap(),
            project: ProjectId::new(PROJECT.to_string()).unwrap(),
            fhir_version: SupportedFHIRVersions::R4,
        };
        let safe_sequence = repo
            .max_safe_sequence()
            .await
            .expect("the watermark is read");
        index_for_project(
            rows,
            worker.engine.lock_kind(),
            repo.clone(),
            worker,
            &project,
            safe_sequence,
        )
        .await
        .expect("the project is indexed")
    }

    /// The project, in a database that holds the repository's tables and the
    /// PG search index's.
    async fn project_with_a_search_index(pool: &PgPool) -> sqlx::Result<()> {
        let mut search = sqlx::migrate!("../migrations/sql/search");
        search.dangerous_set_table_name("_sqlx_search_migrations");
        search.run(pool).await?;

        sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
            .bind(TENANT)
            .execute(pool)
            .await?;
        sqlx::query("INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4')")
            .bind(TENANT)
            .bind(PROJECT)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Writes `resource` to the project as a version of its own.
    async fn write(pool: &PgPool, method: FHIRMethod, resource: &str) -> sqlx::Result<()> {
        static VERSIONS: AtomicUsize = AtomicUsize::new(0);
        let version = format!("version-{}", VERSIONS.fetch_add(1, Ordering::Relaxed));

        sqlx::query(
            r"
                INSERT INTO resources
                    (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
                VALUES (
                    $1, $2, 'test', 'Membership', 'r4',
                    $3::jsonb || jsonb_build_object('meta', jsonb_build_object('versionId', $4::text, 'lastUpdated', '2026-01-01T00:00:00Z')),
                    'POST', $5
                )
            ",
        )
        .bind(TENANT)
        .bind(PROJECT)
        .bind(resource)
        .bind(version)
        .bind(method)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// How many Patients a server's search for the nickname `Bo` finds.
    async fn found_by_nickname(pool: &PgPool) -> usize {
        engine(pool)
            .search(
                &SupportedFHIRVersions::R4,
                &TenantId::new(TENANT.to_string()).unwrap(),
                &ProjectId::new(PROJECT.to_string()).unwrap(),
                &SearchRequest::Type(FHIRSearchTypeRequest {
                    resource_type: AnyResourceType::Patient,
                    parameters: ParsedParameters::try_from("nickname=Bo&_count=100")
                        .expect("parses"),
                }),
                None,
            )
            .await
            .expect("the project has the parameter")
            .entries
            .len()
    }

    /// Three processes index one project. Each has indexed it before one of
    /// them indexes a new `SearchParameter`; the other two then index 40
    /// Patients it matches, taking turns. A search by it finds all 40: each
    /// was indexed with the parameter, whichever process indexed it. With
    /// each process indexing from a copy of the parameters it kept for
    /// minutes, the two that had not indexed the parameter left it out.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn three_workers_index_with_a_parameter_one_of_them_indexed(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        project_with_a_search_index(&pool).await?;
        let repo = Arc::new(PGConnection::pool(pool.clone()));
        let workers = [worker(&pool), worker(&pool), worker(&pool)];

        for (n, worker) in workers.iter().enumerate() {
            write(&pool, FHIRMethod::Create, &nicknamed(&format!("early-{n}"))).await?;
            assert_eq!(poll(worker, &repo, 1000).await, 1);
        }

        write(&pool, FHIRMethod::Create, NICKNAME).await?;
        assert_eq!(poll(&workers[0], &repo, 1000).await, 1);

        for batch in 0..10 {
            for n in 0..4 {
                write(
                    &pool,
                    FHIRMethod::Create,
                    &nicknamed(&format!("late-{batch}-{n}")),
                )
                .await?;
            }
            assert_eq!(poll(&workers[1 + batch % 2], &repo, 1000).await, 4);
        }

        // The three written before the parameter were indexed without it.
        assert_eq!(found_by_nickname(&pool).await, 40);
        Ok(())
    }

    /// A process new to a project indexes a batch that holds a new
    /// `SearchParameter` with it: the Patients written after it, and the one
    /// written before it in the same batch.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_batch_is_indexed_with_the_parameter_it_holds(pool: PgPool) -> sqlx::Result<()> {
        project_with_a_search_index(&pool).await?;
        let repo = Arc::new(PGConnection::pool(pool.clone()));

        write(&pool, FHIRMethod::Create, &nicknamed("before")).await?;
        write(&pool, FHIRMethod::Create, NICKNAME).await?;
        for n in 0..5 {
            write(&pool, FHIRMethod::Create, &nicknamed(&format!("after-{n}"))).await?;
        }
        assert_eq!(poll(&worker(&pool), &repo, 1000).await, 7);

        assert_eq!(found_by_nickname(&pool).await, 6);
        Ok(())
    }

    /// A worker that indexes a project a few rows at a time takes a new
    /// `SearchParameter` from the batch that holds it: the Patients of that
    /// batch and of every later one are found by it, the ones it indexed
    /// before are not.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_worker_takes_a_parameter_from_the_batch_that_holds_it(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        project_with_a_search_index(&pool).await?;
        let repo = Arc::new(PGConnection::pool(pool.clone()));
        let worker = worker(&pool);

        for n in 0..4 {
            write(
                &pool,
                FHIRMethod::Create,
                &nicknamed(&format!("before-{n}")),
            )
            .await?;
        }
        assert_eq!(poll(&worker, &repo, 3).await, 3);

        write(&pool, FHIRMethod::Create, NICKNAME).await?;
        for n in 0..5 {
            write(&pool, FHIRMethod::Create, &nicknamed(&format!("after-{n}"))).await?;
        }
        // The fourth Patient, the parameter and one Patient after it.
        assert_eq!(poll(&worker, &repo, 3).await, 3);
        assert_eq!(poll(&worker, &repo, 3).await, 3);
        assert_eq!(poll(&worker, &repo, 3).await, 1);
        assert_eq!(poll(&worker, &repo, 3).await, 0);

        // `before-3` shares a batch with the parameter.
        assert_eq!(found_by_nickname(&pool).await, 6);
        Ok(())
    }

    /// A parameter one process indexed the delete of is no longer indexed
    /// with by another: a Patient written after the delete has no value for
    /// it, so once the parameter is created again a search by it finds only
    /// the Patients written since.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_worker_stops_indexing_with_a_parameter_another_indexed_the_delete_of(
        pool: PgPool,
    ) -> sqlx::Result<()> {
        project_with_a_search_index(&pool).await?;
        let repo = Arc::new(PGConnection::pool(pool.clone()));
        let workers = [worker(&pool), worker(&pool)];

        write(&pool, FHIRMethod::Create, NICKNAME).await?;
        write(&pool, FHIRMethod::Create, &nicknamed("with")).await?;
        assert_eq!(poll(&workers[1], &repo, 1000).await, 2);
        assert_eq!(found_by_nickname(&pool).await, 1);

        write(&pool, FHIRMethod::Delete, NICKNAME).await?;
        assert_eq!(poll(&workers[0], &repo, 1000).await, 1);
        write(&pool, FHIRMethod::Create, &nicknamed("without")).await?;
        assert_eq!(poll(&workers[1], &repo, 1000).await, 1);

        write(&pool, FHIRMethod::Create, NICKNAME).await?;
        assert_eq!(poll(&workers[0], &repo, 1000).await, 1);
        write(&pool, FHIRMethod::Create, &nicknamed("again")).await?;
        assert_eq!(poll(&workers[1], &repo, 1000).await, 1);

        assert_eq!(found_by_nickname(&pool).await, 2);
        Ok(())
    }

    /// Walks `pages` to the end, as a pass does.
    async fn rest_of(pages: &mut ProjectPages, repo: &PGConnection) -> Vec<(String, String)> {
        let mut returned = Vec::new();
        while let Some(project) = pages.next(repo).await.expect("projects are read") {
            assert_eq!(project.fhir_version, SupportedFHIRVersions::R4);
            returned.push((
                project.tenant.as_ref().to_owned(),
                project.project.as_ref().to_owned(),
            ));
        }
        returned
    }

    /// Every project comes back once, in key order, whether the last page is
    /// short, exactly full or the only one. The worker used to read only the
    /// newest page, so projects past the first page were never indexed.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn project_pages_return_every_project_once(pool: PgPool) -> sqlx::Result<()> {
        sqlx::query("INSERT INTO tenants (id) VALUES ('tenant-a'), ('tenant-b')")
            .execute(&pool)
            .await?;
        // One statement, so these projects all share one `created_at`.
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version)
             SELECT tenant, 'project-' || n, 'r4'
             FROM unnest(ARRAY['tenant-a', 'tenant-b']) AS tenant, generate_series(1, 6) AS n",
        )
        .execute(&pool)
        .await?;
        let expected: Vec<(String, String)> =
            sqlx::query_as("SELECT tenant, id FROM projects ORDER BY tenant, id")
                .fetch_all(&pool)
                .await?;

        let repo = PGConnection::pool(pool.clone());
        let total = expected.len() as u64;
        for page_size in [1, 4, total - 1, total, total + 1] {
            let mut pages = ProjectPages::new(page_size);
            assert_eq!(
                rest_of(&mut pages, &repo).await,
                expected,
                "page size {page_size}"
            );
            assert!(
                pages
                    .next(&repo)
                    .await
                    .expect("projects are read")
                    .is_none(),
                "page size {page_size}"
            );
        }

        sqlx::query("DELETE FROM projects").execute(&pool).await?;
        let mut pages = ProjectPages::new(4);
        assert!(rest_of(&mut pages, &repo).await.is_empty());
        Ok(())
    }

    /// A page is read only once the one before has been handed out, so a
    /// project created mid-pass after the pages read so far is still polled
    /// in that pass.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn project_pages_read_each_page_when_needed(pool: PgPool) -> sqlx::Result<()> {
        sqlx::query("INSERT INTO tenants (id) VALUES ('tenant-a'), ('tenant-b')")
            .execute(&pool)
            .await?;
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version)
             SELECT 'tenant-a', 'project-' || n, 'r4' FROM generate_series(1, 6) AS n",
        )
        .execute(&pool)
        .await?;

        let repo = PGConnection::pool(pool.clone());
        let mut pages = ProjectPages::new(4);
        let first = pages
            .next(&repo)
            .await
            .expect("projects are read")
            .expect("there are projects");
        sqlx::query(
            "INSERT INTO projects (tenant, id, fhir_version) VALUES ('tenant-b', 'late', 'r4')",
        )
        .execute(&pool)
        .await?;

        let mut returned = vec![(
            first.tenant.as_ref().to_owned(),
            first.project.as_ref().to_owned(),
        )];
        returned.extend(rest_of(&mut pages, &repo).await);
        let expected: Vec<(String, String)> =
            sqlx::query_as("SELECT tenant, id FROM projects ORDER BY tenant, id")
                .fetch_all(&pool)
                .await?;
        assert_eq!(returned, expected);
        assert_eq!(
            returned.last(),
            Some(&("tenant-b".to_owned(), "late".to_owned()))
        );
        Ok(())
    }
}
