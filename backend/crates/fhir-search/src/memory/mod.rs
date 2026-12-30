pub mod search;

use crate::{ParameterLevel, ResolvedParameter, SearchParameterResolve};
use haste_fhir_model::{AnyResourceType, FHIRRelease, PerRelease, views::SearchParameterView};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use std::{collections::HashMap, sync::Arc};

/// Search parameters, found by id and by the type and code they are searched
/// with: a release's base parameters, or a project's own.
#[derive(Default, Clone)]
pub struct SearchParametersIndex {
    /// By `SearchParameter.id`: the parameter, and what places it among the
    /// rest. A base parameter is placed where its release's definitions list
    /// it, a project's at the sequence it was written at.
    by_id: HashMap<String, (i64, ResolvedParameter)>,
    /// By base type, then by code. Of two parameters with one code on a type,
    /// the one placed last.
    by_resource_type: HashMap<&'static str, HashMap<String, ResolvedParameter>>,
}

impl SearchParametersIndex {
    /// `search_parameters`, each placed where the list has it. One without a
    /// code is left out: it has no name to be indexed or searched by.
    ///
    /// # Panics
    ///
    /// Panics if a search parameter has no id.
    #[must_use]
    pub fn new(level: &ParameterLevel, search_parameters: Vec<SearchParameterView>) -> Self {
        let mut index = SearchParametersIndex {
            by_id: (0..)
                .zip(search_parameters)
                .filter(|(_, parameter)| parameter.code.value.is_some())
                .map(|(place, parameter)| {
                    let id = parameter.id.clone().expect("it has an id");
                    let parameter = ResolvedParameter::new(level.clone(), Arc::new(parameter));
                    (id, (place, parameter))
                })
                .collect(),
            by_resource_type: HashMap::new(),
        };
        index.index_by_type();
        index
    }

    /// Puts in or replaces the parameter of each id, placed at the number
    /// given with it, or with `None` takes it out. Only the parameters given
    /// are new: the rest stay the ones held.
    pub(crate) fn apply<'a>(
        &mut self,
        changes: impl IntoIterator<Item = (&'a str, i64, Option<ResolvedParameter>)>,
    ) {
        for (id, place, parameter) in changes {
            match parameter {
                Some(parameter) => {
                    self.by_id.insert(id.to_owned(), (place, parameter));
                }
                None => {
                    self.by_id.remove(id);
                }
            }
        }
        self.index_by_type();
    }

    /// Puts in `search_parameters`, each placed after every one held, in the
    /// order given. One held under the same id is replaced, and one without
    /// an id or a code is left out.
    pub(crate) fn add(
        &mut self,
        level: &ParameterLevel,
        search_parameters: Vec<SearchParameterView>,
    ) {
        let next = self.by_id.values().map(|(place, _)| place + 1).max();
        for (place, parameter) in (next.unwrap_or(0)..).zip(search_parameters) {
            let (Some(id), Some(_)) = (parameter.id.clone(), &parameter.code.value) else {
                continue;
            };
            let parameter = ResolvedParameter::new(level.clone(), Arc::new(parameter));
            self.by_id.insert(id, (place, parameter));
        }
        self.index_by_type();
    }

    /// Builds what is found by type and code from what is held by id.
    fn index_by_type(&mut self) {
        let Self {
            by_id,
            by_resource_type,
        } = self;
        let mut placed: Vec<&(i64, ResolvedParameter)> = by_id.values().collect();
        placed.sort_unstable_by_key(|(place, _)| *place);
        by_resource_type.clear();
        for (_, parameter) in placed {
            let search_parameter = &parameter.search_parameter;
            // Without a code it has no name to be indexed or searched by.
            let Some(code) = search_parameter.code.value.as_ref() else {
                continue;
            };
            for base in &search_parameter.base {
                by_resource_type
                    .entry(*base)
                    .or_default()
                    .insert(code.clone(), parameter.clone());
            }
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Every indexed parameter, resolved synchronously.
    ///
    /// `SearchParameterResolve::all` is async only to accommodate resolvers
    /// that hit a database; this index is pure in-memory, so callers that run
    /// outside a runtime (a `LazyLock` initializer, for instance) can read it
    /// directly.
    #[must_use]
    pub fn all_parameters(&self) -> Vec<ResolvedParameter> {
        self.by_id
            .values()
            .map(|(_, parameter)| parameter.clone())
            .collect()
    }

    /// The parameter named `name` on `resource_type`, or failing that on
    /// `Resource` or `DomainResource`, which every type inherits. Resolved
    /// synchronously, like [`Self::all_parameters`].
    #[must_use]
    pub fn get(
        &self,
        resource_type: Option<&AnyResourceType>,
        name: &str,
    ) -> Option<&ResolvedParameter> {
        resource_type
            .map(AsRef::as_ref)
            .into_iter()
            .chain(["Resource", "DomainResource"])
            .find_map(|resource_type| self.by_resource_type.get(resource_type)?.get(name))
    }

    /// The base types [`Self::get`] looks a name up on for `resource_type`.
    pub(crate) fn bases(resource_type: Option<&AnyResourceType>) -> impl Iterator<Item = &str> {
        resource_type
            .map(AsRef::as_ref)
            .into_iter()
            .chain(["Resource", "DomainResource"])
    }

    /// The parameters of `resource_type`: the ones every type inherits from
    /// `DomainResource` and `Resource`, then its own.
    pub fn of_resource_type<'a>(
        &'a self,
        resource_type: &'a AnyResourceType,
    ) -> impl Iterator<Item = &'a ResolvedParameter> {
        ["DomainResource", "Resource", resource_type.as_ref()]
            .into_iter()
            .filter_map(|resource_type| self.by_resource_type.get(resource_type))
            .flat_map(HashMap::values)
    }
}

/// One index as a resolver, whatever release is asked for: for a test that
/// searches with an index of its own.
#[cfg(test)]
impl SearchParameterResolve for SearchParametersIndex {
    fn by_resource_type(
        &self,
        _release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: &AnyResourceType,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(self.of_resource_type(resource_type).cloned().collect()))
    }

    fn by_name(
        &self,
        _release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        name: &str,
    ) -> impl Future<Output = Result<Option<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(self.get(resource_type, name).cloned()))
    }

    fn all(
        &self,
        _release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(self.all_parameters()))
    }
}

/// The parameters every project of a release has: [`system_parameters`] of
/// the release asked for, whatever the tenant and project.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemParameters;

impl SearchParameterResolve for SystemParameters {
    fn by_resource_type(
        &self,
        release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: &AnyResourceType,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(system_parameters(release)
            .of_resource_type(resource_type)
            .cloned()
            .collect()))
    }

    fn by_name(
        &self,
        release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        name: &str,
    ) -> impl Future<Output = Result<Option<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(system_parameters(release)
            .get(resource_type, name)
            .cloned()))
    }

    fn all(
        &self,
        release: FHIRRelease,
        _tenant: &TenantId,
        _project: &ProjectId,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(system_parameters(release).all_parameters()))
    }
}

/// The parameters of every release, each built the first time it is asked
/// for: building one reads every `SearchParameter` the release embeds.
static SYSTEM_PARAMETERS: PerRelease<Arc<SearchParametersIndex>> = PerRelease::new();

/// The parameters every project of `release` has: HL7's for the release and
/// Haste Health's own.
#[must_use]
pub fn system_parameters(release: FHIRRelease) -> &'static Arc<SearchParametersIndex> {
    SYSTEM_PARAMETERS.get_or_init(release, || {
        Arc::new(SearchParametersIndex::new(
            &ParameterLevel::System,
            haste_artifacts::search_parameters(release),
        ))
    })
}

static SYSTEM_PARAMETERS_BY_CODE: PerRelease<Vec<&'static SearchParameterView>> = PerRelease::new();

/// The parameters every project of `release` has, ordered by code and then
/// url: what a capability statement or an API description lists. They are
/// the ones searches use, read from [`system_parameters`], sorted once.
#[must_use]
pub fn system_parameters_by_code(release: FHIRRelease) -> &'static [&'static SearchParameterView] {
    SYSTEM_PARAMETERS_BY_CODE.get_or_init(release, || {
        let index: &'static SearchParametersIndex = system_parameters(release);
        let mut parameters: Vec<&'static SearchParameterView> = index
            .by_id
            .values()
            .map(|(_, parameter)| &*parameter.search_parameter)
            .collect();
        parameters
            .sort_by(|a, b| (&a.code.value, &a.url.value).cmp(&(&b.code.value, &b.url.value)));
        parameters
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `SearchParameter` of Patient with id `id`, whose code is `code`.
    fn parameter(id: &str, code: &str) -> SearchParameterView {
        let json = format!(
            r#"{{"resourceType":"SearchParameter","id":"{id}","url":"http://example.org/SearchParameter/{id}","name":"{id}","status":"active","description":"{id}",{code},"base":["Patient"],"type":"string","expression":"Patient.id"}}"#
        );
        SearchParameterView::all_in(
            FHIRRelease::R4
                .parse_any_type(json.as_bytes())
                .expect("a SearchParameter"),
        )
        .pop()
        .expect("it is one")
    }

    /// A code may be extensions alone, with no value.
    #[test]
    fn a_parameter_without_a_code_is_left_out() {
        let without = parameter(
            "without",
            r#""_code":{"extension":[{"url":"http://example.org/reason","valueString":"none"}]}"#,
        );
        assert!(without.code.value.is_none());

        let index = SearchParametersIndex::new(
            &ParameterLevel::Project,
            vec![without, parameter("with", r#""code":"nick""#)],
        );
        let ids: Vec<_> = index
            .all_parameters()
            .into_iter()
            .filter_map(|parameter| parameter.search_parameter.id.clone())
            .collect();
        assert_eq!(ids, ["with"]);
        assert!(index.get(Some(&AnyResourceType::Patient), "nick").is_some());
    }

    /// The one added last is the one a code finds, and one added under an id
    /// that is held replaces it.
    #[test]
    fn a_parameter_added_is_placed_after_those_held() {
        let used = |index: &SearchParametersIndex, code: &str| {
            index
                .get(Some(&AnyResourceType::Patient), code)
                .and_then(|parameter| parameter.search_parameter.id.clone())
        };
        let mut index = SearchParametersIndex::new(
            &ParameterLevel::Project,
            vec![
                parameter("a", r#""code":"nick""#),
                parameter("b", r#""code":"born""#),
            ],
        );

        index.add(
            &ParameterLevel::Project,
            vec![
                parameter("c", r#""code":"nick""#),
                parameter("b", r#""code":"alias""#),
            ],
        );

        assert_eq!(used(&index, "nick").as_deref(), Some("c"));
        assert_eq!(used(&index, "alias").as_deref(), Some("b"));
        assert_eq!(used(&index, "born"), None);
        assert_eq!(index.all_parameters().len(), 3);
    }

    /// Each release has the parameters its own definitions give it.
    #[test]
    fn a_release_has_its_own_system_parameters() {
        let r4 = system_parameters(FHIRRelease::R4);
        assert!(
            r4.get(Some(&AnyResourceType::Patient), "birthdate")
                .is_some()
        );
        // Every type inherits the parameters of `Resource`.
        assert!(r4.get(Some(&AnyResourceType::Patient), "_id").is_some());
        assert!(r4.get(None, "_lastUpdated").is_some());
        // Haste Health's own are among them.
        assert!(r4.get(Some(&AnyResourceType::Membership), "user").is_some());

        // R5 has its own: Encounter's `subject-status` is R5's alone, and
        // its `diagnosis` R4's alone.
        let r5 = system_parameters(FHIRRelease::R5);
        let encounter = AnyResourceType::Encounter;
        assert!(r5.get(Some(&encounter), "subject-status").is_some());
        assert!(r4.get(Some(&encounter), "subject-status").is_none());
        assert!(r4.get(Some(&encounter), "diagnosis").is_some());
        assert!(r5.get(Some(&encounter), "diagnosis").is_none());
    }

    /// The resolver answers with the parameters of the release it is asked
    /// for, whatever the tenant and project.
    #[tokio::test]
    async fn the_system_resolver_answers_for_the_release_asked() {
        let (tenant, project) = (TenantId::System, ProjectId::System);
        let patient = AnyResourceType::Patient;

        let by_name = |release| async move {
            SystemParameters
                .by_name(
                    release,
                    &TenantId::System,
                    &ProjectId::System,
                    Some(&AnyResourceType::Patient),
                    "birthdate",
                )
                .await
                .unwrap()
        };
        assert!(by_name(FHIRRelease::R4).await.is_some());
        assert!(by_name(FHIRRelease::R5).await.is_some());

        let of_type = SystemParameters
            .by_resource_type(FHIRRelease::R4, &tenant, &project, &patient)
            .await
            .unwrap();
        assert_eq!(
            of_type.len(),
            system_parameters(FHIRRelease::R4)
                .of_resource_type(&patient)
                .count()
        );
        assert!(
            !SystemParameters
                .all(FHIRRelease::R5, &tenant, &project)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
