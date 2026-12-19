//! The capabilities interaction: the project's CapabilityStatement. What it
//! says is gathered once, as a [`Statement`], from definitions of any
//! release, and built into the CapabilityStatement of the project's release.
//! Each release's statement, its `rest` and its resources are its own structs,
//! built by one macro, `capability_statement!`; what they hold is shared.

use crate::{
    definitions::{get_all_operation_definitions, get_all_sds, search_all},
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{Backend, Handler, Output},
    },
};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRCapabilitiesResponse, FHIRRequest, FHIRResponse},
};
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, Resource,
    shared::generated::resources::{
        CapabilityStatementRestInteraction, CapabilityStatementRestResourceInteraction,
        CapabilityStatementRestResourceOperation, CapabilityStatementRestResourceSearchParam,
        CapabilityStatementRestSecurity,
    },
    terminology::{
        BoundCode, FHIRVersion, IssueType, StructureDefinitionKind, SystemRestfulInteraction,
        TypeRestfulInteraction, ValueSetDef,
    },
    types::{FHIRBoolean, FHIRCanonical, FHIRMarkdown, FHIRString},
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
#[cfg(feature = "r5")]
mod r5;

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

fn canonical(value: &str) -> FHIRCanonical {
    FHIRCanonical {
        value: Some(value.to_string()),
        ..Default::default()
    }
}

/// `release`'s version, as its statement's `fhirVersion`. Named, not read
/// from [`FHIRRelease::version`]: `BoundCode::new` refuses a code a later
/// release added, such as `5.0.0`.
fn fhir_version(release: FHIRRelease) -> BoundCode<FHIRVersion> {
    match release {
        FHIRRelease::R4 => FHIRVersion::v401(),
        FHIRRelease::R5 => FHIRVersion::v500(),
    }
}

/// `type_` as a code of `V`, the release's value set of resource types.
fn resource_type<V: ValueSetDef>(type_: &str) -> Result<BoundCode<V>, OperationOutcomeError> {
    BoundCode::new(type_).ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            format!("Failed to parse resource type in capabilities generation: '{type_}'"),
        )
    })
}

/// `name` is the code clients invoke it by (`$expand`), and `definition` points at
/// the `OperationDefinition` carrying its parameters.
fn operation(operation: &OperationEntry) -> CapabilityStatementRestResourceOperation {
    CapabilityStatementRestResourceOperation {
        name: Box::new(FHIRString {
            value: Some(operation.code.to_string()),
            ..Default::default()
        }),
        definition: Box::new(FHIRCanonical {
            value: operation.definition.map(str::to_string),
            ..Default::default()
        }),
        documentation: operation.documentation.map(|documentation| {
            Box::new(FHIRMarkdown {
                value: Some(documentation.to_string()),
                ..Default::default()
            })
        }),
        ..Default::default()
    }
}

fn search_param(sp: &SearchParameterView) -> CapabilityStatementRestResourceSearchParam {
    CapabilityStatementRestResourceSearchParam {
        name: Box::new(FHIRString {
            value: sp.code.value.clone(),
            ..Default::default()
        }),
        definition: sp.url.value.as_deref().map(|url| Box::new(canonical(url))),
        type_: sp.type_.clone(),
        documentation: Some(sp.description.clone()),
        ..Default::default()
    }
}

/// The interactions every resource type supports.
fn type_interactions() -> Vec<CapabilityStatementRestResourceInteraction> {
    [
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
    .collect()
}

/// Interactions on the base URL itself; each resource type lists its own.
fn system_interactions() -> Vec<CapabilityStatementRestInteraction> {
    [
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
    .collect()
}

fn security() -> CapabilityStatementRestSecurity {
    CapabilityStatementRestSecurity {
        cors: Some(Box::new(FHIRBoolean {
            value: Some(true),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// A release's `capability_statement`, written once: each release names the
/// elements alike. `$r` is the release's generated resources and `$release`
/// its `FHIRRelease` and `Resource` variant.
macro_rules! capability_statement {
    ($r:ident, $release:ident) => {
        /// The `CapabilityStatement` saying `statement`.
        pub(super) fn capability_statement(
            statement: &super::Statement,
        ) -> Result<haste_fhir_model::Resource, haste_fhir_operation_error::OperationOutcomeError> {
            use super::{
                canonical, fhir_version, operation, resource_type, search_param, security,
                system_interactions, type_interactions,
            };
            use haste_fhir_model::{
                FHIRRelease, Resource,
                datetime::DateTime,
                terminology::{
                    CapabilityStatementKind, PublicationStatus, RestfulCapabilityMode,
                    VersioningPolicy,
                },
                types::{FHIRCanonical, FHIRCode, FHIRDateTime},
            };
            use haste_fhir_operation_error::OperationOutcomeError;

            let resource = |entry: &super::ResourceEntry| -> Result<_, OperationOutcomeError> {
                Ok($r::CapabilityStatementRestResource {
                    type_: resource_type(entry.type_)?,
                    profile: Some(Box::new(FHIRCanonical {
                        value: entry.profile.map(str::to_string),
                        ..Default::default()
                    })),
                    supportedProfile: entry.supported_profiles.map(|profiles| {
                        profiles.iter().map(|profile| canonical(profile)).collect()
                    }),
                    searchParam: Some(
                        entry
                            .search_parameters
                            .iter()
                            .copied()
                            .map(search_param)
                            .collect(),
                    ),
                    interaction: Some(type_interactions()),
                    versioning: Some(VersioningPolicy::versioned()),
                    operation: Some(entry.operations.iter().map(operation).collect()),
                    ..Default::default()
                })
            };

            Ok(Resource::$release($r::Resource::CapabilityStatement(
                $r::CapabilityStatement {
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
                    fhirVersion: fhir_version(FHIRRelease::$release),
                    rest: Some(vec![$r::CapabilityStatementRest {
                        mode: RestfulCapabilityMode::server(),
                        security: Some(security()),
                        resource: Some(statement.resources.iter().map(resource).collect::<Result<
                            Vec<_>,
                            _,
                        >>(
                        )?),
                        interaction: Some(system_interactions()),
                        operation: Some(
                            statement.system_operations.iter().map(operation).collect(),
                        ),
                        ..Default::default()
                    }]),
                    ..Default::default()
                },
            )))
        }
    };
}
use capability_statement;

/// The CapabilityStatement of `release` saying `statement`.
fn build(release: FHIRRelease, statement: &Statement) -> Result<Resource, OperationOutcomeError> {
    match release {
        FHIRRelease::R4 => r4::capability_statement(statement),
        #[cfg(feature = "r5")]
        FHIRRelease::R5 => r5::capability_statement(statement),
        #[cfg(not(feature = "r5"))]
        FHIRRelease::R5 => Err(crate::fhir_client::utilities::no_model(release)),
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

    /// A statement of one Patient, its `birthdate` parameter and `extra`.
    fn statement_of(release: FHIRRelease, extra: &str) -> Statement<'_> {
        let entry = |type_| ResourceEntry {
            type_,
            profile: None,
            supported_profiles: None,
            search_parameters: system_parameters_by_code(release)
                .iter()
                .copied()
                .filter(|sp| {
                    sp.code.value.as_deref() == Some("birthdate") && sp.base.contains(&type_)
                })
                .collect(),
            operations: vec![],
        };
        Statement {
            resources: vec![entry("Patient"), entry(extra)],
            system_operations: vec![],
        }
    }

    #[test]
    fn a_statement_is_built_as_the_release() {
        let built = build(
            FHIRRelease::R4,
            &statement_of(FHIRRelease::R4, "Membership"),
        )
        .unwrap();
        assert_eq!(built.release(), FHIRRelease::R4);
        let resources = built.as_capability_statement().unwrap().resources();
        assert_eq!(
            resources.iter().map(|r| r.type_).collect::<Vec<_>>(),
            [Some("Patient"), Some("Membership")]
        );
        assert_eq!(resources[0].search_params.map(<[_]>::len), Some(1));

        // A type of another release only is not one of R4's.
        assert!(
            build(
                FHIRRelease::R4,
                &statement_of(FHIRRelease::R4, "ActorDefinition")
            )
            .is_err()
        );
    }

    #[test]
    fn a_statement_names_its_releases_version() {
        for release in [FHIRRelease::R4, FHIRRelease::R5] {
            assert_eq!(fhir_version(release).as_str(), Some(release.version()));
        }
    }

    #[cfg(feature = "r5")]
    #[test]
    fn an_r5_statement_is_r5s() {
        use haste_fhir_model::r5::generated::resources as r5;

        let built = build(
            FHIRRelease::R5,
            &statement_of(FHIRRelease::R5, "ActorDefinition"),
        )
        .unwrap();
        let Resource::R5(r5::Resource::CapabilityStatement(statement)) = &built else {
            panic!("not R5's CapabilityStatement: {:?}", built.resource_type());
        };
        assert_eq!(statement.fhirVersion.as_str(), Some("5.0.0"));
        let resources = built.as_capability_statement().unwrap().resources();
        assert_eq!(
            resources.iter().map(|r| r.type_).collect::<Vec<_>>(),
            [Some("Patient"), Some("ActorDefinition")]
        );
        assert_eq!(resources[0].search_params.map(<[_]>::len), Some(1));
    }

    #[cfg(not(feature = "r5"))]
    #[test]
    fn a_build_without_r5s_model_has_no_r5_statement() {
        assert!(
            build(
                FHIRRelease::R5,
                &statement_of(FHIRRelease::R4, "Membership")
            )
            .is_err()
        );
    }
}
