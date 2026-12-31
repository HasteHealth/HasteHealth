//! A search backend over resources held in memory: the ones the server ships
//! rather than stores, which no index holds. Parameters get the semantics the
//! Postgres and Elasticsearch backends give them, `_sort` included; following
//! a chain, which needs the referenced resource, is refused as not supported.
//!
//! A parameter's values on each resource of a type are worked out the first
//! time a search needs them and kept with the resources, so a search after
//! that tests each resource's values without evaluating anything. Evaluating
//! is async, and is done in plain loops: a closure held across an await can't
//! be proven `Send` (rust-lang/rust#102211).
//!
//! A search tests every value it names against every value its resources have
//! for the parameter, so it takes at most [`MAX_VALUES`] values in all, and
//! lets the runtime's other tasks in as it goes over the resources.

mod predicate;
mod sort;

use std::{
    collections::{BTreeMap, HashMap},
    ops::{Deref, Range},
    sync::{Arc, Mutex, PoisonError, RwLock},
};

use crate::{
    AnyOf, IndexOutcome, IndexResource, MAX_COUNT, ResolvedParameter, SearchEngine, SearchEntry,
    SearchOptions, SearchReturn,
    indexing_conversion::{InsertableIndex, to_insertable_index},
    memory::{SearchParametersIndex, system_parameters},
    query::{QueryBuildError, max_count, parse_u64, type_filter, value::Values},
};
use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_reflect::MetaValue;
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use predicate::Predicate;
pub use sort::{Sort, SortValues};
use sort::{SortKey, sort_value};
use tokio::task::coop::consume_budget;

#[derive(OperationOutcomeError, Debug)]
enum MemorySearchError {
    #[fatal(
        code = "exception",
        diagnostic = "Failed to evaluate fhirpath expression."
    )]
    FHIRPath(#[from] haste_fhirpath::FHIRPathError),
}

/// A resource the server ships, borrowed for the program's life, or one
/// indexed while it runs.
#[derive(Clone)]
enum Held {
    Shipped(&'static Resource),
    Indexed(Arc<Resource>),
}

impl Deref for Held {
    type Target = Resource;

    fn deref(&self) -> &Resource {
        match self {
            Held::Shipped(resource) => resource,
            Held::Indexed(resource) => resource,
        }
    }
}

/// A resource and what a search returns for it.
#[derive(Clone)]
struct Stored {
    id: ResourceId,
    version_id: VersionId,
    resource_type: AnyResourceType,
    resource: Held,
}

/// A parameter's values on each resource of one type, in their order.
type Column = Arc<[InsertableIndex]>;

/// The resources, ordered by type then id, and the parameter values worked
/// out on them so far.
struct Snapshot {
    stored: Vec<Stored>,
    /// Each type's span of `stored`.
    spans: BTreeMap<AnyResourceType, Range<usize>>,
    /// By the parameter's address and the type.
    columns: Mutex<HashMap<(usize, AnyResourceType), Column>>,
}

impl Snapshot {
    fn new(mut stored: Vec<Stored>) -> Self {
        stored.sort_unstable_by(|left, right| {
            left.resource_type
                .cmp(&right.resource_type)
                .then_with(|| left.id.as_ref().cmp(right.id.as_ref()))
        });
        let spans = stored
            .chunk_by(|left, right| left.resource_type == right.resource_type)
            .scan(0, |start, run| {
                let span = *start..*start + run.len();
                *start = span.end;
                Some((run[0].resource_type, span))
            })
            .collect();
        Snapshot {
            stored,
            spans,
            columns: Mutex::default(),
        }
    }

    fn position(&self, resource_type: AnyResourceType, id: &str) -> Option<usize> {
        let span = self.spans.get(&resource_type)?;
        self.stored[span.clone()]
            .binary_search_by(|stored| stored.id.as_ref().cmp(id))
            .ok()
            .map(|at| span.start + at)
    }

    /// `definition`'s values on each resource of `resource_type`, at `span`.
    async fn column(
        &self,
        release: FHIRRelease,
        definition: &'static ResolvedParameter,
        resource_type: AnyResourceType,
        span: Range<usize>,
    ) -> Result<Column, OperationOutcomeError> {
        let key = (std::ptr::from_ref(definition).addr(), resource_type);
        if let Some(column) = self.cached(&key) {
            return Ok(column);
        }

        let expression = expression(definition)?;
        let mut values = Vec::with_capacity(span.len());
        for stored in &self.stored[span] {
            let resource: &Resource = &stored.resource;
            let found = FPEngine::new()
                .evaluate(expression, vec![resource])
                .await
                .map_err(MemorySearchError::from)?;
            values.push(to_insertable_index(
                release,
                definition,
                &found.iter().collect::<Vec<_>>(),
            )?);
        }

        // Two searches may work the same column out at once; the first kept wins.
        Ok(self
            .columns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key)
            .or_insert_with(|| values.into())
            .clone())
    }

    fn cached(&self, key: &(usize, AnyResourceType)) -> Option<Column> {
        self.columns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }
}

/// One resource parameter: its definition, from the release's parameter
/// index, which lives for the program, and what its values must satisfy.
struct Criterion<'a> {
    definition: &'static ResolvedParameter,
    predicate: Predicate<'a>,
}

/// What a resource must satisfy: every criterion, and, for each filter the
/// search runs with, every criterion of one of its branches.
struct Criteria<'a> {
    all: Vec<Criterion<'a>>,
    filters: Vec<Vec<Vec<Criterion<'a>>>>,
    /// What the caller may read of each type narrowed: a resource passes
    /// every entry of its type.
    access_filters: Vec<TypeAccessFilter<'a>>,
}

/// [`AccessFilter`](crate::AccessFilter) as criteria on its type.
struct TypeAccessFilter<'a> {
    resource_type: AnyResourceType,
    /// `None` lets every row through.
    permit: Option<Vec<Vec<Criterion<'a>>>>,
    deny: Vec<Vec<Criterion<'a>>>,
}

/// A criterion with its parameter's values on the resources of one type.
struct Bound<'c, 'a> {
    predicate: &'c Predicate<'a>,
    column: Column,
}

/// [`Criteria`] on the resources of one type.
struct BoundCriteria<'c, 'a> {
    all: Vec<Bound<'c, 'a>>,
    filters: Vec<Vec<Vec<Bound<'c, 'a>>>>,
    /// The permit branches of each access filter of the type that has some.
    permits: Vec<Vec<Vec<Bound<'c, 'a>>>>,
    /// The deny branches of every access filter of the type.
    deny: Vec<Vec<Bound<'c, 'a>>>,
}

impl BoundCriteria<'_, '_> {
    /// Whether the type's resource at `at` satisfies the criteria.
    fn hold(&self, at: usize) -> bool {
        every(&self.all, at)
            && self.filters.iter().all(|branches| any(branches, at))
            && self.permits.iter().all(|permit| any(permit, at))
            && !any(&self.deny, at)
    }
}

fn every(bound: &[Bound<'_, '_>], at: usize) -> bool {
    bound
        .iter()
        .all(|bound| bound.predicate.holds(&bound.column[at]))
}

fn any(branches: &[Vec<Bound<'_, '_>>], at: usize) -> bool {
    branches.iter().any(|branch| every(branch, at))
}

/// The page the result parameters select. The total is always known in
/// memory, so `_total` only has its value checked.
struct Page {
    count: u64,
    offset: u64,
    sort: Vec<SortKey>,
}

/// A search's matches: how many, and the page asked for, each as its position
/// and what it sorts by.
struct Found {
    total: usize,
    page: Vec<(usize, SortValues)>,
}

/// A page of matches, with the resources.
pub struct Matches {
    /// How many resources match.
    pub total: u64,
    pub entries: Vec<Match>,
}

/// A resource that matched, and what it sorts by in the search's `_sort`.
pub struct Match {
    pub resource: Resource,
    pub sorted_by: SortValues,
}

/// Resources held at the system level: the same in every tenant and project.
pub struct MemorySearch {
    snapshot: RwLock<Arc<Snapshot>>,
}

impl MemorySearch {
    /// A backend over `resources`. Each is stored as version `1`; one without
    /// an id is left out, since no search could return it.
    #[must_use]
    pub fn new(resources: impl IntoIterator<Item = Resource>) -> Self {
        Self::holding(
            resources
                .into_iter()
                .map(|resource| Held::Indexed(Arc::new(resource))),
        )
    }

    /// A backend over resources the server ships, borrowed rather than copied.
    #[must_use]
    pub fn shipped(resources: impl IntoIterator<Item = &'static Resource>) -> Self {
        Self::holding(resources.into_iter().map(Held::Shipped))
    }

    fn holding(resources: impl Iterator<Item = Held>) -> Self {
        let stored = resources
            .filter_map(|resource| stored(resource, VersionId::new("1".to_string())))
            .collect();
        MemorySearch {
            snapshot: RwLock::new(Arc::new(Snapshot::new(stored))),
        }
    }

    /// A snapshot, so the lock isn't held while expressions evaluate.
    fn snapshot(&self) -> Arc<Snapshot> {
        self.snapshot
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The resource of `resource_type` with `id`.
    #[must_use]
    pub fn read(&self, resource_type: AnyResourceType, id: &str) -> Option<Resource> {
        let snapshot = self.snapshot();
        snapshot
            .position(resource_type, id)
            .map(|at| (*snapshot.stored[at].resource).clone())
    }

    /// The page of matches [`search`](SearchEngine::search) finds, with the
    /// resources and what each sorts by.
    ///
    /// # Errors
    ///
    /// As [`search`](SearchEngine::search).
    pub async fn matches(
        &self,
        fhir_version: &SupportedFHIRVersions,
        request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<Matches, OperationOutcomeError> {
        let snapshot = self.snapshot();
        let found = find(&snapshot, fhir_version.release(), request, options).await?;
        Ok(Matches {
            total: found.total as u64,
            entries: found
                .page
                .into_iter()
                .map(|(at, sorted_by)| Match {
                    resource: (*snapshot.stored[at].resource).clone(),
                    sorted_by,
                })
                .collect(),
        })
    }
}

impl SearchEngine for MemorySearch {
    async fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        _tenant: &TenantId,
        project: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        let snapshot = self.snapshot();
        let found = find(&snapshot, fhir_version.release(), search_request, options).await?;
        Ok(SearchReturn {
            total: Some(i64::try_from(found.total).unwrap_or(i64::MAX)),
            entries: found
                .page
                .into_iter()
                .map(|(at, _)| entry(&snapshot.stored[at], project))
                .collect(),
        })
    }

    /// A filter is checked against the release's search parameters, as a
    /// search here evaluates it: a chain, or a parameter without an
    /// expression, is refused.
    fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> impl Future<Output = Result<(), OperationOutcomeError>> + Send {
        std::future::ready(branches(fhir_version.release(), Some(resource_type), filter).map(drop))
    }

    /// Adds, replaces or removes each resource by type and id. The resources
    /// are system-level, so the tenant and project aren't recorded, and a
    /// search evaluates the release's parameters on them: nothing is
    /// extracted here, with a project's own parameters or any other.
    /// Sequences are not compared: what is held here is written by its one
    /// holder, in order.
    fn index(
        &self,
        _fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        _own_parameters: Option<&SearchParametersIndex>,
    ) -> impl Future<Output = Result<IndexOutcome, OperationOutcomeError>> + Send {
        let succeeded = resources.len();
        {
            let mut current = self
                .snapshot
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let next = indexed(&current.stored, resources);
            *current = Arc::new(Snapshot::new(next));
        }

        std::future::ready(Ok(IndexOutcome {
            succeeded,
            failed: Vec::new(),
        }))
    }

    /// Nothing to forget: a delete removes its resource and is not
    /// remembered.
    fn forget_deletes(
        &self,
        _remembered_for: std::time::Duration,
    ) -> impl Future<Output = Result<u64, OperationOutcomeError>> + Send {
        std::future::ready(Ok(0))
    }

    /// Nothing to migrate: there is no index.
    fn migrate(
        &self,
        _fhir_version: &SupportedFHIRVersions,
    ) -> impl Future<Output = Result<(), OperationOutcomeError>> + Send {
        std::future::ready(Ok(()))
    }
}

/// `resource` stored at `version_id`; `None` for one without an id, which no
/// search could return.
fn stored(resource: Held, version_id: VersionId) -> Option<Stored> {
    let id = resource
        .get_field("id")?
        .as_any()
        .downcast_ref::<String>()?
        .clone();
    Some(Stored {
        id: ResourceId::new(id),
        version_id,
        resource_type: resource.resource_type(),
        resource,
    })
}

/// `existing` with each of `batch` added, replaced or removed by type and id,
/// in order.
fn indexed(existing: &[Stored], batch: Vec<IndexResource>) -> Vec<Stored> {
    batch
        .into_iter()
        .fold(existing.to_vec(), |mut stored, resource| {
            stored.retain(|current| {
                current.resource_type != resource.resource_type
                    || current.id.as_ref() != resource.id.as_ref()
            });
            if !matches!(resource.fhir_method, FHIRMethod::Delete) {
                stored.push(Stored {
                    id: resource.id,
                    version_id: resource.version_id,
                    resource_type: resource.resource_type,
                    resource: Held::Indexed(Arc::new(resource.resource)),
                });
            }
            stored
        })
}

/// The most values the resource parameters of one search may hold in all. Each
/// is tested against every value the resources have for its parameter, so
/// this bounds a search's work to as many passes over them.
pub const MAX_VALUES: usize = 256;

/// Refuses `parameters` a search here does not take, without running it.
///
/// # Errors
///
/// When the resource parameters hold more than [`MAX_VALUES`] values in all.
pub fn check_values(parameters: &ParsedParameters) -> Result<(), QueryBuildError> {
    let values: usize = parameters
        .parameters()
        .iter()
        .filter_map(resource_parameter)
        .map(|parameter| parameter.value.len())
        .sum();
    if values > MAX_VALUES {
        return Err(QueryBuildError::TooManyValues(MAX_VALUES));
    }
    Ok(())
}

/// The matches of `request` in `snapshot`, in its `_sort` order, and the
/// page of them it asks for.
async fn find(
    snapshot: &Snapshot,
    release: FHIRRelease,
    request: &SearchRequest,
    options: Option<SearchOptions>,
) -> Result<Found, OperationOutcomeError> {
    let (resource_type, parameters) = request_parts(request);
    check_values(parameters)?;
    let count = max_count(options.as_ref())?;

    let criteria = Criteria {
        all: parameters
            .parameters()
            .iter()
            .filter_map(resource_parameter)
            .map(|parameter| criterion(release, resource_type, parameter))
            .collect::<Result<_, _>>()?,
        // `ANDed` with the client's parameters; an empty filter matches nothing.
        filters: options
            .iter()
            .flat_map(|options| &options.filters)
            .map(|any_of| branches(release, resource_type, any_of))
            .collect::<Result<_, _>>()?,
        access_filters: options
            .iter()
            .flat_map(|options| options.access_filters.iter())
            .filter(|filter| resource_type.is_none_or(|searched| *searched == filter.resource_type))
            .map(|filter| {
                let of_type = Some(&filter.resource_type);
                Ok::<_, OperationOutcomeError>(TypeAccessFilter {
                    resource_type: filter.resource_type,
                    permit: filter
                        .permit
                        .as_ref()
                        .map(|permit| branches(release, of_type, permit))
                        .transpose()?,
                    deny: branches(release, of_type, &filter.deny)?,
                })
            })
            .collect::<Result<_, _>>()?,
    };
    let page = parameters
        .parameters()
        .iter()
        .filter_map(result_parameter)
        .try_fold(
            Page {
                count,
                offset: 0,
                sort: Vec::new(),
            },
            |page, parameter| paged(release, resource_type, page, parameter),
        )?;

    let types = type_filter(release, request)?;
    let spans = snapshot
        .spans
        .iter()
        .filter(|(of_type, _)| resource_type.is_none_or(|searched| searched == *of_type))
        .filter(|(of_type, _)| types.as_ref().is_none_or(|types| types.contains(of_type)))
        .map(|(of_type, span)| (*of_type, span.clone()))
        .collect::<Vec<_>>();

    let mut matched = Vec::new();
    for (of_type, span) in spans {
        let bound = bind(snapshot, release, of_type, &span, &criteria).await?;
        let mut sorted_by = Vec::with_capacity(page.sort.len());
        for key in &page.sort {
            sorted_by.push(
                snapshot
                    .column(release, key.definition, of_type, span.clone())
                    .await?,
            );
        }
        for at in 0..span.len() {
            if bound.hold(at) {
                matched.push((span.start + at, values_at(&page.sort, &sorted_by, at)));
            }
            // Other tasks run in between, and a search no longer waited for ends here.
            consume_budget().await;
        }
    }
    if !page.sort.is_empty() {
        matched.sort_by(|left, right| sort::compare(&page.sort, &left.1, &right.1));
    }

    Ok(Found {
        total: matched.len(),
        page: matched
            .into_iter()
            .skip(to_usize(page.offset))
            .take(to_usize(page.count))
            .collect(),
    })
}

/// What the resource at `at` sorts by.
fn values_at(keys: &[SortKey], columns: &[Column], at: usize) -> SortValues {
    SortValues(
        keys.iter()
            .zip(columns)
            .map(|(key, column)| sort_value(&column[at], key.descending))
            .collect(),
    )
}

/// `criteria` on the resources of `resource_type`, at `span`.
async fn bind<'c, 'a>(
    snapshot: &Snapshot,
    release: FHIRRelease,
    resource_type: AnyResourceType,
    span: &Range<usize>,
    criteria: &'c Criteria<'a>,
) -> Result<BoundCriteria<'c, 'a>, OperationOutcomeError> {
    let mut filters = Vec::with_capacity(criteria.filters.len());
    for branches in &criteria.filters {
        filters.push(bind_branches(snapshot, release, resource_type, span, branches).await?);
    }
    let mut permits = Vec::new();
    let mut deny = Vec::new();
    for filter in criteria
        .access_filters
        .iter()
        .filter(|filter| filter.resource_type == resource_type)
    {
        if let Some(permit) = &filter.permit {
            permits.push(bind_branches(snapshot, release, resource_type, span, permit).await?);
        }
        deny.extend(bind_branches(snapshot, release, resource_type, span, &filter.deny).await?);
    }
    Ok(BoundCriteria {
        all: bind_all(snapshot, release, resource_type, span, &criteria.all).await?,
        filters,
        permits,
        deny,
    })
}

async fn bind_branches<'c, 'a>(
    snapshot: &Snapshot,
    release: FHIRRelease,
    resource_type: AnyResourceType,
    span: &Range<usize>,
    branches: &'c [Vec<Criterion<'a>>],
) -> Result<Vec<Vec<Bound<'c, 'a>>>, OperationOutcomeError> {
    let mut bound = Vec::with_capacity(branches.len());
    for branch in branches {
        bound.push(bind_all(snapshot, release, resource_type, span, branch).await?);
    }
    Ok(bound)
}

async fn bind_all<'c, 'a>(
    snapshot: &Snapshot,
    release: FHIRRelease,
    resource_type: AnyResourceType,
    span: &Range<usize>,
    criteria: &'c [Criterion<'a>],
) -> Result<Vec<Bound<'c, 'a>>, OperationOutcomeError> {
    let mut bound = Vec::with_capacity(criteria.len());
    for criterion in criteria {
        bound.push(Bound {
            predicate: &criterion.predicate,
            column: snapshot
                .column(release, criterion.definition, resource_type, span.clone())
                .await?,
        });
    }
    Ok(bound)
}

fn request_parts(request: &SearchRequest) -> (Option<&AnyResourceType>, &ParsedParameters) {
    match request {
        SearchRequest::Type(request) => (Some(&request.resource_type), &request.parameters),
        SearchRequest::System(request) => (None, &request.parameters),
    }
}

fn resource_parameter(parameter: &ParsedParameter) -> Option<&Parameter> {
    match parameter {
        ParsedParameter::Resource(parameter) => Some(parameter),
        ParsedParameter::Result(_) => None,
    }
}

fn result_parameter(parameter: &ParsedParameter) -> Option<&Parameter> {
    match parameter {
        ParsedParameter::Result(parameter) => Some(parameter),
        ParsedParameter::Resource(_) => None,
    }
}

/// The criteria of a filter's branches on `resource_type`, a type of `release`.
fn branches<'a>(
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    any_of: &'a AnyOf,
) -> Result<Vec<Vec<Criterion<'a>>>, OperationOutcomeError> {
    any_of
        .0
        .iter()
        .map(|branch| {
            branch
                .0
                .iter()
                .map(|parameter| criterion(release, resource_type, parameter))
                .collect()
        })
        .collect()
}

/// Whether `resource`, of `release`, satisfies `filter`: every parameter of one
/// of its branches, by the release's search parameters of the resource's
/// type, evaluated as this backend searches. For checking one resource already
/// in hand (a read) against a filter the searches run with.
///
/// # Errors
///
/// A parameter the release does not define for the type, or one only a query
/// can evaluate (a chain), is an error rather than a miss, so a caller can
/// fail closed on it.
pub async fn satisfies(
    release: FHIRRelease,
    resource: &Resource,
    filter: &AnyOf,
) -> Result<bool, OperationOutcomeError> {
    let resource_type = resource.resource_type();
    for branch in branches(release, Some(&resource_type), filter)? {
        let mut holds = true;
        for criterion in &branch {
            if !criterion_holds(release, criterion, resource).await? {
                holds = false;
                break;
            }
        }
        if holds {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `parameters` filter and sort `resource_type` only by parameters
/// `release` defines for it. Its resources are indexed by no other (a
/// project's own, `_list`), so a search by one finds none of them.
#[must_use]
pub fn by_release_parameters(
    release: FHIRRelease,
    resource_type: &AnyResourceType,
    parameters: &ParsedParameters,
) -> bool {
    let index = system_parameters(release);
    let defined = |name: &str| index.get(Some(resource_type), name).is_some();
    parameters
        .parameters()
        .iter()
        .all(|parameter| match parameter {
            ParsedParameter::Resource(parameter) => defined(&parameter.name),
            ParsedParameter::Result(parameter) if parameter.name == "_sort" => parameter
                .value
                .iter()
                .all(|key| defined(key.strip_prefix('-').unwrap_or(key))),
            ParsedParameter::Result(_) => true,
        })
}

/// Whether `resource`'s values for the criterion's parameter satisfy the
/// searched values.
async fn criterion_holds(
    release: FHIRRelease,
    criterion: &Criterion<'_>,
    resource: &Resource,
) -> Result<bool, OperationOutcomeError> {
    let found = FPEngine::new()
        .evaluate(expression(criterion.definition)?, vec![resource])
        .await
        .map_err(MemorySearchError::from)?;
    let index = to_insertable_index(
        release,
        criterion.definition,
        &found.iter().collect::<Vec<_>>(),
    )?;
    Ok(criterion.predicate.holds(&index))
}

/// The expression that finds a parameter's values. A parameter without one
/// has nothing to evaluate.
fn expression(definition: &'static ResolvedParameter) -> Result<&'static str, QueryBuildError> {
    let search_parameter = &definition.search_parameter;
    search_parameter
        .expression
        .as_ref()
        .and_then(|expression| expression.value.as_deref())
        .ok_or_else(|| {
            QueryBuildError::UnsupportedParameter(
                search_parameter.code.value.clone().unwrap_or_default(),
            )
        })
}

/// The criterion for one resource parameter on `resource_type`.
fn criterion<'a>(
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    parameter: &'a Parameter,
) -> Result<Criterion<'a>, OperationOutcomeError> {
    // Following a reference needs the referenced resource, which only a
    // query has.
    if parameter.is_chained() {
        return Err(QueryBuildError::UnsupportedParameter(parameter.key()).into());
    }

    let definition = system_parameters(release)
        .get(resource_type, &parameter.name)
        .ok_or_else(|| QueryBuildError::MissingParameter(parameter.name.clone()))?;
    expression(definition)?;

    Ok(Criterion {
        definition,
        predicate: Predicate::new(Values::parse(
            release,
            parameter,
            &definition.search_parameter.type_,
        )?)?,
    })
}

/// `page` with one result parameter applied.
fn paged(
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    page: Page,
    parameter: &Parameter,
) -> Result<Page, OperationOutcomeError> {
    Ok(match parameter.name.as_str() {
        "_count" => Page {
            count: parse_u64(parameter)?.min(MAX_COUNT),
            ..page
        },
        "_offset" => Page {
            offset: parse_u64(parameter)?,
            ..page
        },
        "_total" => match parameter.value.as_slice() {
            [value] if matches!(value.as_str(), "none" | "estimate" | "accurate") => page,
            _ => return Err(QueryBuildError::InvalidParameterValue(parameter.name.clone()).into()),
        },
        "_sort" => Page {
            sort: sort::sorted_by(release, resource_type, page.sort, parameter)?,
            ..page
        },
        // Handled in middleware, as for the other backends.
        "_summary" | "_elements" | "_include" | "_type" | "_format" | "_pretty" => page,
        // The rest need what only a query has.
        _ => return Err(QueryBuildError::UnsupportedParameter(parameter.name.clone()).into()),
    })
}

/// What a search returns for `stored`, in `project`.
fn entry(stored: &Stored, project: &ProjectId) -> SearchEntry {
    SearchEntry {
        id: stored.id.clone(),
        resource_type: stored.resource_type,
        version_id: stored.version_id.clone(),
        project: project.clone(),
    }
}

/// A page bound as a position in the matches; saturates on a 32-bit target.
fn to_usize(bound: u64) -> usize {
    usize::try_from(bound).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AllOf;
    use haste_fhir_model::r4::generated::resources as r4;

    /// `query`'s parameters as one branch of a filter.
    fn filter(query: &str) -> AnyOf {
        let parameters = ParsedParameters::try_from(query)
            .expect("parses")
            .owned_parameters()
            .into_iter()
            .map(|parameter| match parameter {
                ParsedParameter::Resource(parameter) | ParsedParameter::Result(parameter) => {
                    parameter
                }
            })
            .collect();
        AnyOf(vec![AllOf(parameters)])
    }

    #[tokio::test]
    async fn a_filter_is_checked_as_a_search_here_evaluates_it() {
        let search = MemorySearch::new([]);
        let check = async |resource_type: AnyResourceType, query: &str| {
            search
                .check_filter(
                    &SupportedFHIRVersions::R4,
                    &TenantId::System,
                    &ProjectId::System,
                    &resource_type,
                    &filter(query),
                )
                .await
        };

        assert!(check(AnyResourceType::Patient, "active=true").await.is_ok());
        for (resource_type, query) in [
            // Not a parameter of the type.
            (AnyResourceType::Patient, "nope=1"),
            // No expression, so nothing to evaluate.
            (AnyResourceType::Patient, "_text=x"),
            // Following a reference needs a query.
            (AnyResourceType::Observation, "subject.name=smith"),
        ] {
            assert!(
                check(resource_type, query).await.is_err(),
                "{query} is refused"
            );
        }
    }

    fn observation(id: &str, patient: &str) -> Resource {
        use haste_fhir_model::{
            r4::generated::resources::Observation,
            types::{FHIRString, Reference},
        };
        Resource::R4(r4::Resource::Observation(Observation {
            id: Some(id.to_string()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(format!("Patient/{patient}")))),
                ..Default::default()
            })),
            ..Default::default()
        }))
    }

    /// The ids `request` finds among Observations of patients A, B and C and one
    /// Patient, with patient A's Observations and not B's let through, and
    /// what `more` access filters let through besides.
    async fn found(request: SearchRequest, more: Vec<crate::AccessFilter>) -> Vec<String> {
        use haste_fhir_model::r4::generated::resources::Patient;
        let search = MemorySearch::new([
            observation("obs-a", "A"),
            observation("obs-b", "B"),
            observation("obs-c", "C"),
            Resource::R4(r4::Resource::Patient(Patient {
                id: Some("A".to_string()),
                ..Default::default()
            })),
        ]);
        let a_not_b = crate::AccessFilter {
            resource_type: AnyResourceType::Observation,
            permit: Some(filter("patient=Patient/A,Patient/B")),
            deny: filter("patient=Patient/B"),
        };
        let options = SearchOptions {
            access_filters: std::iter::once(a_not_b).chain(more).collect(),
            ..Default::default()
        };
        let result = search
            .search(
                &SupportedFHIRVersions::R4,
                &TenantId::System,
                &ProjectId::System,
                &request,
                Some(options),
            )
            .await
            .unwrap();
        let mut ids: Vec<String> = result
            .entries
            .iter()
            .map(|entry| entry.id.as_ref().to_string())
            .collect();
        ids.sort();
        assert_eq!(
            result.total,
            Some(ids.len() as i64),
            "the total counts what is returned"
        );
        ids
    }

    #[tokio::test]
    async fn a_search_returns_only_the_rows_the_caller_may_see() {
        use haste_fhir_client::request::{FHIRSearchSystemRequest, FHIRSearchTypeRequest};
        let of_type = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        });
        assert_eq!(found(of_type.clone(), vec![]).await, ["obs-a"]);

        // Across types, other types are not narrowed.
        let across = SearchRequest::System(FHIRSearchSystemRequest {
            parameters: ParsedParameters::new(vec![]),
        });
        assert_eq!(found(across.clone(), vec![]).await, ["A", "obs-a"]);

        // Listed twice, a type is held to both entries.
        let observations = |permit: Option<&str>, deny: Option<&str>| crate::AccessFilter {
            resource_type: AnyResourceType::Observation,
            permit: permit.map(filter),
            deny: deny.map_or_else(|| crate::AnyOf(vec![]), filter),
        };
        let a_or_c = observations(Some("patient=Patient/A,Patient/C"), None);
        assert_eq!(found(of_type.clone(), vec![a_or_c]).await, ["obs-a"]);
        let only_c = observations(Some("patient=Patient/C"), None);
        assert!(found(of_type.clone(), vec![only_c]).await.is_empty());
        let not_a = observations(None, Some("patient=Patient/A"));
        assert_eq!(found(across, vec![not_a]).await, ["A"]);
    }

    /// Patients `a` to `e`: born on the dates given, with the family names
    /// given; an empty one has none.
    fn patients() -> MemorySearch {
        let patient = |id: &str, born: &str, family: &str| {
            let mut json = serde_json::json!({ "resourceType": "Patient", "id": id });
            if !born.is_empty() {
                json["birthDate"] = born.into();
            }
            if !family.is_empty() {
                json["name"] = serde_json::json!([{ "family": family }]);
            }
            FHIRRelease::R4
                .parse_any_type(json.to_string().as_bytes())
                .expect("a Patient")
        };
        MemorySearch::new([
            patient("a", "1990-05-01", "Smith"),
            patient("b", "", "Jones"),
            patient("c", "1980-01-01", "Smith"),
            patient("d", "2000-12-31", ""),
            patient("e", "1980-01-01", "Adams"),
        ])
    }

    fn patient_search(query: &str) -> SearchRequest {
        use haste_fhir_client::request::FHIRSearchTypeRequest;
        SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Patient,
            parameters: ParsedParameters::try_from(query).expect("parses"),
        })
    }

    async fn ids(search: &MemorySearch, query: &str) -> Vec<String> {
        search
            .search(
                &SupportedFHIRVersions::R4,
                &TenantId::System,
                &ProjectId::System,
                &patient_search(query),
                None,
            )
            .await
            .unwrap()
            .entries
            .iter()
            .map(|entry| entry.id.as_ref().to_string())
            .collect()
    }

    #[tokio::test]
    async fn a_sort_orders_by_the_lowest_value_with_the_missing_last() {
        let search = patients();
        // Ties keep the order by id.
        assert_eq!(
            ids(&search, "_sort=birthdate").await,
            ["c", "e", "a", "d", "b"]
        );
        assert_eq!(
            ids(&search, "_sort=-birthdate").await,
            ["d", "a", "c", "e", "b"]
        );
        assert_eq!(
            ids(&search, "_sort=family").await,
            ["e", "b", "a", "c", "d"]
        );
        // The second key orders what the first leaves tied.
        assert_eq!(
            ids(&search, "_sort=birthdate,-family").await,
            ["c", "e", "a", "d", "b"]
        );
        assert_eq!(
            ids(&search, "_sort=birthdate,family").await,
            ["e", "c", "a", "d", "b"]
        );
        // A parameter named again sorts once.
        assert_eq!(
            ids(&search, "_sort=-birthdate,birthdate").await,
            ["d", "a", "c", "e", "b"]
        );
        // The page is cut from the sorted matches.
        assert_eq!(
            ids(&search, "_sort=birthdate&_offset=1&_count=2").await,
            ["e", "a"]
        );
    }

    #[tokio::test]
    async fn a_sort_is_refused_as_postgres_refuses_it() {
        let search = patients();
        for query in [
            // A reference doesn't sort.
            "_sort=organization",
            "_sort=nope",
            "_sort=birthdate,family,given,gender,_id",
        ] {
            let error = search
                .search(
                    &SupportedFHIRVersions::R4,
                    &TenantId::System,
                    &ProjectId::System,
                    &patient_search(query),
                    None,
                )
                .await;
            assert!(error.is_err(), "{query} is refused");
        }
    }

    #[test]
    fn a_search_by_a_parameter_the_release_lacks_is_told_apart() {
        let by_release = |query: &str| {
            by_release_parameters(
                FHIRRelease::R4,
                &AnyResourceType::ValueSet,
                &ParsedParameters::try_from(query).unwrap(),
            )
        };
        for query in [
            "url=x&_id=y&_lastUpdated=gt2020&_count=5&_offset=2&_total=accurate",
            "_sort=-date,name",
            // A modifier keeps a parameter the release's.
            "url:below=x",
        ] {
            assert!(by_release(query), "{query} is by the release's");
        }
        for query in [
            "my-param=x",
            "url=x&_sort=-my-param",
            "_sort=date,my-param",
            "_list=x",
        ] {
            assert!(!by_release(query), "{query} is not by the release's");
        }
    }

    /// This backend follows no chain and reads no `List`, so it says a search
    /// by other parameters reads no other type and refuses those.
    #[tokio::test]
    async fn a_search_here_reads_no_other_type() {
        let search = MemorySearch::new([]);
        let read = async |query: &str| {
            search
                .read_through(
                    &SupportedFHIRVersions::R4,
                    &TenantId::System,
                    &ProjectId::System,
                    Some(&AnyResourceType::Observation),
                    &ParsedParameters::try_from(query).unwrap(),
                )
                .await
        };

        assert!(
            read("code=a&_count=5&_sort=-date")
                .await
                .unwrap()
                .is_empty()
        );
        for query in ["subject:Patient.family=a", "_list=l-1"] {
            assert!(read(query).await.is_err(), "{query}");
        }
    }

    /// The cases of the `uri_above_below` TestScript, which runs on Postgres
    /// and Elasticsearch, and a URN, which has no hierarchy.
    #[tokio::test]
    async fn a_uri_is_matched_above_and_below_as_postgres_matches_it() {
        use haste_fhir_client::request::FHIRSearchTypeRequest;
        let value_set = |id: &str, url: &str| {
            FHIRRelease::R4
                .parse_any_type(
                    serde_json::json!({ "resourceType": "ValueSet", "id": id, "url": url, "status": "active" })
                        .to_string()
                        .as_bytes(),
                )
                .expect("a ValueSet")
        };
        let search = MemorySearch::new([
            value_set("a", "http://acme.org/fhir/ValueSet/123"),
            value_set("b", "http://acme.org/fhir/other_set"),
            value_set("c", "urn:oid:1.2.3"),
        ]);
        for (query, expected) in [
            ("url:below=http://acme.org/fhir/", &["a", "b"][..]),
            ("url:below=http://acme.org/fhir/ValueSet/", &["a"]),
            ("url:below=http://acme.org/fhir/ValueSet/1_3", &[]),
            ("url:below=http://acme.org/fhir/%25", &[]),
            ("url:below=HTTP://acme.org/fhir/", &[]),
            ("url:below=urn:oid:1.2", &["c"]),
            (
                "url:above=http://acme.org/fhir/ValueSet/123/_history/5",
                &["a"],
            ),
            ("url:above=http://acme.org/fhir/ValueSet/1234", &[]),
            ("url:above=http://acme.org/fhir/other_set", &["b"]),
            ("url:above=urn:oid:1.2.3.4", &[]),
            (
                "url:above=urn:oid:1.2.3,http://acme.org/fhir/other_set/x",
                &["b", "c"],
            ),
        ] {
            let request = SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type: AnyResourceType::ValueSet,
                parameters: ParsedParameters::try_from(query).expect("parses"),
            });
            let found = search
                .matches(&SupportedFHIRVersions::R4, &request, None)
                .await
                .unwrap();
            let mut ids = found
                .entries
                .iter()
                .filter_map(|found| found.resource.get_field("id"))
                .filter_map(|id| id.as_any().downcast_ref::<String>().cloned())
                .collect::<Vec<_>>();
            ids.sort();
            assert_eq!(ids, expected, "{query}");
        }
    }

    #[tokio::test]
    async fn matches_carry_what_they_sort_by() {
        let search = patients();
        let request = patient_search("_sort=-birthdate,family");
        let found = search
            .matches(&SupportedFHIRVersions::R4, &request, None)
            .await
            .unwrap();
        assert_eq!(found.total, 5);

        let SearchRequest::Type(type_request) = &request else {
            unreachable!()
        };
        let sort = Sort::new(
            FHIRRelease::R4,
            Some(&AnyResourceType::Patient),
            &type_request.parameters,
        )
        .unwrap()
        .expect("a sort");
        for found in &found.entries {
            assert_eq!(
                found.sorted_by,
                sort.values(FHIRRelease::R4, &found.resource).await.unwrap(),
                "the values a search sorted by are the resource's"
            );
        }
        assert!(
            found
                .entries
                .windows(2)
                .all(|pair| sort.compare(&pair[0].sorted_by, &pair[1].sorted_by).is_le()),
            "in order"
        );
    }

    #[test]
    fn a_resource_is_read_by_type_and_id() {
        let search = patients();
        assert_eq!(
            search
                .read(AnyResourceType::Patient, "c")
                .and_then(|patient| patient.id().clone()),
            Some("c".to_string())
        );
        assert!(search.read(AnyResourceType::Patient, "z").is_none());
        assert!(search.read(AnyResourceType::Observation, "c").is_none());
    }

    #[tokio::test]
    async fn a_search_after_an_index_sees_the_change() {
        let search = patients();
        assert_eq!(ids(&search, "family=smith").await, ["a", "c"]);
        let deleted = search.snapshot().stored[0].clone();
        search
            .index(
                SupportedFHIRVersions::R4,
                vec![IndexResource {
                    id: deleted.id,
                    version_id: deleted.version_id,
                    tenant: TenantId::System,
                    project: ProjectId::System,
                    fhir_method: FHIRMethod::Delete,
                    resource_type: deleted.resource_type,
                    resource: (*deleted.resource).clone(),
                    sequence: 0,
                }],
                None,
            )
            .await
            .unwrap();
        assert_eq!(ids(&search, "family=smith").await, ["c"]);
    }

    /// `count` values of one parameter.
    fn values(count: usize) -> String {
        let values: Vec<_> = (0..count).map(|value| format!("v{value}")).collect();
        values.join(",")
    }

    #[tokio::test]
    async fn a_search_takes_a_bounded_number_of_values() {
        let search = patients();
        let run = async |query: String| {
            search
                .search(
                    &SupportedFHIRVersions::R4,
                    &TenantId::System,
                    &ProjectId::System,
                    &patient_search(&query),
                    None,
                )
                .await
        };
        let half = values(MAX_VALUES / 2);

        // As many as it takes, in one parameter or in several. What pages and
        // sorts the matches is not counted.
        for query in [
            format!("family={},Smith", values(MAX_VALUES - 1)),
            format!("family={half}&given={half}&_sort=family,birthdate&_count=5&_offset=0"),
        ] {
            assert!(run(query).await.is_ok());
        }
        assert_eq!(
            ids(&search, &format!("family={},Smith", values(MAX_VALUES - 1))).await,
            ["a", "c"]
        );

        for query in [
            format!("family={}", values(MAX_VALUES + 1)),
            format!("family={half}&given={half}&family=Smith"),
            // One value each in many parameters.
            vec!["family:missing=false"; MAX_VALUES + 1].join("&"),
            // What one request body can hold.
            format!("identifier={}", values(200_000)),
        ] {
            let error = run(query).await.err().expect("refused");
            assert_eq!(error.http_status(), 400);
            let diagnostics = error.outcome().issue[0].diagnostics.as_ref();
            assert_eq!(
                diagnostics.and_then(|diagnostics| diagnostics.value.as_deref()),
                Some("A search of these resources takes at most 256 parameter values in all.")
            );
        }
    }

    /// A search of many resources is one task of several the thread runs: one
    /// spawned after it runs before it ends.
    #[tokio::test]
    async fn a_search_lets_other_tasks_run() {
        use haste_fhir_client::request::FHIRSearchTypeRequest;
        use std::sync::atomic::{AtomicBool, Ordering};

        let search = MemorySearch::new((0..2_000).map(|at| observation(&format!("o{at}"), "A")));
        let found = Arc::new(AtomicBool::new(false));
        let searching = tokio::spawn({
            let found = found.clone();
            async move {
                let request = SearchRequest::Type(FHIRSearchTypeRequest {
                    resource_type: AnyResourceType::Observation,
                    parameters: ParsedParameters::try_from("patient=Patient/A&_count=1")
                        .expect("parses"),
                });
                let result = search
                    .search(
                        &SupportedFHIRVersions::R4,
                        &TenantId::System,
                        &ProjectId::System,
                        &request,
                        None,
                    )
                    .await;
                found.store(true, Ordering::Relaxed);
                result
            }
        });
        let ran_meanwhile = tokio::spawn(async move { !found.load(Ordering::Relaxed) });

        assert_eq!(searching.await.unwrap().unwrap().total, Some(2_000));
        assert!(ran_meanwhile.await.unwrap());
    }
}
