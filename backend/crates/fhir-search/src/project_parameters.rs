//! A project's own `SearchParameter`s, on top of the HL7 base parameters.
//!
//! **Indexing** reads them from the repository, the log the resources
//! themselves are read from. A process that indexes holds each project's
//! parameters with the sequence they are current to
//! ([`ParametersByProject`]), and applies every later write to one (a
//! create, an update, a delete) before it extracts a resource written after
//! it. So a resource is indexed with every parameter written before it,
//! whichever process indexes it and whatever has reached the search index.
//!
//! **Searching** finds them in the search index
//! ([`ProjectParameterResolver`]). A process caches a project's parameters
//! for [`PROJECT_PARAMETERS_TTL`]. A lookup by name that misses asks the
//! index for that name alone and adds what it finds to the copy, so a new
//! parameter is searchable as soon as it is indexed and a name the project
//! does not define costs one small search. The TTL bounds what that does
//! not catch: an update or a delete, and a list by type (`_include=*`).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::escape,
};
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, Resource,
    terminology::{BoundCode, IssueType, PublicationStatus},
    views::SearchParameterView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use haste_reflect::MetaValue;
use haste_repository::{
    Repository,
    fhir::CachePolicy,
    sequence::{ResourcePollingValue, ResourceSequential, SequenceRow, UndecodedRow},
    types::FHIRMethod,
};
use moka::{
    Expiry,
    future::{Cache, CacheBuilder},
    ops::compute::Op,
};

use crate::{
    IndexResource, MAX_COUNT, ParameterLevel, ResolvedParameter, SearchOptions,
    SearchParameterResolve, SearchReturn,
    memory::{SearchParametersIndex, system_parameters},
};

/// How long a process trusts the copy of a project's parameters it searches
/// with.
///
/// A refresh is one small search per project per TTL, paid by the first
/// lookup after expiry, and only for projects being searched. A new
/// parameter does not wait for it (see the module doc), so the TTL only
/// bounds what the refreshes miss: an update or delete indexed by another
/// process, and a list by type.
pub const PROJECT_PARAMETERS_TTL: Duration = Duration::from_mins(15);

/// Expires a project's copy [`PROJECT_PARAMETERS_TTL`] after it was built.
/// A parameter added to the copy since does not put that off: the cache asks
/// `expire_after_create` once, when the entry is made, and `Expiry`'s own
/// answer after an update or a read is the time already left.
struct SinceBuilt;

impl Expiry<(TenantId, ProjectId), Arc<SearchParametersIndex>> for SinceBuilt {
    fn expire_after_create(
        &self,
        _key: &(TenantId, ProjectId),
        _copy: &Arc<SearchParametersIndex>,
        _built_at: Instant,
    ) -> Option<Duration> {
        Some(PROJECT_PARAMETERS_TTL)
    }
}

/// A search backend's index, as far as the resolver needs it: a type-level
/// search of a project of `release`, whose parameters are resolved with the
/// release's base parameters alone.
pub trait IndexSearch: Send + Sync {
    fn search(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        request: &SearchRequest,
        options: &SearchOptions,
    ) -> impl Future<Output = Result<SearchReturn, OperationOutcomeError>> + Send;
}

/// Resolves the HL7 base parameters plus each project's own active
/// `SearchParameter`s, which `Index` finds and `Repo` reads. A base parameter
/// takes precedence over a project's of the same name.
#[derive(Clone)]
pub struct ProjectParameterResolver<Index, Repo> {
    index: Index,
    repo: Arc<Repo>,
    /// Per-project copies, see [`PROJECT_PARAMETERS_TTL`].
    cache: Cache<(TenantId, ProjectId), Arc<SearchParametersIndex>>,
}

impl<Index: IndexSearch, Repo: Repository + Send + Sync> ProjectParameterResolver<Index, Repo> {
    pub fn new(index: Index, repo: Arc<Repo>) -> Self {
        ProjectParameterResolver {
            index,
            repo,
            cache: CacheBuilder::new(50_000).expire_after(SinceBuilt).build(),
        }
    }

    /// The project's active `SearchParameter`s that also match `filters`: a
    /// page of `count_limit` of them, or of the default count.
    ///
    /// An ordinary `SearchParameter?status=active` search, so `status` is read
    /// from wherever the backend's schema stores it, as any other search would.
    async fn active(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        filters: impl IntoIterator<Item = (String, Vec<String>)>,
        count_limit: Option<u64>,
    ) -> Result<Vec<SearchParameterView>, OperationOutcomeError> {
        let request = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::SearchParameter,
            parameters: std::iter::once(("status".to_string(), vec!["active".to_string()]))
                .chain(filters)
                .collect::<Vec<_>>()
                .into(),
        });
        let options = SearchOptions {
            count_limit,
            ..Default::default()
        };
        // Boxed because this is a whole search running inside a parameter
        // lookup, which itself runs inside a search. Inline, the nested
        // future types go deep enough that release builds overflow rustc's
        // query depth limit. Only a rebuild pays the allocation.
        let found = Box::pin(
            self.index
                .search(release, tenant, project, &request, &options),
        )
        .await?;
        let version_ids = found
            .entries
            .iter()
            .map(|entry| &entry.version_id)
            .collect::<Vec<_>>();

        Ok(self
            .repo
            .read_by_version_ids(tenant, project, &version_ids, CachePolicy::Cache)
            .await?
            .into_iter()
            .flat_map(SearchParameterView::all_in)
            .collect())
    }

    /// Builds the project's parameter index from its active `SearchParameter`s.
    async fn build(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
    ) -> Result<Arc<SearchParametersIndex>, OperationOutcomeError> {
        let parameters = self
            .active(release, tenant, project, [], Some(MAX_COUNT))
            .await?;
        Ok(Arc::new(SearchParametersIndex::new(
            &ParameterLevel::Project,
            parameters,
        )))
    }

    /// The project's active `SearchParameter`s that a lookup of `code` on
    /// `resource_type` finds, as the index has them now.
    async fn named(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        code: &str,
    ) -> Result<Vec<SearchParameterView>, OperationOutcomeError> {
        let bases: Vec<&str> = SearchParametersIndex::bases(resource_type).collect();
        let filters = [
            ("code".to_string(), vec![escape(code).into_owned()]),
            (
                "base".to_string(),
                bases.iter().map(ToString::to_string).collect(),
            ),
        ];
        let mut named = self.active(release, tenant, project, filters, None).await?;
        // However the index matches a code, only one the copy would then
        // answer this lookup with is added to it.
        named.retain(|parameter| {
            parameter.code.value.as_deref() == Some(code)
                && parameter.base.iter().any(|base| bases.contains(base))
        });
        Ok(named)
    }

    /// The project's cached parameters, or `None` for the system project,
    /// which has none of its own.
    async fn cached(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
    ) -> Result<Option<Arc<SearchParametersIndex>>, OperationOutcomeError> {
        if let (TenantId::System, ProjectId::System) = (tenant, project) {
            return Ok(None);
        }

        // Concurrent misses share one build.
        self.cache
            .try_get_with(
                (tenant.clone(), project.clone()),
                self.build(release, tenant, project),
            )
            .await
            .map(Some)
            .map_err(|e| OperationOutcomeError::fatal(IssueType::exception(), e.to_string()))
    }
}

impl<Index: IndexSearch, Repo: Repository + Send + Sync> SearchParameterResolve
    for ProjectParameterResolver<Index, Repo>
{
    async fn by_resource_type(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
    ) -> Result<Vec<ResolvedParameter>, OperationOutcomeError> {
        let own = self.cached(release, tenant, project).await?;
        Ok(indexed_with(release, own.as_deref(), *resource_type))
    }

    async fn by_name(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        code: &str,
    ) -> Result<Option<ResolvedParameter>, OperationOutcomeError> {
        if let Some(parameter) = system_parameters(release).get(resource_type, code) {
            return Ok(Some(parameter.clone()));
        }

        let Some(index) = self.cached(release, tenant, project).await? else {
            return Ok(None);
        };
        if let Some(parameter) = index.get(resource_type, code) {
            return Ok(Some(parameter.clone()));
        }

        // The name may belong to a `SearchParameter` indexed since the copy
        // was built: the index is asked for that name alone, so an unknown
        // name costs one small search however many parameters the project has.
        let named = self
            .named(release, tenant, project, resource_type, code)
            .await?;
        if named.is_empty() {
            return Ok(None);
        }
        let key = (tenant.clone(), project.clone());
        let copy = add_to_held(&self.cache, key, index, named).await;
        Ok(copy.get(resource_type, code).cloned())
    }

    async fn all(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
    ) -> Result<Vec<ResolvedParameter>, OperationOutcomeError> {
        let mut parameters = system_parameters(release).all_parameters();
        if let Some(index) = self.cached(release, tenant, project).await? {
            parameters.extend(index.all_parameters());
        }
        Ok(parameters)
    }
}

/// The project's copy with `named` added: the one `cache` holds, which then
/// holds them too, or `read`, the one this lookup read, when it holds none.
///
/// A copy that expired after it was read is not held again: put back, it
/// would be a new entry, kept for another [`PROJECT_PARAMETERS_TTL`]. The
/// next lookup builds the project's copy instead.
async fn add_to_held(
    cache: &Cache<(TenantId, ProjectId), Arc<SearchParametersIndex>>,
    key: (TenantId, ProjectId),
    read: Arc<SearchParametersIndex>,
    named: Vec<SearchParameterView>,
) -> Arc<SearchParametersIndex> {
    let mut copy = read;
    cache
        .entry(key)
        .and_compute_with(|held| {
            let is_held = held.is_some();
            if let Some(held) = held {
                copy = held.into_value();
            }
            // Those reading the copy keep it as it was: this changes its own.
            Arc::make_mut(&mut copy).add(&ParameterLevel::Project, named);
            std::future::ready(if is_held {
                Op::Put(copy.clone())
            } else {
                Op::Nop
            })
        })
        .await;
    copy
}

/// Whether `resource` is a `SearchParameter`.
pub(crate) fn is_parameter(resource: &IndexResource) -> bool {
    resource.resource_type == AnyResourceType::SearchParameter
}

/// What a resource of `resource_type` in a project of `release` is indexed
/// and searched with: the release's parameters for the type, then the
/// project's `own`.
pub(crate) fn indexed_with(
    release: FHIRRelease,
    own: Option<&SearchParametersIndex>,
    resource_type: AnyResourceType,
) -> Vec<ResolvedParameter> {
    system_parameters(release)
        .of_resource_type(&resource_type)
        .chain(
            own.into_iter()
                .flat_map(|own| own.of_resource_type(&resource_type)),
        )
        .cloned()
        .collect()
}

/// One write to a `SearchParameter`, from a batch or from the repository.
struct ParameterWrite<'a> {
    id: &'a str,
    sequence: i64,
    /// `None`: the write deleted it.
    resource: Option<&'a Resource>,
}

impl<'a> ParameterWrite<'a> {
    fn new(id: &'a str, sequence: i64, method: &FHIRMethod, resource: &'a Resource) -> Self {
        ParameterWrite {
            id,
            sequence,
            resource: (!matches!(method, FHIRMethod::Delete)).then_some(resource),
        }
    }

    /// What it does to the parameters a project holds: an active parameter
    /// is put in at its sequence or replaces the version held, and a deleted
    /// one, or one that is not active, is taken out.
    fn change(self) -> (&'a str, i64, Option<ResolvedParameter>) {
        let parameter = self
            .resource
            .filter(|resource| is_active(resource))
            .and_then(|resource| SearchParameterView::all_in(resource.clone()).pop())
            // Without a code it has no name to be indexed or searched by.
            .filter(|parameter| parameter.code.value.is_some())
            .map(|parameter| ResolvedParameter::new(ParameterLevel::Project, Arc::new(parameter)));
        (self.id, self.sequence, parameter)
    }
}

impl<'a> From<&'a IndexResource> for ParameterWrite<'a> {
    fn from(row: &'a IndexResource) -> Self {
        ParameterWrite::new(
            row.id.as_ref(),
            row.sequence,
            &row.fhir_method,
            &row.resource,
        )
    }
}

impl<'a> From<&'a ResourcePollingValue> for ParameterWrite<'a> {
    fn from(row: &'a ResourcePollingValue) -> Self {
        ParameterWrite::new(
            row.id.as_ref(),
            row.sequence,
            &row.fhir_method,
            &row.resource.0,
        )
    }
}

/// A version that does not decode takes the parameter out, as a delete of
/// it would. What the version defines cannot be known, and the version
/// before it is no longer the parameter's; every process leaves it out
/// alike, however it reads the write.
impl<'a> From<&'a UndecodedRow> for ParameterWrite<'a> {
    fn from(row: &'a UndecodedRow) -> Self {
        ParameterWrite {
            id: row.id.as_ref(),
            sequence: row.sequence,
            resource: None,
        }
    }
}

impl<'a> From<&'a SequenceRow> for ParameterWrite<'a> {
    fn from(row: &'a SequenceRow) -> Self {
        match row {
            Ok(row) => row.into(),
            Err(row) => row.into(),
        }
    }
}

/// Says that `rows`, read from the repository, hold versions of the
/// project's `SearchParameter`s that do not decode. The worker that indexes
/// such a row parks it; a row that stopped decoding after it was indexed
/// (the server's model of the type changed since) is reported only here.
fn warn_of_undecoded(tenant: &TenantId, project: &ProjectId, rows: &[SequenceRow]) {
    let undecoded: Vec<&UndecodedRow> = rows.iter().filter_map(|row| row.as_ref().err()).collect();
    if let Some(first) = undecoded.first() {
        tracing::warn!(
            "{} version(s) of SearchParameters of tenant '{}' project '{}' do not decode, and the project is indexed without those parameters. The first is '{}' at version '{}': {}",
            undecoded.len(),
            tenant,
            project.as_ref(),
            first.id.as_ref(),
            first.version_id,
            first.error
        );
    }
}

/// Whether `resource`'s status is `active`: only such a `SearchParameter` is
/// indexed with, as only such a one is searched with.
fn is_active(resource: &Resource) -> bool {
    resource
        .get_field("status")
        .and_then(|status| {
            status
                .as_any()
                .downcast_ref::<BoundCode<PublicationStatus>>()
        })
        .is_some_and(|status| *status == PublicationStatus::active())
}

/// A project's parameters as a process holds them.
#[derive(Clone)]
struct HeldParameters {
    /// Every write to one of the project's `SearchParameter`s at or below
    /// this sequence has been applied.
    as_of: i64,
    /// `None`: the project has none of its own.
    parameters: Option<Arc<SearchParametersIndex>>,
}

impl HeldParameters {
    /// Applies `writes`, which are every write not yet applied up to
    /// `as_of`. The parameters are changed in place only when nothing else
    /// holds them: a batch that reads them, and the copy the process keeps,
    /// stay as they were.
    fn apply<'a>(
        mut self,
        writes: impl IntoIterator<Item = ParameterWrite<'a>>,
        as_of: i64,
    ) -> Self {
        let mut writes = writes.into_iter().peekable();
        if writes.peek().is_some() {
            let mut parameters = self.parameters.take().unwrap_or_default();
            Arc::make_mut(&mut parameters).apply(writes.map(ParameterWrite::change));
            self.parameters = (!parameters.is_empty()).then_some(parameters);
        }
        self.as_of = self.as_of.max(as_of);
        self
    }
}

/// How many projects' parameters a process holds. One past it is read from
/// the repository again when next indexed.
const HELD_PROJECTS: u64 = 50_000;

/// The copy a process that indexes holds of each project's own parameters,
/// read from the repository and kept current from the batches it indexes.
///
/// A copy is current to a sequence. A batch read from there holds every
/// later write to a parameter itself, so indexing a project batch after
/// batch reads the repository for them once. A process whose copy is behind
/// the batch's start (another process indexed in between) reads the writes
/// it missed, and one without a copy reads the parameters as they stand.
///
/// Batches of one project may be indexed at the same time. A copy stays held
/// while a batch works from it, so each batch reads only what the copy
/// lacks, and of the copies they leave the one current to the later
/// sequence is kept.
#[derive(Clone)]
pub struct ParametersByProject {
    held: Cache<(TenantId, ProjectId), HeldParameters>,
}

/// A project's rows as a batch reads them: its rows above `after`, in
/// sequence order, read up to the watermark `up_to`.
#[derive(Clone, Copy)]
pub struct BatchRows<'a> {
    /// Where the batch's cursor stood: the rows are above it.
    pub after: i64,
    /// The watermark the rows were read up to.
    pub up_to: i64,
    /// The rows that decoded.
    pub decoded: &'a [IndexResource],
    /// The rows that did not, which the search engine is not given.
    pub undecoded: &'a [UndecodedRow],
}

impl Default for ParametersByProject {
    fn default() -> Self {
        ParametersByProject {
            held: CacheBuilder::new(HELD_PROJECTS).build(),
        }
    }
}

impl ParametersByProject {
    /// The project's own parameters to index a batch with: every one written
    /// before any of its rows, the batch's own included. `None` when it has
    /// none.
    ///
    /// `batch` is the rows the batch read from `log`. All of its
    /// `SearchParameter` rows are applied before any row is extracted, so a
    /// row may be indexed with a parameter written after it as well. One
    /// that did not decode takes its parameter out.
    ///
    /// `batch` must hold every `SearchParameter` row of the project above
    /// `after` up to its last row, decoded or not: the copy is taken to be
    /// current to that row from them, so a parameter written in a row left
    /// out would never be applied. Of the project's other rows in that
    /// range it may hold all, as a worker's batch does, or only some.
    ///
    /// A copy ahead of the batch (a batch indexed again, a cursor set back)
    /// is used as it is: it never goes back to an older version.
    ///
    /// # Errors
    ///
    /// The repository could not be read.
    pub async fn of_batch<Log: ResourceSequential + Sync>(
        &self,
        log: &Log,
        tenant: &TenantId,
        project: &ProjectId,
        batch: BatchRows<'_>,
    ) -> Result<Option<Arc<SearchParametersIndex>>, OperationOutcomeError> {
        // The system project's `SearchParameter`s are the base parameters.
        if let (TenantId::System, ProjectId::System) = (tenant, project) {
            return Ok(None);
        }
        let BatchRows {
            after,
            up_to,
            decoded: batch,
            undecoded,
        } = batch;

        debug_assert!(
            batch.is_sorted_by_key(|row| row.sequence)
                && batch.first().is_none_or(|first| first.sequence > after)
                && batch.last().is_none_or(|last| last.sequence <= up_to)
                && undecoded.is_sorted_by_key(|row| row.sequence)
                && undecoded.first().is_none_or(|first| first.sequence > after)
                && undecoded.last().is_none_or(|last| last.sequence <= up_to),
            "a batch is rows above `after` up to the watermark, in sequence order"
        );

        let parameter = AnyResourceType::SearchParameter;
        let key = (tenant.clone(), project.clone());
        // Left in the cache: a batch of the project that begins meanwhile
        // finds it, and nothing is lost if this one fails.
        let held = match self.held.get(&key).await {
            Some(held) if held.as_of >= after => held,
            Some(held) => {
                let missed = log
                    .writes_of_type(tenant, project, &parameter, held.as_of, up_to)
                    .await?;
                warn_of_undecoded(tenant, project, &missed);
                held.apply(missed.iter().map(ParameterWrite::from), up_to)
            }
            None => {
                let standing = log
                    .latest_versions_of_type_as_of(tenant, project, &parameter, up_to)
                    .await?;
                warn_of_undecoded(tenant, project, &standing);
                HeldParameters {
                    as_of: up_to,
                    parameters: None,
                }
                .apply(standing.iter().map(ParameterWrite::from), up_to)
            }
        };

        let applied = held.as_of;
        // In the order written: the last write to a parameter is the one
        // that stands.
        let mut writes: Vec<ParameterWrite> = batch
            .iter()
            .filter(|row| is_parameter(row) && row.sequence > applied)
            .map(ParameterWrite::from)
            .chain(
                undecoded
                    .iter()
                    .filter(|row| row.resource_type == parameter.as_ref() && row.sequence > applied)
                    .map(ParameterWrite::from),
            )
            .collect();
        writes.sort_unstable_by_key(|write| write.sequence);
        let last = [
            batch.last().map(|row| row.sequence),
            undecoded.last().map(|row| row.sequence),
        ]
        .into_iter()
        .flatten()
        .max();
        let held = held.apply(writes, last.unwrap_or(applied));
        let parameters = held.parameters.clone();
        self.hold(key, held).await;
        Ok(parameters)
    }

    /// The project's own parameters as they stood at `up_to`, or later:
    /// what rows read up to the watermark `up_to` are indexed with when they
    /// are not every row of the project (one [slot]'s rows), so that the
    /// project's `SearchParameter` rows cannot be taken from among them as
    /// [`of_batch`](Self::of_batch) takes them. `None` when it has none.
    ///
    /// A copy behind `up_to` reads from `log` the writes it lacks, and is
    /// then current to `up_to`: a project's slots read up to one watermark
    /// read them once between them.
    ///
    /// [slot]: haste_repository::sequence::SLOTS
    ///
    /// # Errors
    ///
    /// The repository could not be read.
    pub async fn as_of<Log: ResourceSequential + Sync>(
        &self,
        log: &Log,
        tenant: &TenantId,
        project: &ProjectId,
        up_to: i64,
    ) -> Result<Option<Arc<SearchParametersIndex>>, OperationOutcomeError> {
        if let (TenantId::System, ProjectId::System) = (tenant, project) {
            return Ok(None);
        }
        let parameter = AnyResourceType::SearchParameter;
        let key = (tenant.clone(), project.clone());
        let held = match self.held.get(&key).await {
            Some(held) if held.as_of >= up_to => return Ok(held.parameters),
            Some(held) => {
                let missed = log
                    .writes_of_type(tenant, project, &parameter, held.as_of, up_to)
                    .await?;
                warn_of_undecoded(tenant, project, &missed);
                held.apply(missed.iter().map(ParameterWrite::from), up_to)
            }
            None => {
                let standing = log
                    .latest_versions_of_type_as_of(tenant, project, &parameter, up_to)
                    .await?;
                warn_of_undecoded(tenant, project, &standing);
                HeldParameters {
                    as_of: up_to,
                    parameters: None,
                }
                .apply(standing.iter().map(ParameterWrite::from), up_to)
            }
        };
        let parameters = held.parameters.clone();
        self.hold(key, held).await;
        Ok(parameters)
    }

    /// Holds `held`, unless the copy held is already current to its sequence
    /// or a later one: a batch that finishes after a later one does not put
    /// an older copy back.
    async fn hold(&self, key: (TenantId, ProjectId), held: HeldParameters) {
        self.held
            .entry(key)
            .and_compute_with(|stored| {
                std::future::ready(match stored {
                    Some(stored) if stored.value().as_of >= held.as_of => Op::Nop,
                    _ => Op::Put(held),
                })
            })
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod log;
    mod of_batch;
    mod overlapping;
    mod undecoded;

    /// A `SearchParameter` of `release`, named `name` to tell it from
    /// another with its code.
    fn named(release: FHIRRelease, name: &str, code: &str, base: &str, status: &str) -> Resource {
        release
            .parse_any_type(
                format!(
                    r#"{{"resourceType":"SearchParameter","id":"{code}","url":"http://example.org/SearchParameter/{code}","name":"{name}","status":"{status}","description":"{code}","code":"{code}","base":["{base}"],"type":"string","expression":"{base}.id"}}"#
                )
                .as_bytes(),
            )
            .expect("a SearchParameter of the release")
    }

    fn parameter(release: FHIRRelease, code: &str, base: &str, status: &str) -> Resource {
        named(release, code, code, base, status)
    }

    fn active(code: &str, base: &str) -> Resource {
        parameter(FHIRRelease::R4, code, base, "active")
    }

    fn apply<'a>(
        parameters: &mut SearchParametersIndex,
        writes: impl IntoIterator<Item = ParameterWrite<'a>>,
    ) {
        parameters.apply(writes.into_iter().map(ParameterWrite::change));
    }

    fn written<'a>(id: &'a str, sequence: i64, resource: &'a Resource) -> ParameterWrite<'a> {
        ParameterWrite {
            id,
            sequence,
            resource: Some(resource),
        }
    }

    fn deleted(id: &str, sequence: i64) -> ParameterWrite<'_> {
        ParameterWrite {
            id,
            sequence,
            resource: None,
        }
    }

    /// The codes of the parameters a resource of `resource_type` is indexed
    /// with, sorted.
    fn codes(parameters: &SearchParametersIndex, resource_type: AnyResourceType) -> Vec<String> {
        let mut codes: Vec<String> = parameters
            .of_resource_type(&resource_type)
            .filter_map(|parameter| parameter.search_parameter.code.value.clone())
            .collect();
        codes.sort();
        codes
    }

    /// A parameter found by name is added to the copy held, whose readers
    /// keep theirs as it was. A copy that is no longer held, as one that
    /// expired while the name was looked up, is not held again.
    #[tokio::test]
    async fn a_parameter_found_by_name_is_added_to_the_copy_still_held() {
        let cache: Cache<(TenantId, ProjectId), Arc<SearchParametersIndex>> =
            CacheBuilder::new(10).expire_after(SinceBuilt).build();
        let key = (
            TenantId::new("tenant".to_string()).unwrap(),
            ProjectId::new("project".to_string()).unwrap(),
        );
        let found = |code: &str| SearchParameterView::all_in(active(code, "Patient"));
        let read = Arc::new(SearchParametersIndex::new(
            &ParameterLevel::Project,
            found("nick"),
        ));
        cache.insert(key.clone(), read.clone()).await;

        let copy = add_to_held(&cache, key.clone(), read.clone(), found("alias")).await;
        assert_eq!(codes(&copy, AnyResourceType::Patient), ["alias", "nick"]);
        let held = cache.get(&key).await.expect("the copy is held");
        assert_eq!(codes(&held, AnyResourceType::Patient), ["alias", "nick"]);
        assert_eq!(codes(&read, AnyResourceType::Patient), ["nick"]);

        // What an expired copy leaves: none held.
        cache.invalidate(&key).await;
        let copy = add_to_held(&cache, key.clone(), read.clone(), found("born")).await;
        assert_eq!(codes(&copy, AnyResourceType::Patient), ["born", "nick"]);
        assert!(cache.get(&key).await.is_none());
        assert_eq!(codes(&read, AnyResourceType::Patient), ["nick"]);
    }

    #[test]
    fn a_later_version_replaces_the_one_held() {
        let (first, second) = (active("nick", "Patient"), active("alias", "Patient"));
        let mut parameters = SearchParametersIndex::default();

        apply(&mut parameters, [written("a", 1, &first)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);

        apply(&mut parameters, [written("a", 2, &second)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["alias"]);
        assert_eq!(parameters.all_parameters().len(), 1);
    }

    #[test]
    fn a_deleted_parameter_is_taken_out_and_one_created_again_is_put_back() {
        let nick = active("nick", "Patient");
        let mut parameters = SearchParametersIndex::default();

        apply(&mut parameters, [written("a", 1, &nick), deleted("a", 2)]);
        assert!(parameters.is_empty());
        assert!(codes(&parameters, AnyResourceType::Patient).is_empty());

        apply(&mut parameters, [written("a", 3, &nick)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);

        // A delete of one that is not held changes nothing.
        apply(&mut parameters, [deleted("b", 4)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);
    }

    /// Both releases: the status is read by its type, which they share.
    #[test]
    fn only_an_active_parameter_is_held() {
        for release in [FHIRRelease::R4, FHIRRelease::R5] {
            let active = parameter(release, "nick", "Patient", "active");
            let mut parameters = SearchParametersIndex::default();
            apply(&mut parameters, [written("a", 1, &active)]);
            assert_eq!(
                codes(&parameters, AnyResourceType::Patient),
                ["nick"],
                "{release:?}"
            );

            for (sequence, status) in [(2, "draft"), (4, "retired"), (6, "unknown")] {
                let inactive = parameter(release, "nick", "Patient", status);
                apply(&mut parameters, [written("a", sequence, &inactive)]);
                assert!(parameters.is_empty(), "{release:?} {status}");
                apply(&mut parameters, [written("a", sequence + 1, &active)]);
                assert_eq!(
                    codes(&parameters, AnyResourceType::Patient),
                    ["nick"],
                    "{release:?} after {status}"
                );
            }
        }
    }

    #[test]
    fn a_type_is_indexed_with_its_own_parameters_and_those_of_every_type() {
        let (patient, any, domain) = (
            active("nick", "Patient"),
            active("tagged", "Resource"),
            active("noted", "DomainResource"),
        );
        let mut parameters = SearchParametersIndex::default();
        apply(
            &mut parameters,
            [
                written("a", 1, &patient),
                written("b", 2, &any),
                written("c", 3, &domain),
            ],
        );

        assert_eq!(
            codes(&parameters, AnyResourceType::Patient),
            ["nick", "noted", "tagged"]
        );
        assert_eq!(
            codes(&parameters, AnyResourceType::Observation),
            ["noted", "tagged"]
        );
    }

    /// Whatever order they are held in, the one written last is the one used.
    #[test]
    fn of_two_parameters_with_one_code_the_one_written_last_is_used() {
        let [first, second] = ["first", "second"]
            .map(|name| named(FHIRRelease::R4, name, "nick", "Patient", "active"));
        let used = |parameters: &SearchParametersIndex| {
            parameters
                .of_resource_type(&AnyResourceType::Patient)
                .filter_map(|parameter| parameter.search_parameter.name.value.clone())
                .collect::<Vec<_>>()
        };

        let mut parameters = SearchParametersIndex::default();
        apply(
            &mut parameters,
            [written("a", 1, &first), written("b", 2, &second)],
        );
        assert_eq!(used(&parameters), ["second"]);

        // The older one is written again: it is now the last.
        apply(&mut parameters, [written("a", 3, &first)]);
        assert_eq!(used(&parameters), ["first"]);

        // And once it is deleted, the other is used again.
        apply(&mut parameters, [deleted("a", 4)]);
        assert_eq!(used(&parameters), ["second"]);
    }

    /// A write changes the parameter written and leaves the rest as they
    /// were held.
    #[test]
    fn only_the_parameter_written_is_built_again() {
        let (nick, born) = (active("nick", "Patient"), active("born", "Patient"));
        let held = |parameters: &SearchParametersIndex| {
            let nick = parameters.get(Some(&AnyResourceType::Patient), "nick");
            Arc::as_ptr(&nick.expect("it is held").search_parameter)
        };
        let mut parameters = SearchParametersIndex::default();
        apply(
            &mut parameters,
            [written("a", 1, &nick), written("b", 2, &born)],
        );
        let before = held(&parameters);

        apply(&mut parameters, [written("b", 3, &born)]);
        assert_eq!(held(&parameters), before);
    }

    #[test]
    fn a_project_left_with_no_parameter_holds_none() {
        let nick = active("nick", "Patient");
        let held = HeldParameters {
            as_of: 0,
            parameters: None,
        };

        let held = held.apply(std::iter::empty(), 5);
        assert!(held.parameters.is_none());
        assert_eq!(held.as_of, 5);

        let held = held.apply([written("a", 6, &nick)], 6);
        assert!(held.parameters.is_some());

        let held = held.apply([deleted("a", 7)], 7);
        assert!(held.parameters.is_none());
        // It never goes back.
        assert_eq!(held.apply(std::iter::empty(), 3).as_of, 7);
    }

    /// A batch still reading the parameters keeps what it was given.
    #[test]
    fn parameters_a_batch_still_reads_are_not_changed_under_it() {
        let (nick, born) = (active("nick", "Patient"), active("born", "Patient"));
        let held = HeldParameters {
            as_of: 0,
            parameters: None,
        }
        .apply([written("a", 1, &nick)], 1);
        let reading = held.parameters.clone().expect("it holds one");

        let held = held.apply([written("b", 2, &born)], 2);
        assert_eq!(codes(&reading, AnyResourceType::Patient), ["nick"]);
        assert_eq!(
            codes(
                held.parameters.as_deref().expect("it holds two"),
                AnyResourceType::Patient
            ),
            ["born", "nick"]
        );
    }
}
