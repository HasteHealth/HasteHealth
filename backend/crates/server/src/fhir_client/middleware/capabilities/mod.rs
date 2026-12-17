//! The capabilities interaction: the project's CapabilityStatement. What it
//! says is gathered once, as a [`Statement`], from definitions of any
//! release, and built into the CapabilityStatement of the project's release.

use crate::{
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{Backend, Handler, Output},
        utilities::no_model,
    },
    load_artifacts::{get_all_operation_definitions, get_all_sds, search_all},
};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRCapabilitiesResponse, FHIRRequest, FHIRResponse},
};
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, Resource,
    terminology::{IssueType, StructureDefinitionKind},
    views::{OperationDefinitionView, SearchParameterView},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{SearchEngine, memory::system_parameters_by_code};
use haste_jwt::{ProjectId, TenantId};
use haste_repository::Repository;
use moka::future::Cache;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tracing::instrument;

mod r4;

/// How long a generated statement is served before profiles and search
/// parameters loaded since are picked up.
const CAPABILITIES_TTL: Duration = Duration::from_secs(30);

// Keyed by (tenant, project): the statement lists that project's custom
// operations, profiles and search parameters, so a single process-wide value
// would serve one project's to every other tenant (and, through the public
// metadata route, to unauthenticated callers).
static CAPABILITIES: LazyLock<Cache<(TenantId, ProjectId), Resource>> =
    LazyLock::new(|| Cache::builder().time_to_live(CAPABILITIES_TTL).build());

/// An operation, as a statement lists it.
struct OperationEntry<'a> {
    /// The code clients invoke it by: `expand` for `$expand`.
    code: &'a str,
    /// The url of its OperationDefinition.
    definition: Option<&'a str>,
    documentation: Option<&'a str>,
}

impl<'a> OperationEntry<'a> {
    fn of(operation: &'a dyn OperationDefinitionView) -> Option<Self> {
        Some(OperationEntry {
            code: operation.code()?,
            definition: operation.url(),
            documentation: operation.description(),
        })
    }
}

/// A resource type, as a statement lists it.
struct ResourceEntry<'a> {
    type_: &'a str,
    /// The url of its base StructureDefinition.
    profile: Option<&'a str>,
    /// The urls of the project's profiles of it.
    supported_profiles: Option<&'a Vec<String>>,
    search_parameters: Vec<&'a SearchParameterView>,
    /// Its type- and instance-level operations.
    operations: Vec<OperationEntry<'a>>,
}

/// What a project's CapabilityStatement says, of any release.
struct Statement<'a> {
    resources: Vec<ResourceEntry<'a>>,
    /// Operations on the base URL, listed once rather than on a type.
    system_operations: Vec<OperationEntry<'a>>,
}

/// The CapabilityStatement of `release` saying `statement`.
fn build(release: FHIRRelease, statement: &Statement) -> Result<Resource, OperationOutcomeError> {
    match release {
        FHIRRelease::R4 => r4::capability_statement(statement),
        FHIRRelease::R5 => Err(no_model(release)),
    }
}

/// The project's `CapabilityStatement`, of its release.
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
    let (operations, project_sds, project_sps) = tokio::try_join!(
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
    let operations = operations
        .iter()
        .filter_map(Resource::as_operation_definition)
        .collect::<Vec<_>>();

    // Constraint profile urls grouped by the resource type they constrain.
    let mut profiles: HashMap<String, Vec<String>> = HashMap::new();
    for sd in project_sds
        .iter()
        .filter_map(Resource::as_structure_definition)
    {
        if let (Some(url), Some(type_)) = (sd.url(), sd.type_()) {
            profiles
                .entry(type_.to_string())
                .or_default()
                .push(url.to_string());
        }
    }

    // A project's copy of a system parameter is listed once.
    let system_sps = system_parameters_by_code(release);
    let known: HashSet<&str> = system_sps
        .iter()
        .filter_map(|sp| sp.url.value.as_deref())
        .collect();
    let project_sps = project_sps
        .into_iter()
        .flat_map(SearchParameterView::all_in)
        .filter(|sp| {
            !sp.url
                .value
                .as_deref()
                .is_some_and(|url| known.contains(url))
        })
        .collect::<Vec<_>>();
    let sps = system_sps
        .iter()
        .copied()
        .chain(&project_sps)
        .collect::<Vec<_>>();

    let resources = get_all_sds(release, &[StructureDefinitionKind::resource()])
        .into_iter()
        .map(|sd| {
            let type_ = sd.type_().unwrap_or_default();
            ResourceEntry {
                type_,
                profile: sd.url(),
                supported_profiles: profiles.get(type_),
                search_parameters: sps
                    .iter()
                    .copied()
                    .filter(|sp| {
                        sp.base.iter().any(|base| {
                            matches!(*base, "DomainResource" | "Resource") || *base == type_
                        })
                    })
                    .collect(),
                // Only type- and instance-level operations belong on a
                // resource; system-level ones are listed once.
                operations: operations
                    .iter()
                    .filter(|operation| {
                        (operation.type_() || operation.instance())
                            && operation.resource_types().contains(&type_)
                    })
                    .filter_map(|operation| OperationEntry::of(*operation))
                    .collect(),
            }
        })
        .collect();

    build(
        release,
        &Statement {
            resources,
            system_operations: operations
                .iter()
                .filter(|operation| operation.system())
                .filter_map(|operation| OperationEntry::of(*operation))
                .collect(),
        },
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_definitions_are_the_releases() {
        let release = FHIRRelease::R4;
        let types = get_all_sds(release, &[StructureDefinitionKind::resource()])
            .iter()
            .filter_map(|sd| sd.type_())
            .collect::<Vec<_>>();
        assert!(types.contains(&"Patient"));
        assert!(types.contains(&"Membership"));
        // Abstract.
        assert!(!types.contains(&"DomainResource"));
        assert!(types.is_sorted());

        assert!(system_parameters_by_code(release).iter().any(|sp| {
            sp.code.value.as_deref() == Some("birthdate") && sp.base.contains(&"Patient")
        }));
    }

    #[test]
    fn a_statement_is_built_as_the_release() {
        let statement = Statement {
            resources: vec![ResourceEntry {
                type_: "Patient",
                profile: Some("http://hl7.org/fhir/StructureDefinition/Patient"),
                supported_profiles: None,
                search_parameters: system_parameters_by_code(FHIRRelease::R4)
                    .iter()
                    .copied()
                    .filter(|sp| sp.code.value.as_deref() == Some("birthdate"))
                    .take(1)
                    .collect(),
                operations: vec![],
            }],
            system_operations: vec![],
        };

        let built = build(FHIRRelease::R4, &statement).unwrap();
        assert_eq!(built.release(), FHIRRelease::R4);
        let resources = built.as_capability_statement().unwrap().resources();
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0].type_, Some("Patient"));
        assert_eq!(resources[0].search_params.map(<[_]>::len), Some(1));

        assert!(build(FHIRRelease::R5, &statement).is_err());
    }
}
