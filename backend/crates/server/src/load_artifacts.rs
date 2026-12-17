use std::{collections::HashSet, sync::Arc};

use crate::{config::ServerConfig, fhir_client::ServerCTX, services::create_services};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRSearchTypeRequest, SearchRequest},
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_model::{
    Bundle, BundleEntry,
    r4::generated::resources::{OperationDefinition, SearchParameter, StructureDefinition},
    shared::generated::resources::BundleEntryRequest,
    terminology::{BundleType, HttpVerb},
    types::{Coding, FHIRCode, FHIRUri, Meta},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{MAX_COUNT, SearchEngine, SearchOptions};
use haste_jwt::{ProjectId, TenantId};
use haste_reflect::MetaValue;
use haste_repository::{Repository, fhir::CachePolicy, types::SupportedFHIRVersions};
use sha1::{Digest, Sha1};

fn generate_sha256_hash(value: &Resource) -> String {
    let json = serde_json::to_string(value).expect("failed to serialize value.");
    let mut sha_hasher = Sha1::new();
    sha_hasher.update(json.as_bytes());
    let sha1 = sha_hasher.finalize();

    URL_SAFE_NO_PAD.encode(sha1)
}

static HASH_TAG_SYSTEM: &str = "https://haste.health/fhir/CodeSystem/hash";

/// Tags `resource`, of any release, with the hash of what it was loaded from.
fn add_hash_tag(resource: &mut Resource, sha_hash: String) {
    // The `meta` field itself, an `Option<Box<Meta>>`, whether or not it holds
    // a value: reflection hands back `&mut self.meta`.
    let Some(meta) = resource.get_field_mut("meta") else {
        return;
    };
    let meta: &mut dyn std::any::Any = meta;
    let Some(meta) = meta.downcast_mut::<Option<Box<Meta>>>() else {
        return;
    };

    let hash_tag = Coding {
        system: Some(Box::new(FHIRUri {
            value: Some(HASH_TAG_SYSTEM.to_string()),
            ..Default::default()
        })),
        code: Some(Box::new(FHIRCode {
            value: Some(sha_hash),
            ..Default::default()
        })),
        ..Default::default()
    };

    // An absent `meta`, then an absent `tag` list, is created empty; the hash
    // is added to whatever tags there are.
    meta.get_or_insert_default()
        .tag
        .get_or_insert_default()
        .push(hash_tag);
}

/// This deletes existing artifacts and then reloads them. In a single transaction.
pub async fn reset_artifacts(config: Arc<ServerConfig>) -> Result<(), OperationOutcomeError> {
    let services = create_services(config.clone()).await?;

    let transaction = services.transaction().await?;

    {
        let ctx = Arc::new(ServerCTX::system(
            TenantId::System,
            ProjectId::System,
            SupportedFHIRVersions::SYSTEM_PROJECT,
            transaction.fhir_client.clone(),
            transaction.rate_limit.clone(),
        ));

        tracing::info!("Deleting existing CodeSystems");
        ctx.client
            .delete_type(
                ctx.clone(),
                AnyResourceType::CodeSystem,
                (vec![] as Vec<(String, Vec<String>)>).into(),
            )
            .await?;
        tracing::info!("Deleting existing ValueSets");
        ctx.client
            .delete_type(
                ctx.clone(),
                AnyResourceType::ValueSet,
                (vec![] as Vec<(String, Vec<String>)>).into(),
            )
            .await?;
        tracing::info!("Deleting existing StructureDefinitions");
        ctx.client
            .delete_type(
                ctx.clone(),
                AnyResourceType::StructureDefinition,
                (vec![] as Vec<(String, Vec<String>)>).into(),
            )
            .await?;
        tracing::info!("Deleting existing SearchParameters");
        ctx.client
            .delete_type(
                ctx.clone(),
                AnyResourceType::SearchParameter,
                (vec![] as Vec<(String, Vec<String>)>).into(),
            )
            .await?;
        _load_artifacts(ctx.clone()).await?;
    }

    transaction.commit().await?;

    Ok(())
}

// Used for both reloading artifacts and reset.
async fn _load_artifacts<Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError>>(
    ctx: Arc<ServerCTX<Client>>,
) -> Result<(), OperationOutcomeError> {
    let mut hashes = HashSet::new();
    let mut artifact_transaction_bundle_entries: Vec<BundleEntry> = vec![];
    let mut entry_meta: Vec<(AnyResourceType, String, String)> = vec![];

    for resource in haste_artifacts::resources(ctx.fhir_version.release()) {
        let sha_hash = generate_sha256_hash(resource);
        hashes.insert(sha_hash);

        match resource.resource_type() {
            resource_type @ (AnyResourceType::SearchParameter
            | AnyResourceType::CodeSystem
            | AnyResourceType::ValueSet
            | AnyResourceType::StructureDefinition) => {
                let mut resource = resource.clone();
                let resource_type_str = resource_type.as_ref();
                let id = resource.id().clone().unwrap_or_default();
                let sha_hash = generate_sha256_hash(&resource);

                add_hash_tag(&mut resource, sha_hash.clone());

                entry_meta.push((resource_type, id.clone(), sha_hash.clone()));

                artifact_transaction_bundle_entries.push(BundleEntry {
                    resource: Some(Box::new(resource.clone())),
                    request: Some(BundleEntryRequest {
                        method: HttpVerb::put(),
                        url: Box::new(
                            format!(
                                "{resource_type_str}?_id={id}&_tag:not={HASH_TAG_SYSTEM}|{sha_hash}"
                            )
                            .into(),
                        ),
                        ..Default::default()
                    }),

                    ..Default::default()
                });
            }
            _ => {
                // println!("Skipping resource.");
            }
        }
    }

    let batch_response = ctx
        .client
        .batch(
            ctx.clone(),
            Bundle {
                type_: BundleType::batch(),
                entry: Some(artifact_transaction_bundle_entries),
                ..Default::default()
            },
        )
        .await?;

    let mut total_loaded = 0;
    for ((resource_type, id, sha_hash), entry) in
        entry_meta.iter().zip(batch_response.entry.iter().flatten())
    {
        match entry
            .response
            .as_ref()
            .and_then(|r| r.outcome.as_deref())
            .and_then(Resource::outcome_issues)
        {
            Some(issues) if !issues.is_empty() => {
                let issue = &issues[0];
                let diagnostic = issue
                    .diagnostics
                    .as_deref()
                    .and_then(|d| d.value.as_deref())
                    .unwrap_or("unknown");

                if issue.code == IssueType::invalid() {
                    tracing::error!("{:#?}", issues);
                    panic!("INVALID");
                } else if issue.code == IssueType::conflict() {
                    // Ignore.
                } else {
                    tracing::error!(
                        "Failed to update '{}' with id '{}'. Issue code: '{:?}', diagnostic: '{}'",
                        resource_type.as_ref(),
                        id,
                        issue.code,
                        diagnostic
                    );
                }
            }
            _ => {
                total_loaded += 1;
                tracing::info!(
                    "Updated '{}' with id '{}' and sha '{}'",
                    resource_type.as_ref(),
                    entry
                        .resource
                        .as_deref()
                        .and_then(|r| r.id().as_deref())
                        .unwrap_or("unknown"),
                    sha_hash.as_str()
                );
            }
        }
    }

    tracing::info!(
        "Loaded a total of '{}' artifacts with unique hashes '{}'",
        total_loaded,
        hashes.len()
    );

    Ok(())
}

pub async fn load_artifacts(config: Arc<ServerConfig>) -> Result<(), OperationOutcomeError> {
    let services = create_services(config.clone()).await?;

    let ctx = Arc::new(ServerCTX::system(
        TenantId::System,
        ProjectId::System,
        SupportedFHIRVersions::SYSTEM_PROJECT,
        services.fhir_client.clone(),
        services.rate_limit.clone(),
    ));

    _load_artifacts(ctx.clone()).await
}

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

/// The system project's concrete base StructureDefinitions of `kinds`.
pub async fn get_all_sds<Repo: Repository, Search: SearchEngine>(
    kinds: &[&str],
    repo: &Repo,
    search_engine: &Search,
) -> Result<Vec<StructureDefinition>, OperationOutcomeError> {
    let sds = search_all(
        repo,
        search_engine,
        &TenantId::System,
        &ProjectId::System,
        &SupportedFHIRVersions::SYSTEM_PROJECT,
        AnyResourceType::StructureDefinition,
        &[
            ("kind", kinds),
            ("abstract", &["false"]),
            ("derivation", &["specialization"]),
        ],
    )
    .await?;

    Ok(sds
        .into_iter()
        .filter_map(|r| match r {
            Resource::R4(r4::Resource::StructureDefinition(sd)) => Some(sd),
            _ => None,
        })
        .collect())
}

/// The system project's SearchParameters.
pub async fn get_all_sps<Repo: Repository, Search: SearchEngine>(
    repo: &Repo,
    search_engine: &Search,
) -> Result<Vec<SearchParameter>, OperationOutcomeError> {
    let sps = search_all(
        repo,
        search_engine,
        &TenantId::System,
        &ProjectId::System,
        &SupportedFHIRVersions::SYSTEM_PROJECT,
        AnyResourceType::SearchParameter,
        &[],
    )
    .await?;

    Ok(sps
        .into_iter()
        .filter_map(|r| match r {
            Resource::R4(r4::Resource::SearchParameter(sp)) => Some(sp),
            _ => None,
        })
        .collect())
}

/// Every `OperationDefinition` installed for the user.
/// Includes the embeded operations we create
pub async fn get_all_operation_definitions<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    ctx: Arc<ServerCTX<Client>>,
) -> Result<Vec<OperationDefinition>, OperationOutcomeError> {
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
        .filter_map(|e| e.resource)
        .filter_map(|r| match r.into_r4() {
            Ok(r4::Resource::OperationDefinition(operation)) => Some(operation),
            _ => None,
        })
        .collect();

    Ok(operations)
}
