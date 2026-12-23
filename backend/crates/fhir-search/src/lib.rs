use std::sync::Arc;

use haste_fhir_client::{request::SearchRequest, url::Parameter};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, views::SearchParameterView};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use serde::Deserialize;

use crate::memory::SearchParametersIndex;

pub mod config;
pub mod elastic_search;
#[doc(hidden)]
pub mod expression_branches;
pub mod indexing_conversion;
pub mod memory;
pub mod pg_search;
pub mod project_parameters;
mod query;
pub mod search_parameter_cardinality;
mod search_ranges;

#[cfg(test)]
mod proptests;
#[cfg(test)]
mod tests;

/// The page size of a search that doesn't set `_count`.
pub const DEFAULT_COUNT: u64 = 50;

/// The largest page a search returns, whatever its `_count`. Elasticsearch's
/// `index.max_result_window` defaults to the same 10k.
pub const MAX_COUNT: u64 = 10_000;

/// How many parameters one search sorts by. In Postgres each is a term of the
/// `ORDER BY`, and one on a repeating parameter is a lookup for every matching row.
pub const MAX_SORT_KEYS: usize = 4;

#[derive(Clone)]
pub struct IndexResource {
    pub id: ResourceId,
    pub version_id: VersionId,

    pub tenant: TenantId,
    pub project: ProjectId,

    pub fhir_method: FHIRMethod,
    pub resource_type: AnyResourceType,
    pub resource: Resource,

    /// The repository's write sequence for this version. Versions of one
    /// resource are ordered by it, which is what lets an index refuse to
    /// replace a newer version with an older one replayed after it.
    pub sequence: i64,
}

#[derive(Deserialize, Debug)]
pub struct SearchEntry {
    pub id: ResourceId,
    pub resource_type: AnyResourceType,
    pub version_id: VersionId,
    pub project: ProjectId,
}

pub struct SearchReturn {
    pub total: Option<i64>,
    pub entries: Vec<SearchEntry>,
}

/// Parameters a resource must match every one of: one branch of an [`AnyOf`].
#[derive(Debug, Clone)]
pub struct AllOf(pub Vec<Parameter>);

/// Branches a resource must match at least one of, `ANDed` with the search's
/// own parameters. Empty matches nothing. The server adds it on the caller's
/// behalf (a `patient/` scope confining a search to one compartment, a
/// granular scope narrowing it to the resources its search parameters
/// match); it never comes from a URL.
#[derive(Debug, Clone)]
pub struct AnyOf(pub Vec<AllOf>);

impl AnyOf {
    /// One branch per parameter: a resource matches when it matches any one.
    #[must_use]
    pub fn of_parameters(parameters: Vec<Parameter>) -> Self {
        AnyOf(
            parameters
                .into_iter()
                .map(|parameter| AllOf(vec![parameter]))
                .collect(),
        )
    }
}

/// The rows of one resource type a search may return on the caller's behalf:
/// those that match one of [`permit`](Rows::permit)'s branches and none of
/// [`deny`](Rows::deny)'s. The server adds them for a principal whose access
/// policies constrain the type; they never come from a URL.
#[derive(Debug, Clone)]
pub struct Rows {
    pub resource_type: AnyResourceType,
    /// `None` lets every row of the type through; an empty filter, none.
    pub permit: Option<AnyOf>,
    /// Empty hides nothing.
    pub deny: AnyOf,
}

impl Rows {
    /// Whether it lets no row of its type through.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.permit
            .as_ref()
            .is_some_and(|permit| permit.0.is_empty())
    }

    /// The entry for `resource_type` among `rows`, if it is narrowed.
    #[must_use]
    pub fn of<'a>(rows: &'a [Rows], resource_type: &AnyResourceType) -> Option<&'a Rows> {
        rows.iter()
            .find(|rows| rows.resource_type == *resource_type)
    }
}

#[derive(Debug, Default)]
pub struct SearchOptions {
    pub count_limit: Option<u64>,
    /// Filters added on the caller's behalf; a resource must satisfy every
    /// one of them.
    pub filters: Vec<AnyOf>,
    /// For each type listed, the rows of it the search may return; a type not
    /// listed is not narrowed. A search of one type reads only its own entry,
    /// a search across types every entry. Applied in the query, so totals and
    /// paging count only these rows.
    pub rows: Arc<[Rows]>,
}

#[derive(Clone, Debug)]
pub enum ParameterLevel {
    Project,
    System,
}

#[derive(Clone, Debug)]
pub struct ResolvedParameter {
    #[allow(dead_code)]
    pub level: ParameterLevel,
    pub search_parameter: Arc<SearchParameterView>,
}
impl ResolvedParameter {
    pub fn new(level: ParameterLevel, search_parameter: Arc<SearchParameterView>) -> Self {
        ResolvedParameter {
            level,
            search_parameter,
        }
    }
}

/// The search parameters of a project. `release` is the project's: each
/// release has its own parameters, and a project's own are stored as that
/// release's `SearchParameter`.
pub trait SearchParameterResolve: Send + Sync {
    // Returns all search parameters for the given resource type, if any exist.
    fn by_resource_type(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> + Send;
    // Returns the search parameter for the given resource type and code, if it exists.
    fn by_name(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        code: &str,
    ) -> impl Future<Output = Result<Option<ResolvedParameter>, OperationOutcomeError>> + Send;
    // Returns all search parameters, regardless of resource type.
    fn all(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> + Send;
}

pub struct IndexFailure {
    pub resource: IndexResource,
    pub error: OperationOutcomeError,
}

pub struct IndexOutcome {
    pub succeeded: usize,
    pub failed: Vec<IndexFailure>,
}

/// Why [`SearchEngine::index`] wrote none of a batch: the index has been
/// written to under a later lease of the project's cursor than the batch's,
/// so the batch's worker no longer holds the cursor. It is the source of the
/// error `index` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaseSuperseded {
    /// The epoch of the lease the batch came under.
    pub held: i64,
    /// The highest epoch the index has been written to under.
    pub seen: i64,
}

impl std::fmt::Display for LeaseSuperseded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the search index has been written to under lease epoch {}, later than this batch's {}",
            self.seen, self.held
        )
    }
}

impl std::error::Error for LeaseSuperseded {}

impl LeaseSuperseded {
    /// The lease that superseded a batch's, if that is why `error` was
    /// returned.
    #[must_use]
    pub fn cause_of(error: &OperationOutcomeError) -> Option<Self> {
        error
            .causes()
            .find_map(|cause| cause.downcast_ref::<Self>())
            .copied()
    }
}

impl From<LeaseSuperseded> for OperationOutcomeError {
    fn from(superseded: LeaseSuperseded) -> Self {
        OperationOutcomeError::error(
            haste_fhir_model::terminology::IssueType::conflict(),
            format!("Nothing was indexed: {superseded}."),
        )
        .with_source(superseded)
    }
}

pub trait SearchEngine: Send + Sync {
    fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        projects: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> impl Future<Output = Result<SearchReturn, OperationOutcomeError>> + Send;

    /// Refuses `filter` unless this backend can apply it, from what it
    /// indexes, to a search of `resource_type` in `tenant` and `project`,
    /// which is of `fhir_version`. The filter's query is built as
    /// [`SearchEngine::search`] builds it and not run. An access policy's
    /// constraint is checked this way before the
    /// policy is kept, on the backend that will apply it.
    ///
    /// Stricter than a search in one way: a parameter without an expression
    /// is refused, since nothing is indexed for it and it would match nothing.
    ///
    /// # Errors
    ///
    /// A parameter is not one the type has, it has no expression, or its
    /// modifier, value or chain is one this backend does not search.
    fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> impl Future<Output = Result<(), OperationOutcomeError>> + Send;

    /// Indexes `resources`, which are one project's, with the parameters of
    /// its release and with `own_parameters`: the project's own
    /// `SearchParameter`s as of these rows, which
    /// [`ParametersByProject::of_batch`](project_parameters::ParametersByProject::of_batch)
    /// reads from the repository. `None`: it has none.
    ///
    /// A write that comes late or out of order leaves the index as it is:
    ///
    /// - A version older than the one indexed for its resource is not
    ///   written, and counts as indexed. The same version is written again.
    /// - `lease_epoch` is the epoch of the lease the caller holds on the
    ///   project's cursor. Every claim of a cursor has a higher epoch than
    ///   the claims before it, so a batch under an epoch lower than one the
    ///   index has been written to under comes from a worker that has lost
    ///   the cursor. The Postgres index writes none of such a batch.
    ///   Elasticsearch has no transaction to check an epoch in and relies on
    ///   the versions alone.
    ///
    /// # Errors
    ///
    /// The batch could not be written, or its lease was superseded: then
    /// [`LeaseSuperseded::cause_of`] the error says by which.
    fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
        lease_epoch: i64,
    ) -> impl Future<Output = Result<IndexOutcome, OperationOutcomeError>> + Send;

    fn migrate(
        &self,
        fhir_version: &SupportedFHIRVersions,
    ) -> impl Future<Output = Result<(), haste_fhir_operation_error::OperationOutcomeError>> + Send;
}
