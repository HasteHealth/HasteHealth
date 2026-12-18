//! The definitions a project has: its release's and its own.

use std::sync::Arc;

use crate::fhir_client::ServerCTX;
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRSearchTypeRequest, SearchRequest},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_model::{
    terminology::{BoundCode, StructureDefinitionKind, TypeDerivationRule},
    views::StructureDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{MAX_COUNT, SearchEngine, SearchOptions};
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{Repository, fhir::CachePolicy, types::SupportedFHIRVersions};

/// Every resource of `resource_type` in the project, which is served as
/// `fhir_version`, that matches `parameters`.
pub async fn search_all<Repo: Repository, Search: SearchEngine>(
    repo: &Repo,
    search_engine: &Search,
    tenant: &TenantId,
    project: &ProjectId,
    fhir_version: &SupportedFHIRVersions,
    resource_type: AnyResourceType,
    parameters: &[(&str, &[&str])],
) -> Result<Vec<Resource>, OperationOutcomeError> {
    let parameters: Vec<(String, Vec<String>)> = parameters
        .iter()
        .map(|(name, values)| {
            (
                (*name).to_string(),
                values.iter().map(|value| (*value).to_string()).collect(),
            )
        })
        .collect();
    let results = search_engine
        .search(
            fhir_version,
            tenant,
            project,
            &SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type,
                parameters: parameters.into(),
            }),
            Some(SearchOptions {
                count_limit: Some(MAX_COUNT),
                ..Default::default()
            }),
        )
        .await?;
    let version_ids: Vec<_> = results.entries.iter().map(|e| &e.version_id).collect();

    repo.read_by_version_ids(tenant, project, &version_ids, CachePolicy::NoCache)
        .await
}

/// The concrete base StructureDefinitions of `kinds` every project of
/// `release` has: the server's own definitions of the release, by type.
pub fn get_all_sds(
    release: FHIRRelease,
    kinds: &[BoundCode<StructureDefinitionKind>],
) -> Vec<&'static dyn StructureDefinitionView> {
    let mut sds: Vec<&'static dyn StructureDefinitionView> = haste_artifacts::resources(release)
        .iter()
        .filter_map(Resource::as_structure_definition)
        .filter(|sd| {
            kinds.contains(sd.kind())
                && sd.is_abstract() == Some(false)
                && sd.derivation() == Some(&TypeDerivationRule::specialization())
        })
        .collect();
    sds.sort_by_key(|sd| sd.type_());
    sds
}

/// Every `OperationDefinition` the project has, of its release: the
/// server's built-in operations and the project's own.
pub async fn get_all_operation_definitions<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    ctx: Arc<ServerCTX<Client>>,
) -> Result<Vec<Resource>, OperationOutcomeError> {
    let operations = ctx
        .client
        .search_type(
            ctx.clone(),
            AnyResourceType::OperationDefinition,
            (vec![] as Vec<(String, Vec<String>)>).into(),
        )
        .await?
        .entry
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.resource.map(|resource| *resource))
        .filter(|resource| resource.as_operation_definition().is_some())
        .collect();

    Ok(operations)
}
