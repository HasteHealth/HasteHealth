pub mod search;

use crate::{ParameterLevel, ResolvedParameter, SearchParameterResolve};
use haste_fhir_model::{AnyResourceType, FHIRRelease, views::SearchParameterView};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

#[derive(Default, Clone)]
pub struct SearchParametersIndex {
    by_url: HashMap<String, ResolvedParameter>,
    by_resource_type: HashMap<String, HashMap<String, ResolvedParameter>>,
}

impl SearchParametersIndex {
    /// Every indexed parameter, resolved synchronously.
    ///
    /// `SearchParameterResolve::all` is async only to accommodate resolvers
    /// that hit a database; this index is pure in-memory, so callers that run
    /// outside a runtime (a `LazyLock` initializer, for instance) can read it
    /// directly.
    #[must_use]
    pub fn all_parameters(&self) -> Vec<ResolvedParameter> {
        self.by_url.values().cloned().collect()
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

    /// The parameters of `resource_type`: the ones every type inherits from
    /// `DomainResource` and `Resource`, then its own.
    #[must_use]
    pub fn of_resource_type(&self, resource_type: &AnyResourceType) -> Vec<ResolvedParameter> {
        ["DomainResource", "Resource", resource_type.as_ref()]
            .into_iter()
            .filter_map(|resource_type| self.by_resource_type.get(resource_type))
            .flat_map(|parameters| parameters.values().cloned())
            .collect()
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
        std::future::ready(Ok(self.of_resource_type(resource_type)))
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
        std::future::ready(Ok(
            system_parameters(release).of_resource_type(resource_type)
        ))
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
static SYSTEM_PARAMETERS: [LazyLock<Arc<SearchParametersIndex>>; FHIRRelease::ALL.len()] = {
    const fn of(release: FHIRRelease) -> LazyLock<Arc<SearchParametersIndex>> {
        // A `LazyLock` takes a function, not a closure that holds the
        // release: one function per release.
        match release {
            FHIRRelease::R4 => LazyLock::new(|| load(FHIRRelease::R4)),
            FHIRRelease::R5 => LazyLock::new(|| load(FHIRRelease::R5)),
        }
    }
    fn load(release: FHIRRelease) -> Arc<SearchParametersIndex> {
        Arc::new(create_index_map(
            &ParameterLevel::System,
            haste_artifacts::search_parameters(release),
        ))
    }

    [of(FHIRRelease::R4), of(FHIRRelease::R5)]
};

/// The parameters every project of `release` has: HL7's for the release and
/// Haste Health's own.
#[must_use]
pub fn system_parameters(release: FHIRRelease) -> &'static Arc<SearchParametersIndex> {
    &SYSTEM_PARAMETERS[release as usize]
}

/// Creates an index of search parameters for the specified parameter level.
///
/// # Panics
///
/// Panics if a search parameter has no id or no code.
#[must_use]
pub fn create_index_map(
    level: &ParameterLevel,
    search_parameters: Vec<SearchParameterView>,
) -> SearchParametersIndex {
    let mut index = SearchParametersIndex::default();

    for parameter in search_parameters {
        let parameter = ResolvedParameter::new(level.clone(), Arc::new(parameter));
        let search_parameter = &parameter.search_parameter;

        index
            .by_url
            .insert(search_parameter.id.clone().unwrap(), parameter.clone());
        for resource_type in &search_parameter.base {
            index
                .by_resource_type
                .entry((*resource_type).to_string())
                .or_default()
                .insert(
                    search_parameter.code.value.as_ref().unwrap().clone(),
                    parameter.clone(),
                );
        }
    }

    index
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each release has the parameters its own definitions give it. R5's are
    /// not embedded yet, so it has none: not R4's.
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

        assert!(
            system_parameters(FHIRRelease::R5)
                .all_parameters()
                .is_empty()
        );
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
        assert!(by_name(FHIRRelease::R5).await.is_none());

        let of_type = SystemParameters
            .by_resource_type(FHIRRelease::R4, &tenant, &project, &patient)
            .await
            .unwrap();
        assert_eq!(
            of_type.len(),
            system_parameters(FHIRRelease::R4)
                .of_resource_type(&patient)
                .len()
        );
        assert!(
            SystemParameters
                .all(FHIRRelease::R5, &tenant, &project)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
