use std::{str::FromStr, sync::Arc};

use haste_fhir_client::{request::SearchRequest, url::ParsedParameters};
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, PerRelease, Resource, terminology::IssueType,
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    config::pool_options,
    types::{FHIRMethod, SupportedFHIRVersions},
};
use sqlx::{Pool, Postgres, postgres::PgConnectOptions};

use crate::search_parameter_cardinality;
use crate::{
    AnyOf, IndexOutcome, IndexResource, ParameterLevel, ResolvedParameter, SearchEngine,
    SearchOptions, SearchParameterResolve, SearchReturn,
    elastic_search::is_mapped_search_parameter_type,
    indexing_conversion::{self, InsertableIndex},
    memory::{SearchParametersIndex, system_parameters},
    pg_search::schema::{SchemaRegistry, generate_schemas},
};

mod indexing;
pub mod keys;
pub mod migration;
pub mod schema;
mod search;
pub mod search_parameter_resolver;

#[derive(OperationOutcomeError, Debug)]
pub enum PgSearchError {
    #[fatal(
        code = "exception",
        diagnostic = "Failed to evaluate fhirpath expression."
    )]
    FHIRPathError(#[from] haste_fhirpath::FHIRPathError),
    #[fatal(
        code = "exception",
        diagnostic = "PG search does not support the fhir method: '{arg0:?}'"
    )]
    UnsupportedFHIRMethod(FHIRMethod),
    #[fatal(code = "exception", diagnostic = "PG search database error.")]
    SqlxError(String),
}

impl From<sqlx::Error> for PgSearchError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "PG search database error");
        PgSearchError::SqlxError(e.to_string())
    }
}

/// [`SearchEngine`] backed by PostgreSQL. A thin handle: the work is done by
/// the free functions in `search`, `indexing` and [`migration`].
#[derive(Clone)]
pub struct PgSearchEngine<SearchParameterResolver: SearchParameterResolve + 'static> {
    parameter_resolver: Arc<SearchParameterResolver>,
    fp_engine: Arc<FPEngine>,
    pool: Pool<Postgres>,
}

/// The schema of every release, each built the first time it is asked for:
/// building one walks every `SearchParameter` the release embeds.
static SCHEMA_REGISTRIES: PerRelease<Arc<SchemaRegistry>> = PerRelease::new();

/// The tables that hold `release`'s search index. Built from the same system
/// parameters the migration uses, so the two agree. A project is searched and
/// indexed in the tables of its own release, and a type name is read as one
/// of that release's.
pub(crate) fn schema_registry(release: FHIRRelease) -> &'static Arc<SchemaRegistry> {
    SCHEMA_REGISTRIES.get_or_init(release, || {
        Arc::new(generate_schemas(
            release,
            &system_parameters(release).all_parameters(),
        ))
    })
}

impl<Resolver: SearchParameterResolve + 'static> PgSearchEngine<Resolver> {
    pub fn new(
        parameter_resolver: Arc<Resolver>,
        fp_engine: Arc<FPEngine>,
        pool: Pool<Postgres>,
    ) -> Self {
        PgSearchEngine {
            parameter_resolver,
            fp_engine,
            pool,
        }
    }

    /// Checks the search database responds, for startup waits.
    ///
    /// # Errors
    ///
    /// Returns an error if the pool cannot run a statement.
    pub async fn is_connected(&self) -> Result<(), OperationOutcomeError> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(|e| {
                tracing::error!(error = %e, "PG search database is not reachable");
                OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "Search database is not reachable.".to_string(),
                )
            })
    }
}

/// The session setting that decides whether a prepared statement is planned
/// with its bind values.
const PLAN_CACHE_MODE: &str = "plan_cache_mode";

/// The session setting that lets Postgres compile a statement with LLVM.
const JIT: &str = "jit";

/// The session setting that caps the workers a parallel scan starts.
const PARALLEL_WORKERS: &str = "max_parallel_workers_per_gather";

/// What the search pool's sessions run with, unless the URL's `options` name
/// the setting themselves.
const SEARCH_SESSION_SETTINGS: [(&str, &str); 3] = [
    (PLAN_CACHE_MODE, "force_custom_plan"),
    (JIT, "off"),
    (PARALLEL_WORKERS, "0"),
];

/// Creates the search index's own connection pool.
///
/// # Errors
///
/// Returns an error if the URL does not parse or the first connection cannot
/// be opened.
pub async fn create_pg_search_pool(
    database_url: &str,
    max_connections: u32,
) -> Result<Pool<Postgres>, OperationOutcomeError> {
    let pool_failed = |e: sqlx::Error| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            format!("Failed to create PG search database pool: {e}"),
        )
    };

    pool_options(max_connections)
        .connect_with(search_connect_options(database_url).map_err(pool_failed)?)
        .await
        .map_err(pool_failed)
}

/// Connection options for the search pool: the URL's, plus
/// `plan_cache_mode = force_custom_plan`, `jit = off` and
/// `max_parallel_workers_per_gather = 0`.
///
/// Postgres otherwise moves a prepared statement to one generic plan from its
/// sixth execution. That plan cannot see the bind values, and a search's plan
/// depends on them: the shared tables' statistics are per parameter value, and
/// a prefix `LIKE` reaches its index only when the pattern is known.
///
/// JIT compiles a statement whose estimated cost is high, on every execution.
/// A search with a `_sort` on a repeating parameter is costed that high (a
/// subquery per matching row) and then spends more time being compiled than
/// running: searches are short lookups, with nothing for compiled expressions
/// to pay back.
///
/// A page stops at its first rows. Postgres still plans it as a parallel scan
/// whenever it expects fewer matches than the page holds, and starting a
/// worker takes longer than reading the page. So a session starts none, and a
/// count, which reads every match, allows them again for itself.
///
/// A URL whose `options` set the mode, any `jit` setting or the workers keeps
/// its own.
fn search_connect_options(database_url: &str) -> Result<PgConnectOptions, sqlx::Error> {
    let options = PgConnectOptions::from_str(database_url)?;
    let unset: Vec<_> = SEARCH_SESSION_SETTINGS
        .into_iter()
        .filter(|(setting, _)| {
            !options
                .get_options()
                .is_some_and(|set| set.contains(setting))
        })
        .collect();

    Ok(if unset.is_empty() {
        options
    } else {
        options.options(unset)
    })
}

/// One resource's evaluated search values, split by storage.
#[derive(Default)]
pub(crate) struct ResourceSearchIndex {
    /// Singular system parameters, keyed by `code`: type table or anchor
    /// columns.
    pub system_entries: Vec<(String, InsertableIndex)>,
    /// Possibly repeating parameters, keyed by URL: shared-table rows.
    pub dynamic_entries: Vec<(String, InsertableIndex)>,
}

/// Evaluates each parameter's `FHIRPath` expression against `resource` and
/// splits the results by where they are stored.
pub(crate) async fn resource_to_search_index(
    fp_engine: Arc<FPEngine>,
    release: FHIRRelease,
    parameters: &[ResolvedParameter],
    expressions: &[Option<Arc<str>>],
    resource: &Resource,
    resource_type: &str,
) -> Result<ResourceSearchIndex, OperationOutcomeError> {
    let mut index = ResourceSearchIndex::default();

    for ((param, url), expression) in parameters
        .iter()
        .zip(expressions)
        .filter_map(|(param, expression)| Some((indexable(param)?, expression)))
    {
        // `None`: the expression selects nothing, but the parameter still gets
        // its empty entry.
        let insertable = if let Some(expression) = expression {
            let evaluated = fp_engine
                .evaluate(expression, vec![resource])
                .await
                .map_err(|e| {
                    tracing::error!(
                        "Failed to evaluate FHIRPath expression: '{}' for resource.",
                        expression,
                    );
                    PgSearchError::from(e)
                })?;
            indexing_conversion::to_insertable_index(
                release,
                param,
                &evaluated.iter().collect::<Vec<_>>(),
            )?
        } else {
            indexing_conversion::to_insertable_index(release, param, &[])?
        };

        // Cardinality, not level, decides the destination: a column only
        // exists where a second value is impossible.
        match param.level {
            ParameterLevel::System
                if search_parameter_cardinality::is_single_valued(release, url, resource_type) =>
            {
                if let Some(code) = param.search_parameter.code.value.as_ref() {
                    index.system_entries.push((code.clone(), insertable));
                }
            }
            ParameterLevel::System | ParameterLevel::Project => {
                index.dynamic_entries.push((url.clone(), insertable));
            }
        }
    }

    Ok(index)
}

/// `(parameter, url)` for a parameter that can be stored: it has an
/// expression and a URL, and a mapped type (not composite or special).
fn indexable(param: &ResolvedParameter) -> Option<(&ResolvedParameter, &String)> {
    let search_parameter = &param.search_parameter;
    search_parameter.expression.as_ref()?.value.as_ref()?;
    let url = search_parameter.url.value.as_ref()?;

    is_mapped_search_parameter_type(&search_parameter.type_).then_some((param, url))
}

impl<SearchParameterResolver: SearchParameterResolve> SearchEngine
    for PgSearchEngine<SearchParameterResolver>
{
    async fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        search::execute_search(
            &self.pool,
            self.parameter_resolver.clone(),
            schema_registry(fhir_version.release()),
            tenant,
            project,
            search_request,
            options.as_ref(),
        )
        .await
    }

    async fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        search::plan_filter(
            &self.parameter_resolver,
            schema_registry(fhir_version.release()),
            tenant,
            project,
            resource_type,
            filter,
        )
        .await
        .map(drop)
    }

    async fn read_through(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        parameters: &ParsedParameters,
    ) -> Result<Vec<AnyResourceType>, OperationOutcomeError> {
        search::read_through(
            &self.parameter_resolver,
            schema_registry(fhir_version.release()),
            tenant,
            project,
            resource_type,
            parameters,
        )
        .await
    }

    async fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        // The batch commits before this returns, so it is searchable at once.
        indexing::index_resources(
            &self.pool,
            own_parameters,
            schema_registry(fhir_version.release()),
            self.fp_engine.clone(),
            resources,
        )
        .await
    }

    async fn forget_deletes(
        &self,
        remembered_for: std::time::Duration,
    ) -> Result<u64, OperationOutcomeError> {
        indexing::forget_deletes(&self.pool, remembered_for).await
    }

    /// The engine changes nothing: the PG search schema is sqlx migrations,
    /// which `haste-migrations` holds and `admin migrate search` applies.
    /// This checks the database has what they create.
    async fn migrate(
        &self,
        _fhir_version: &SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        migration::check(&self.pool).await
    }
}

#[cfg(test)]
mod registry_tests {
    use super::{FHIRRelease, schema_registry};

    /// Each release has the schema of its own parameters, in tables named
    /// for it.
    #[test]
    fn a_release_has_its_own_registry() {
        for release in FHIRRelease::ALL {
            let registry = schema_registry(*release);

            assert_eq!(registry.release, *release);
            assert_eq!(
                registry.anchor.table_name,
                format!("{}_resource_idx", release.name())
            );
        }
        assert!(
            schema_registry(FHIRRelease::R4)
                .schemas
                .contains_key("Patient")
        );
    }
}

#[cfg(test)]
mod connect_option_tests {
    use super::search_connect_options;

    /// A URL that sets a setting keeps its own value for it.
    #[test]
    fn the_search_pool_sets_what_the_url_leaves_unset() {
        let options_of = |url: &str| {
            search_connect_options(url)
                .expect("the URL parses")
                .get_options()
                .unwrap_or_default()
                .to_string()
        };

        let default = options_of("postgres://u:p@localhost/search");
        assert!(default.contains("jit=off"), "{default}");
        assert!(
            default.contains("plan_cache_mode=force_custom_plan"),
            "{default}"
        );

        let own_jit = options_of("postgres://u:p@localhost/search?options=-c%20jit%3Don");
        assert!(
            own_jit.contains("jit=on") && !own_jit.contains("jit=off"),
            "{own_jit}"
        );
        assert!(
            own_jit.contains("plan_cache_mode=force_custom_plan"),
            "{own_jit}"
        );

        let own_mode =
            options_of("postgres://u:p@localhost/search?options=-c%20plan_cache_mode%3Dauto");
        assert!(
            own_mode.contains("plan_cache_mode=auto")
                && !own_mode.contains("force_custom_plan")
                && own_mode.contains("jit=off"),
            "{own_mode}"
        );

        assert!(
            default.contains("max_parallel_workers_per_gather=0"),
            "{default}"
        );
        let own_workers = options_of(
            "postgres://u:p@localhost/search?options=-c%20max_parallel_workers_per_gather%3D4",
        );
        assert!(
            own_workers.contains("max_parallel_workers_per_gather=4")
                && !own_workers.contains("max_parallel_workers_per_gather=0"),
            "{own_workers}"
        );
    }
}
