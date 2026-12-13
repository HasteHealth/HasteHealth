pub mod search;

use crate::{ParameterLevel, ResolvedParameter, SearchParameterResolve};
use haste_artifacts::R4_SEARCH_PARAMETERS;
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::r4::generated::resources::{Resource, SearchParameter};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::types::SupportedFHIRVersions;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

#[derive(Debug)]
pub enum ArtifactError {
    InvalidResource(String),
}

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
}

impl SearchParameterResolve for SearchParametersIndex {
    fn by_resource_type(
        &self,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: &AnyResourceType,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        let mut return_vec = Vec::new();

        if let Some(domain_params) = self
            .by_resource_type
            .get("DomainResource")
            .map(|d| d.values().cloned())
        {
            return_vec.extend(domain_params);
        }

        if let Some(resource_params) = self
            .by_resource_type
            .get("Resource")
            .map(|r| r.values().cloned())
        {
            return_vec.extend(resource_params);
        }

        if let Some(params) = self.by_resource_type.get(resource_type.as_ref()) {
            return_vec.extend(params.values().cloned());
        }

        std::future::ready(Ok(return_vec))
    }

    fn by_name(
        &self,
        _tenant: &TenantId,
        _project: &ProjectId,
        resource_type: Option<&AnyResourceType>,
        name: &str,
    ) -> impl Future<Output = Result<Option<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(self.get(resource_type, name).cloned()))
    }

    fn all(
        &self,
        _tenant: &TenantId,
        _project: &ProjectId,
    ) -> impl Future<Output = Result<Vec<ResolvedParameter>, OperationOutcomeError>> {
        std::future::ready(Ok(self.all_parameters()))
    }
}

fn build_search_parameter_index_map(
    level: &ParameterLevel,
    index: &mut SearchParametersIndex,
    resource: Resource,
) -> Result<(), ArtifactError> {
    match resource {
        Resource::Bundle(bundle) => {
            let params = bundle
                .entry
                .unwrap_or(vec![])
                .into_iter()
                .filter_map(|e| e.resource)
                .filter_map(|resource| match *resource {
                    Resource::SearchParameter(search_param) => Some(Arc::new(search_param)),
                    _ => None,
                });

            for param in params {
                index.by_url.insert(
                    param.id.clone().unwrap(),
                    ResolvedParameter::new(level.clone(), param.clone()),
                );
                for resource_type in &param.base {
                    let resource_type = (*resource_type).as_str();
                    if let Some(resource_type) = resource_type {
                        index
                            .by_resource_type
                            .entry(resource_type.to_string())
                            .or_default()
                            .insert(
                                param.code.value.as_ref().unwrap().clone(),
                                ResolvedParameter::new(level.clone(), param.clone()),
                            );
                    }
                }
            }

            Ok(())
        }
        Resource::SearchParameter(search_param) => {
            let param = Arc::new(search_param);
            index.by_url.insert(
                param.id.clone().unwrap(),
                ResolvedParameter::new(level.clone(), param.clone()),
            );
            for resource_type in &param.base {
                let resource_type = (*resource_type).as_str();
                if let Some(resource_type) = resource_type.as_ref() {
                    index
                        .by_resource_type
                        .entry(resource_type.to_string())
                        .or_default()
                        .insert(
                            param.code.value.as_ref().unwrap().clone(),
                            ResolvedParameter::new(level.clone(), param.clone()),
                        );
                }
            }
            Ok(())
        }
        _ => Err(ArtifactError::InvalidResource(
            "Expected a Bundle resource".to_string(),
        )),
    }
}

/// The FHIR version [`R4_SEARCH_PARAMETERS_INDEX`] holds the parameters of.
/// What is built from that index, or searches by it alone, is of this version.
pub(crate) const R4_SEARCH_PARAMETERS_VERSION: SupportedFHIRVersions = SupportedFHIRVersions::R4;

pub static R4_SEARCH_PARAMETERS_INDEX: LazyLock<Arc<SearchParametersIndex>> = LazyLock::new(|| {
    Arc::new(create_index_map(
        &ParameterLevel::System,
        R4_SEARCH_PARAMETERS.iter().cloned().collect(),
    ))
});

/// Creates an index of search parameters for the specified parameter level.
///
/// # Panics
///
/// Panics if a search parameter cannot be added to the index.
#[must_use]
pub fn create_index_map(
    level: &ParameterLevel,
    search_parameters: Vec<SearchParameter>,
) -> SearchParametersIndex {
    let mut index = SearchParametersIndex::default();

    for param in search_parameters {
        build_search_parameter_index_map(level, &mut index, Resource::SearchParameter(param))
            .expect("Failed to build search parameter index");
    }

    index
}
