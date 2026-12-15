use crate::{
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{Backend, Handler, Output},
    },
    load_artifacts::{get_all_operation_definitions, get_all_sds, get_all_sps, search_all},
};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRCapabilitiesResponse, FHIRRequest, FHIRResponse},
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_model::{
    r4::{
        datetime::DateTime,
        generated::{
            resources::{
                CapabilityStatement, CapabilityStatementRest, CapabilityStatementRestInteraction,
                CapabilityStatementRestResource, CapabilityStatementRestResourceInteraction,
                CapabilityStatementRestResourceOperation,
                CapabilityStatementRestResourceSearchParam, CapabilityStatementRestSecurity,
                OperationDefinition, SearchParameter, StructureDefinition,
            },
            terminology::ResourceTypes,
            types::{FHIRBoolean, FHIRCanonical, FHIRCode, FHIRDateTime, FHIRString},
        },
    },
    terminology::{
        BoundCode, CapabilityStatementKind, FHIRVersion, PublicationStatus, RestfulCapabilityMode,
        SystemRestfulInteraction, TypeRestfulInteraction, VersioningPolicy,
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::Repository;
use moka::future::Cache;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tracing::instrument;

/// How long a generated statement is served before profiles and search
/// parameters loaded since are picked up.
const CAPABILITIES_TTL: Duration = Duration::from_secs(30);

// Keyed by (tenant, project): the statement lists that project's custom
// operations, profiles and search parameters, so a single process-wide value
// would serve one project's to every other tenant (and, through the public
// metadata route, to unauthenticated callers).
static CAPABILITIES: LazyLock<Cache<(TenantId, ProjectId), Resource>> =
    LazyLock::new(|| Cache::builder().time_to_live(CAPABILITIES_TTL).build());

/// Build a `CapabilityStatementRestResourceOperation` entry from an `OperationDefinition`.
///
/// `name` is the code clients invoke it by (`$expand`), and `definition` points at
/// the OperationDefinition carrying its parameters.
fn operation_entry(
    operation: &OperationDefinition,
) -> Option<CapabilityStatementRestResourceOperation> {
    let code = operation.code.value.clone()?;

    Some(CapabilityStatementRestResourceOperation {
        name: Box::new(FHIRString {
            value: Some(code),
            ..Default::default()
        }),
        definition: Box::new(FHIRCanonical {
            value: operation.url.as_ref().and_then(|u| u.value.clone()),
            ..Default::default()
        }),
        documentation: operation.description.as_ref().map(|d| {
            Box::new(haste_fhir_model::r4::generated::types::FHIRMarkdown {
                value: d.value.clone(),
                ..Default::default()
            })
        }),
        ..Default::default()
    })
}

/// Operations this resource type supports at type or instance level.
fn operations_for_type<'a>(
    sd_type: &str,
    operations: &'a [OperationDefinition],
) -> Vec<&'a OperationDefinition> {
    operations
        .iter()
        .filter(|operation| {
            // Only type- and instance-level operations belong on a resource;
            // system-level ones are listed once on the rest element.
            if !(operation.type_.value.unwrap_or(false)
                || operation.instance.value.unwrap_or(false))
            {
                return false;
            }

            operation
                .resource
                .as_deref()
                .unwrap_or_default()
                .iter()
                .any(|r| r.as_str() == Some(sd_type))
        })
        .collect()
}

fn create_capability_rest_statement(
    sd: StructureDefinition,
    profiles: &HashMap<String, Vec<FHIRCanonical>>,
    all_sps: &[SearchParameter],
    all_operations: &[OperationDefinition],
) -> Result<CapabilityStatementRestResource, OperationOutcomeError> {
    let sd_type = sd.type_.value.unwrap_or_default();
    let shared_base_types = ["DomainResource".to_string(), "Resource".to_string()];

    let resource_parameters = all_sps
        .iter()
        .filter(|sp| {
            let types = sp
                .base
                .iter()
                .filter_map(|b| b.as_str())
                .collect::<Vec<_>>();

            types.contains(&shared_base_types[0].as_str())
                || types.contains(&shared_base_types[1].as_str())
                || types.contains(&sd_type.as_str())
        })
        .collect::<Vec<&SearchParameter>>();

    Ok(CapabilityStatementRestResource {
        type_: BoundCode::<ResourceTypes>::new(&sd_type).ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                format!(
                    "Failed to parse resource type in capabilities generation: '{}'",
                    sd_type
                ),
            )
        })?,
        profile: Some(Box::new(FHIRCanonical {
            value: sd.url.value,
            ..Default::default()
        })),
        supportedProfile: profiles.get(&sd_type).cloned(),
        searchParam: Some(
            resource_parameters
                .into_iter()
                .map(|sp| CapabilityStatementRestResourceSearchParam {
                    name: Box::new(FHIRString {
                        value: sp.code.value.clone(),
                        ..Default::default()
                    }),
                    definition: sp.url.value.clone().map(|v| {
                        Box::new(FHIRCanonical {
                            value: Some(v),
                            ..Default::default()
                        })
                    }),
                    type_: sp.type_.clone(),
                    documentation: Some(sp.description.clone()),
                    ..Default::default()
                })
                .collect(),
        ),
        interaction: Some(
            vec![
                TypeRestfulInteraction::read(),
                TypeRestfulInteraction::vread(),
                TypeRestfulInteraction::update(),
                TypeRestfulInteraction::patch(),
                TypeRestfulInteraction::delete(),
                TypeRestfulInteraction::search_type(),
                TypeRestfulInteraction::create(),
                TypeRestfulInteraction::history_instance(),
                TypeRestfulInteraction::history_type(),
            ]
            .into_iter()
            .map(|code| CapabilityStatementRestResourceInteraction {
                code,
                ..Default::default()
            })
            .collect(),
        ),
        versioning: Some(VersioningPolicy::versioned()),
        operation: Some(
            operations_for_type(&sd_type, all_operations)
                .into_iter()
                .filter_map(operation_entry)
                .collect(),
        ),
        ..Default::default()
    })
}

/// The project's `CapabilityStatement`, of its release. A statement names its
/// release's own elements, and R4's is the one built so far.
async fn generate_capabilities<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    ctx: Arc<ServerCTX<Client>>,
    repo: &Repo,
    search_engine: &Search,
) -> Result<Resource, OperationOutcomeError> {
    let release = ctx.fhir_version.release();
    let statement = Resource::from(r4::Resource::CapabilityStatement(
        generate_r4_capabilities(ctx, repo, search_engine).await?,
    ));
    if statement.release() == release {
        Ok(statement)
    } else {
        Err(OperationOutcomeError::error(
            IssueType::not_supported(),
            format!(
                "The capability statement of FHIR {} is not built yet.",
                release.name()
            ),
        ))
    }
}

async fn generate_r4_capabilities<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    ctx: Arc<ServerCTX<Client>>,
    repo: &Repo,
    search_engine: &Search,
) -> Result<CapabilityStatement, OperationOutcomeError> {
    let (sds, mut sps, operations, project_sds, project_sps) = tokio::try_join!(
        get_all_sds(&["resource"], repo, search_engine),
        get_all_sps(repo, search_engine),
        get_all_operation_definitions(ctx.clone()),
        // Loaded into the project itself: its active constraint profiles and
        // search parameters.
        search_all(
            repo,
            search_engine,
            &ctx.tenant,
            &ctx.project,
            &ctx.fhir_version,
            AnyResourceType::StructureDefinition,
            &[("derivation", &["constraint"]), ("status", &["active"])],
        ),
        search_all(
            repo,
            search_engine,
            &ctx.tenant,
            &ctx.project,
            &ctx.fhir_version,
            AnyResourceType::SearchParameter,
            &[("status", &["active"])],
        ),
    )?;

    // Constraint profile urls grouped by the resource type they constrain.
    let mut profiles: HashMap<String, Vec<FHIRCanonical>> = HashMap::new();
    for resource in project_sds {
        if let Resource::R4(r4::Resource::StructureDefinition(sd)) = resource
            && let (Some(url), Some(type_)) = (sd.url.value, sd.type_.value)
        {
            profiles.entry(type_).or_default().push(FHIRCanonical {
                value: Some(url),
                ..Default::default()
            });
        }
    }

    // A project's copy of a system parameter is listed once.
    let known: HashSet<String> = sps.iter().filter_map(|sp| sp.url.value.clone()).collect();
    sps.extend(
        project_sps
            .into_iter()
            .filter_map(|resource| match resource {
                Resource::R4(r4::Resource::SearchParameter(sp))
                    if !sp.url.value.as_ref().is_some_and(|url| known.contains(url)) =>
                {
                    Some(sp)
                }
                _ => None,
            }),
    );

    // System-level operations are not tied to a resource type, so they are
    // documented once on the rest element itself.
    let system_operations: Vec<_> = operations
        .iter()
        .filter(|operation| operation.system.value.unwrap_or(false))
        .filter_map(operation_entry)
        .collect();

    Ok(CapabilityStatement {
        status: PublicationStatus::active(),
        kind: CapabilityStatementKind::capability(),
        date: Box::new(FHIRDateTime {
            value: Some(DateTime::Year(2025)),
            ..Default::default()
        }),
        format: vec![FHIRCode {
            value: Some("application/fhir+json".to_string()),
            ..Default::default()
        }],
        fhirVersion: FHIRVersion::v401(),
        rest: Some(vec![CapabilityStatementRest {
            mode: RestfulCapabilityMode::server(),
            security: Some(CapabilityStatementRestSecurity {
                cors: Some(Box::new(FHIRBoolean {
                    value: Some(true),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            resource: Some(
                sds.into_iter()
                    .map(|sd| create_capability_rest_statement(sd, &profiles, &sps, &operations))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            // Interactions on the base URL itself; each resource type lists
            // its own above.
            interaction: Some(
                vec![
                    SystemRestfulInteraction::transaction(),
                    SystemRestfulInteraction::batch(),
                    SystemRestfulInteraction::search_system(),
                    SystemRestfulInteraction::history_system(),
                ]
                .into_iter()
                .map(|code| CapabilityStatementRestInteraction {
                    code,
                    ..Default::default()
                })
                .collect(),
            ),
            operation: Some(system_operations),
            ..Default::default()
        }]),
        ..Default::default()
    })
}

/// Ends the capabilities lane: the CapabilityStatement, generated and then
/// served from memory until `CAPABILITIES_TTL` passes.
#[derive(Debug)]
pub struct Capabilities;

impl<B: Backend> Handler<B> for Capabilities {
    #[instrument(name = "Capabilities Middleware", skip(self, state, ctx, request))]
    fn handle<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
    ) -> Output<'a> {
        Box::pin(async move {
            if !matches!(request, FHIRRequest::Capabilities) {
                return Err(OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "The capabilities handler only serves the capabilities interaction."
                        .to_string(),
                ));
            }

            // Concurrent requests for one project share a single generation.
            let capabilities = CAPABILITIES
                .try_get_with(
                    (ctx.tenant.clone(), ctx.project.clone()),
                    generate_capabilities(ctx, state.repo.as_ref(), state.search.as_ref()),
                )
                .await
                .map_err(|error| {
                    Arc::try_unwrap(error).unwrap_or_else(|shared| {
                        OperationOutcomeError::new(None, shared.outcome().clone())
                    })
                })?;

            Ok(FHIRResponse::Capabilities(FHIRCapabilitiesResponse {
                capabilities,
            }))
        })
    }
}
