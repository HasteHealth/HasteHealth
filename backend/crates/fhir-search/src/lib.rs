use std::sync::Arc;

use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter, ParsedParameters},
};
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
pub mod extraction;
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllOf(pub Vec<Parameter>);

/// Branches a resource must match at least one of. Empty matches nothing.
/// The server writes it on the caller's behalf, as one side of an
/// [`AccessFilter`]; it never comes from a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// The rows of one resource type a request may read on the caller's behalf:
/// those that match one of [`permit`](AccessFilter::permit)'s branches and
/// none of [`deny`](AccessFilter::deny)'s. The server adds one for whatever
/// narrows the type for the caller: a `patient/` scope that confines it to
/// one compartment, a granular scope, an access policy. It never comes from
/// a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessFilter {
    pub resource_type: AnyResourceType,
    /// `None` lets every row of the type through; an empty filter, none.
    pub permit: Option<AnyOf>,
    /// Empty hides nothing.
    pub deny: AnyOf,
}

impl AccessFilter {
    /// The rows of `resource_type` that match one of `permit`'s branches.
    #[must_use]
    pub fn permitting(resource_type: AnyResourceType, permit: AnyOf) -> Self {
        AccessFilter {
            resource_type,
            permit: Some(permit),
            deny: AnyOf(Vec::new()),
        }
    }

    /// Whether it lets no row of its type through.
    #[must_use]
    pub fn matches_nothing(&self) -> bool {
        self.permit
            .as_ref()
            .is_some_and(|permit| permit.0.is_empty())
    }

    /// The entries for `resource_type` among `access_filters`: a row of the
    /// type is read only if it passes every one. None when it is not narrowed.
    pub fn of<'a>(
        access_filters: &'a [AccessFilter],
        resource_type: &'a AnyResourceType,
    ) -> impl Iterator<Item = &'a AccessFilter> {
        access_filters
            .iter()
            .filter(move |filter| filter.resource_type == *resource_type)
    }
}

#[derive(Debug, Default)]
pub struct SearchOptions {
    pub count_limit: Option<u64>,
    /// Everything that narrows the search on the caller's behalf. For each
    /// type listed, the rows of it the search may read: those it returns,
    /// those a chained parameter of its own is followed into, and the
    /// `List`s its `_list` names. A type not listed is not narrowed; one
    /// listed more than once is held to every entry. Applied in the query,
    /// so totals and paging count only these rows, and a row outside them
    /// matches nothing where the search reads through it, as if it were not
    /// there.
    pub access_filters: Arc<[AccessFilter]>,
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

    /// The resource types a search of `resource_type` by `parameters` reads
    /// besides the rows it returns: the type each link of a chained parameter
    /// is followed into, and `List` for `_list`. Nothing is run. The server
    /// asks before it searches for a caller who may not search every type,
    /// since what a search returns says something of the rows it read: it
    /// refuses the search when the caller may search one of them not at all,
    /// and otherwise searches with the rows of each the caller may see
    /// ([`SearchOptions::access_filters`]).
    ///
    /// A backend that names a type here reads only those rows of it. One that
    /// reads no other type's rows keeps this default, which refuses the
    /// parameters that would have it read some.
    ///
    /// # Errors
    ///
    /// A chained parameter does not resolve as a search would resolve it, or
    /// this backend follows no chain.
    fn read_through(
        &self,
        _fhir_version: &SupportedFHIRVersions,
        _tenant: &TenantId,
        _project: &ProjectId,
        _resource_type: Option<&AnyResourceType>,
        parameters: &ParsedParameters,
    ) -> impl Future<Output = Result<Vec<AnyResourceType>, OperationOutcomeError>> + Send {
        let unread = parameters
            .parameters()
            .iter()
            .find_map(|parameter| match parameter {
                ParsedParameter::Resource(parameter)
                    if parameter.is_chained() || parameter.name == "_list" =>
                {
                    Some(parameter.key())
                }
                ParsedParameter::Resource(_) | ParsedParameter::Result(_) => None,
            });
        std::future::ready(match unread {
            None => Ok(Vec::new()),
            Some(key) => Err(query::QueryBuildError::UnsupportedParameter(format!(
                "'{key}' reads another resource type, which this backend does not"
            ))
            .into()),
        })
    }

    /// Indexes `resources`, which are one project's, with the parameters of
    /// its release and with `own_parameters`: the project's own
    /// `SearchParameter`s as of these rows, which
    /// [`ParametersByProject::of_batch`](project_parameters::ParametersByProject::of_batch)
    /// reads from the repository. `None`: it has none.
    ///
    /// A write that comes late or out of order leaves the index as it is,
    /// and counts as indexed. An index holds each resource at the sequence
    /// of the row it was last written from, a deleted resource included, and
    /// writes a row only at that sequence or a later one. So a version or a
    /// delete older than what is indexed is not written, whichever worker
    /// sends it and however many write at once; the same version is written
    /// again. A delete is remembered for a while and not for good: see
    /// [`SearchEngine::forget_deletes`].
    fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> impl Future<Output = Result<IndexOutcome, OperationOutcomeError>> + Send;

    /// Forgets the deletes the index has remembered for longer than
    /// `remembered_for`, and returns how many.
    ///
    /// An index remembers a delete so that a version of the resource written
    /// before it, arriving after it, is not indexed. Nothing bounds how late
    /// a write can be, so a version that arrives after its resource's delete
    /// is forgotten is indexed: `remembered_for` is how late a write may be
    /// and still be refused. The Postgres index keeps a row for each
    /// remembered delete, which this removes. Elasticsearch forgets by
    /// itself, after its indexes' `index.gc_deletes`.
    fn forget_deletes(
        &self,
        remembered_for: std::time::Duration,
    ) -> impl Future<Output = Result<u64, OperationOutcomeError>> + Send;

    fn migrate(
        &self,
        fhir_version: &SupportedFHIRVersions,
    ) -> impl Future<Output = Result<(), haste_fhir_operation_error::OperationOutcomeError>> + Send;
}
