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
//! for [`PROJECT_PARAMETERS_TTL`]. Two things refresh a copy sooner: a
//! process drops a project's copy once it has indexed one of its
//! `SearchParameter`s, and a lookup by name that misses rebuilds the copy
//! once, so a new parameter is searchable as soon as it is indexed. The TTL
//! bounds what neither catches: an update or delete indexed by another
//! process, and a list by type (`_include=*`).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use haste_fhir_client::request::{FHIRSearchTypeRequest, SearchRequest};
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
    sequence::{ResourcePollingValue, ResourceSequential},
    types::FHIRMethod,
};
use moka::future::{Cache, CacheBuilder};

use crate::{
    IndexResource, MAX_COUNT, ParameterLevel, ResolvedParameter, SearchOptions,
    SearchParameterResolve, SearchReturn,
    memory::{SearchParametersIndex, create_index_map, system_parameters},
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
            cache: CacheBuilder::new(50_000)
                .time_to_live(PROJECT_PARAMETERS_TTL)
                .build(),
        }
    }

    /// Builds the project's parameter index from its active `SearchParameter`s.
    ///
    /// An ordinary `SearchParameter?status=active` search, so `status` is read
    /// from wherever the backend's schema stores it, as any other search would.
    async fn build(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
    ) -> Result<Arc<SearchParametersIndex>, OperationOutcomeError> {
        let request = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::SearchParameter,
            parameters: vec![("status".to_string(), vec!["active".to_string()])].into(),
        });
        let options = SearchOptions {
            count_limit: Some(MAX_COUNT),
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

        let parameters = self
            .repo
            .read_by_version_ids(tenant, project, &version_ids, CachePolicy::Cache)
            .await?
            .into_iter()
            .flat_map(SearchParameterView::all_in)
            .collect();

        Ok(Arc::new(create_index_map(
            &ParameterLevel::Project,
            parameters,
        )))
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
        let mut parameters = system_parameters(release).of_resource_type(resource_type);
        if let Some(index) = self.cached(release, tenant, project).await? {
            parameters.extend(index.of_resource_type(resource_type));
        }
        Ok(parameters)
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
        // was built. An unknown name costs one rebuild per lookup.
        let rebuilt = self.build(release, tenant, project).await?;
        self.cache
            .insert((tenant.clone(), project.clone()), rebuilt.clone())
            .await;
        Ok(rebuilt.get(resource_type, code).cloned())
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

    async fn invalidate_project(&self, tenant: &TenantId, project: &ProjectId) {
        self.cache
            .invalidate(&(tenant.clone(), project.clone()))
            .await;
    }
}

/// The projects that `resources` write a `SearchParameter` of. A process
/// that has indexed one drops the copy it searches the project with
/// ([`SearchParameterResolve::invalidate_project`]). Most batches write none.
pub(crate) fn projects_with_parameter_writes(
    resources: &[IndexResource],
) -> HashSet<(TenantId, ProjectId)> {
    resources
        .iter()
        .filter(|resource| is_parameter(resource))
        .map(|resource| (resource.tenant.clone(), resource.project.clone()))
        .collect()
}

fn is_parameter(resource: &IndexResource) -> bool {
    resource.resource_type == AnyResourceType::SearchParameter
}

/// What a resource of `resource_type` in a project of `release` is indexed
/// with: the release's parameters for the type, then the project's `own`.
pub(crate) fn indexed_with(
    release: FHIRRelease,
    own: Option<&ProjectParameters>,
    resource_type: AnyResourceType,
) -> Vec<ResolvedParameter> {
    let mut parameters = system_parameters(release).of_resource_type(&resource_type);
    if let Some(own) = own {
        parameters.extend(own.of_resource_type(&resource_type).cloned());
    }
    parameters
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

/// A project's own active `SearchParameter`s, as a process that indexes holds
/// them.
#[derive(Clone, Default)]
pub struct ProjectParameters {
    /// By the id of its resource: the sequence of the version held, and the
    /// parameter.
    by_id: HashMap<String, (i64, ResolvedParameter)>,
    /// What a resource of each base type is indexed with, by code. Of two
    /// parameters with one code, the one written last.
    by_base: HashMap<&'static str, HashMap<String, ResolvedParameter>>,
}

impl ProjectParameters {
    /// The parameters of `resource_type`: the ones every type inherits from
    /// `DomainResource` and `Resource`, then its own.
    pub fn of_resource_type<'a>(
        &'a self,
        resource_type: &'a AnyResourceType,
    ) -> impl Iterator<Item = &'a ResolvedParameter> {
        ["DomainResource", "Resource", resource_type.as_ref()]
            .into_iter()
            .filter_map(|base| self.by_base.get(base))
            .flat_map(HashMap::values)
    }

    fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Applies `writes`, in the order written: an active parameter is put in
    /// or replaces the version held, and a deleted one, or one that is not
    /// active, is taken out. Only the parameters written are built.
    fn apply<'a>(&mut self, writes: impl IntoIterator<Item = ParameterWrite<'a>>) {
        let Self { by_id, by_base } = self;

        for write in writes {
            let parameter = write
                .resource
                .filter(|resource| is_active(resource))
                .and_then(|resource| SearchParameterView::all_in(resource.clone()).pop())
                // Without a code it has no name to be indexed or searched by.
                .filter(|parameter| parameter.code.value.is_some());
            match parameter {
                Some(parameter) => {
                    let parameter =
                        ResolvedParameter::new(ParameterLevel::Project, Arc::new(parameter));
                    by_id.insert(write.id.to_owned(), (write.sequence, parameter));
                }
                None => {
                    by_id.remove(write.id);
                }
            }
        }

        // The held parameters are shared, not built again.
        let mut held: Vec<&(i64, ResolvedParameter)> = by_id.values().collect();
        held.sort_unstable_by_key(|(sequence, _)| *sequence);
        by_base.clear();
        for (_, parameter) in held {
            let search_parameter = &parameter.search_parameter;
            let Some(code) = search_parameter.code.value.as_ref() else {
                continue;
            };
            for base in &search_parameter.base {
                by_base
                    .entry(*base)
                    .or_default()
                    .insert(code.clone(), parameter.clone());
            }
        }
    }
}

/// A project's parameters as a process holds them between batches.
#[derive(Clone)]
struct HeldParameters {
    /// Every write to one of the project's `SearchParameter`s at or below
    /// this sequence has been applied.
    as_of: i64,
    /// `None`: the project has none of its own.
    parameters: Option<Arc<ProjectParameters>>,
}

impl HeldParameters {
    /// Applies `writes`, which are every write not yet applied up to
    /// `as_of`. The parameters are changed in place unless a batch still
    /// reads them.
    fn apply<'a>(
        mut self,
        writes: impl IntoIterator<Item = ParameterWrite<'a>>,
        as_of: i64,
    ) -> Self {
        let mut writes = writes.into_iter().peekable();
        if writes.peek().is_some() {
            let mut parameters = self.parameters.take().unwrap_or_default();
            Arc::make_mut(&mut parameters).apply(writes);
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
#[derive(Clone)]
pub struct ParametersByProject {
    held: Cache<(TenantId, ProjectId), HeldParameters>,
}

impl Default for ParametersByProject {
    fn default() -> Self {
        ParametersByProject {
            held: CacheBuilder::new(HELD_PROJECTS).build(),
        }
    }
}

impl ParametersByProject {
    /// The project's own parameters to index `batch` with: every one written
    /// before any of its rows, the batch's own included. `None` when it has
    /// none.
    ///
    /// `batch` is every row of the project above `after` up to its last, in
    /// sequence order, read from `log` up to the watermark `up_to`. All of
    /// its `SearchParameter` rows are applied before any row is extracted,
    /// so a row may be indexed with a parameter written after it as well.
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
        after: i64,
        up_to: i64,
        batch: &[IndexResource],
    ) -> Result<Option<Arc<ProjectParameters>>, OperationOutcomeError> {
        // The system project's `SearchParameter`s are the base parameters.
        if let (TenantId::System, ProjectId::System) = (tenant, project) {
            return Ok(None);
        }

        let parameter = AnyResourceType::SearchParameter;
        let key = (tenant.clone(), project.clone());
        // Taken out while it changes: one batch of a project is indexed at a
        // time, and its parameters are then held by nothing else.
        let held = match self.held.remove(&key).await {
            Some(held) if held.as_of >= after => held,
            Some(held) => {
                let missed = log
                    .writes_of_type(tenant, project, &parameter, held.as_of, up_to)
                    .await?;
                held.apply(missed.iter().map(ParameterWrite::from), up_to)
            }
            None => {
                let standing = log
                    .latest_versions_of_type_as_of(tenant, project, &parameter, up_to)
                    .await?;
                HeldParameters {
                    as_of: up_to,
                    parameters: None,
                }
                .apply(standing.iter().map(ParameterWrite::from), up_to)
            }
        };

        let applied = held.as_of;
        let held = held.apply(
            batch
                .iter()
                .filter(|row| is_parameter(row) && row.sequence > applied)
                .map(ParameterWrite::from),
            batch.last().map_or(applied, |last| last.sequence),
        );
        let parameters = held.parameters.clone();
        self.held.insert(key, held).await;
        Ok(parameters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod of_batch;

    fn parameter(release: FHIRRelease, code: &str, base: &str, status: &str) -> Resource {
        release
            .parse_any_type(
                format!(
                    r#"{{"resourceType":"SearchParameter","id":"{code}","url":"http://example.org/SearchParameter/{code}","name":"{code}","status":"{status}","description":"{code}","code":"{code}","base":["{base}"],"type":"string","expression":"{base}.id"}}"#
                )
                .as_bytes(),
            )
            .expect("a SearchParameter of the release")
    }

    fn active(code: &str, base: &str) -> Resource {
        parameter(FHIRRelease::R4, code, base, "active")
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
    fn codes(parameters: &ProjectParameters, resource_type: AnyResourceType) -> Vec<String> {
        let mut codes: Vec<String> = parameters
            .of_resource_type(&resource_type)
            .filter_map(|parameter| parameter.search_parameter.code.value.clone())
            .collect();
        codes.sort();
        codes
    }

    #[test]
    fn a_later_version_replaces_the_one_held() {
        let (first, second) = (active("nick", "Patient"), active("alias", "Patient"));
        let mut parameters = ProjectParameters::default();

        parameters.apply([written("a", 1, &first)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);

        parameters.apply([written("a", 2, &second)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["alias"]);
        assert_eq!(parameters.by_id.len(), 1);
    }

    #[test]
    fn a_deleted_parameter_is_taken_out_and_one_created_again_is_put_back() {
        let nick = active("nick", "Patient");
        let mut parameters = ProjectParameters::default();

        parameters.apply([written("a", 1, &nick), deleted("a", 2)]);
        assert!(parameters.is_empty());
        assert!(codes(&parameters, AnyResourceType::Patient).is_empty());

        parameters.apply([written("a", 3, &nick)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);

        // A delete of one that is not held changes nothing.
        parameters.apply([deleted("b", 4)]);
        assert_eq!(codes(&parameters, AnyResourceType::Patient), ["nick"]);
    }

    /// Both releases: the status is read by its type, which they share.
    #[test]
    fn only_an_active_parameter_is_held() {
        for release in [FHIRRelease::R4, FHIRRelease::R5] {
            let active = parameter(release, "nick", "Patient", "active");
            let mut parameters = ProjectParameters::default();
            parameters.apply([written("a", 1, &active)]);
            assert_eq!(
                codes(&parameters, AnyResourceType::Patient),
                ["nick"],
                "{release:?}"
            );

            for (sequence, status) in [(2, "draft"), (4, "retired"), (6, "unknown")] {
                let inactive = parameter(release, "nick", "Patient", status);
                parameters.apply([written("a", sequence, &inactive)]);
                assert!(parameters.is_empty(), "{release:?} {status}");
                parameters.apply([written("a", sequence + 1, &active)]);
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
        let mut parameters = ProjectParameters::default();
        parameters.apply([
            written("a", 1, &patient),
            written("b", 2, &any),
            written("c", 3, &domain),
        ]);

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
        let (first, second) = (active("nick", "Patient"), active("nick", "Patient"));
        let used = |parameters: &ProjectParameters| {
            parameters
                .of_resource_type(&AnyResourceType::Patient)
                .map(|parameter| Arc::as_ptr(&parameter.search_parameter))
                .collect::<Vec<_>>()
        };

        let mut parameters = ProjectParameters::default();
        parameters.apply([written("a", 1, &first), written("b", 2, &second)]);
        assert_eq!(
            used(&parameters),
            [Arc::as_ptr(&parameters.by_id["b"].1.search_parameter)]
        );

        // The older one is written again: it is now the last.
        parameters.apply([written("a", 3, &first)]);
        assert_eq!(
            used(&parameters),
            [Arc::as_ptr(&parameters.by_id["a"].1.search_parameter)]
        );

        // And once it is deleted, the other is used again.
        parameters.apply([deleted("a", 4)]);
        assert_eq!(
            used(&parameters),
            [Arc::as_ptr(&parameters.by_id["b"].1.search_parameter)]
        );
    }

    /// A write changes the parameter written and leaves the rest as they
    /// were held.
    #[test]
    fn only_the_parameter_written_is_built_again() {
        let (nick, born) = (active("nick", "Patient"), active("born", "Patient"));
        let mut parameters = ProjectParameters::default();
        parameters.apply([written("a", 1, &nick), written("b", 2, &born)]);
        let held = Arc::as_ptr(&parameters.by_id["a"].1.search_parameter);

        parameters.apply([written("b", 3, &nick)]);
        assert_eq!(Arc::as_ptr(&parameters.by_id["a"].1.search_parameter), held);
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

    #[test]
    fn the_projects_a_batch_writes_a_parameter_of() {
        let row = |project: &str, resource: Resource| IndexResource {
            id: haste_jwt::ResourceId::new("a".to_string()),
            version_id: haste_jwt::VersionId::new("1".to_string()),
            tenant: TenantId::new("tenant".to_string()).unwrap(),
            project: ProjectId::new(project.to_string()).unwrap(),
            fhir_method: FHIRMethod::Create,
            resource_type: resource.resource_type(),
            resource,
            sequence: 1,
        };
        let patient = || {
            FHIRRelease::R4
                .parse_any_type(br#"{"resourceType":"Patient","id":"a"}"#)
                .unwrap()
        };

        assert!(projects_with_parameter_writes(&[row("one", patient())]).is_empty());
        let projects = projects_with_parameter_writes(&[
            row("one", patient()),
            row("two", active("nick", "Patient")),
            row("two", active("born", "Patient")),
        ]);
        assert_eq!(
            projects.into_iter().collect::<Vec<_>>(),
            [(
                TenantId::new("tenant".to_string()).unwrap(),
                ProjectId::new("two".to_string()).unwrap()
            )]
        );
    }
}
