use crate::{
    auth_n::middleware::jwt::User,
    config::ServerConfig,
    fhir_client::{
        middleware::{Handler, Output, Pipeline},
        utilities::request_to_resource_type,
    },
    tenant_keys::TenantKeys,
};
use derivative::Derivative;
use haste_access_control::request_reflection::Channel;
use haste_document_storage::DocumentStorage;
use haste_fhir_client::{
    FHIRClient,
    request::{
        DeleteRequest, DeleteResponse, FHIRBatchRequest, FHIRConditionalUpdateRequest,
        FHIRCreateRequest, FHIRDeleteInstanceRequest, FHIRDeleteSystemRequest,
        FHIRDeleteTypeRequest, FHIRHistoryInstanceRequest, FHIRHistorySystemRequest,
        FHIRHistoryTypeRequest, FHIRInvokeInstanceRequest, FHIRInvokeSystemRequest,
        FHIRInvokeTypeRequest, FHIRPatchRequest, FHIRReadRequest, FHIRRequest, FHIRResponse,
        FHIRSearchSystemRequest, FHIRSearchTypeRequest, FHIRTransactionRequest,
        FHIRUpdateInstanceRequest, FHIRVersionReadRequest, HistoryRequest, HistoryResponse,
        InvocationRequest, InvokeResponse, Operation, SearchRequest, SearchResponse, UpdateRequest,
    },
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_model::{Bundle, Parameters};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, TenantId, UserRole, VersionId,
    claims::SubscriptionTier,
    scopes::{
        SMARTResourceScope, Scope, Scopes, SmartResourceScopeLevel, SmartResourceScopePermission,
        SmartResourceScopePermissions, SmartResourceScopeUser, SmartScope,
    },
};
use haste_operation_executor::providers::deno_embedded::pool::DenoPool;
use haste_repository::{Repository, types::SupportedFHIRVersions};
use middleware::{
    auditing::Auditing,
    auth_z::{access_control::AccessControl, scope_check::SmartScopeAccess},
    binary_content::BinaryContent,
    canonical_cache::CanonicalCacheInvalidation,
    capabilities::Capabilities,
    check_project::{CheckProject, MoveReadsToProject},
    custom_models::{
        access_policy_v3::AccessPolicyV3Validation,
        client_application::ClientApplicationValidation,
        deidentification_policy::DeidentificationPolicyValidation,
        identity_provider::IdentityProviderValidation, membership::MembershipSync,
        project::ProjectSync, user::UserSync,
    },
    element_filtering::ElementFiltering,
    operation_definitions::{Builtins, OperationDefinitions},
    operations::Operations,
    patch_as_update::PatchAsUpdate,
    rate_limit::RateLimit,
    release_definitions::ReleaseDefinitions,
    secret_elements::SecretElements,
    storage::Storage,
    tenant_tier_limits::TenantTierLimits,
    transaction::Transaction,
    validation::Validation,
};
use std::{fmt::Debug, sync::Arc};

mod batch_transaction_processing;
mod compartment;
mod middleware;
pub(crate) use middleware::custom_models::project::fhir_version_code;
mod resolver;
mod subscription_limits;
mod utilities;
pub(crate) use utilities::version_agnostic_to_resource;

pub use middleware::{
    Backend, auth_z::policy_cache::ServerPolicyCache,
    custom_models::deidentification_policy::CompiledPolicies, operations::operation_definition,
};

#[derive(OperationOutcomeError, Debug)]
pub enum StorageError {
    #[error(
        code = "exception",
        diagnostic = "The request returned a response of another kind."
    )]
    UnexpectedResponse,
    #[error(
        code = "not-found",
        diagnostic = "Resource '{arg0:?}' with id '{arg1}' not found."
    )]
    NotFound(AnyResourceType, String),
    #[error(code = "invalid", diagnostic = "Invalid resource type.")]
    InvalidType,
    #[error(
        code = "invalid",
        diagnostic = "The resource's type '{arg0}' does not match the requested type '{arg1}'."
    )]
    TypeMismatch(String, String),
}

#[derive(OperationOutcomeError, Debug)]
pub enum ClientConfigError {
    /// A part every client needs was not given to the builder.
    #[fatal(
        code = "exception",
        diagnostic = "A FHIR client was built without its '{arg0}'."
    )]
    Missing(&'static str),
}

#[derive(Derivative)]
#[derivative(Debug)]
pub struct ServerCTX<Client: FHIRClient<Arc<Self>, OperationOutcomeError>> {
    pub tenant: TenantId,
    pub project: ProjectId,
    pub fhir_version: SupportedFHIRVersions,
    pub user: Arc<User>,
    #[derivative(Debug = "ignore")]
    pub client: Arc<Client>,
    #[derivative(Debug = "ignore")]
    pub rate_limit: Arc<dyn haste_rate_limit::RateLimit>,
    pub tracing_id: Option<String>,
    /// The Patient whose compartment the caller is confined to, set by the
    /// scope middleware when a `patient/` scope grants the request. Storage
    /// filters every search by it.
    pub compartment: Option<String>,
    /// The request asked for `Prefer: respond-async`: an operation it invokes
    /// is queued as a job and answered with `202 Accepted` instead of run in
    /// the request. Other interactions ignore it, as the pattern allows.
    pub prefer_async: bool,
    /// The rows of each resource type the caller's access policies let a
    /// search reach, set by the access control middleware for a search it
    /// grants. Storage and includes narrow every search by them; a type not
    /// listed is not narrowed.
    #[derivative(Debug = "ignore")]
    pub access_filters: Arc<[haste_fhir_search::AccessFilter]>,
    /// The rows of each resource type the request's own search parameters may
    /// read and not return (one a chained parameter is followed into, a
    /// `List` that `_list` names), set by the access control middleware: the
    /// rows a search of that type would return for the caller. Storage
    /// narrows the request's search by them; a type not listed is not
    /// narrowed.
    #[derivative(Debug = "ignore")]
    pub read_through: Arc<[haste_fhir_search::AccessFilter]>,
    /// How the request reached the server, `%request.channel` to an access
    /// policy: REST unless the route that built the context says otherwise.
    pub channel: Channel,
}

impl<Client: FHIRClient<Arc<Self>, OperationOutcomeError>> ServerCTX<Client> {
    pub fn swap_client<NewClient: FHIRClient<Arc<ServerCTX<NewClient>>, OperationOutcomeError>>(
        &self,
        new_client: Arc<NewClient>,
    ) -> ServerCTX<NewClient> {
        ServerCTX {
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_version: self.fhir_version.clone(),
            user: self.user.clone(),
            client: new_client,
            rate_limit: self.rate_limit.clone(),
            tracing_id: self.tracing_id.clone(),
            compartment: self.compartment.clone(),
            prefer_async: self.prefer_async,
            access_filters: self.access_filters.clone(),
            read_through: self.read_through.clone(),
            channel: self.channel,
        }
    }

    /// This context confined to `patient_id`'s compartment.
    #[must_use]
    pub fn with_compartment(&self, patient_id: String) -> Self {
        ServerCTX {
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_version: self.fhir_version.clone(),
            user: self.user.clone(),
            client: self.client.clone(),
            rate_limit: self.rate_limit.clone(),
            tracing_id: self.tracing_id.clone(),
            compartment: Some(patient_id),
            prefer_async: self.prefer_async,
            access_filters: self.access_filters.clone(),
            read_through: self.read_through.clone(),
            channel: self.channel,
        }
    }

    /// This context in another tenant and project. What the request was
    /// granted with (the compartment, the rows its searches may reach, the
    /// channel) goes with it.
    #[must_use]
    pub fn moved_to(
        &self,
        tenant: TenantId,
        project: ProjectId,
        fhir_version: SupportedFHIRVersions,
    ) -> Self {
        ServerCTX {
            tenant,
            project,
            fhir_version,
            user: self.user.clone(),
            client: self.client.clone(),
            rate_limit: self.rate_limit.clone(),
            tracing_id: self.tracing_id.clone(),
            compartment: self.compartment.clone(),
            prefer_async: self.prefer_async,
            access_filters: self.access_filters.clone(),
            read_through: self.read_through.clone(),
            channel: self.channel,
        }
    }

    /// This context with what it reads narrowed to `access_filters`.
    #[must_use]
    pub fn with_access_filters(
        &self,
        access_filters: Arc<[haste_fhir_search::AccessFilter]>,
    ) -> Self {
        ServerCTX {
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_version: self.fhir_version.clone(),
            user: self.user.clone(),
            client: self.client.clone(),
            rate_limit: self.rate_limit.clone(),
            tracing_id: self.tracing_id.clone(),
            compartment: self.compartment.clone(),
            prefer_async: self.prefer_async,
            access_filters,
            read_through: self.read_through.clone(),
            channel: self.channel,
        }
    }

    /// This context with what the request's search parameters read of other
    /// types narrowed to `read_through`.
    #[must_use]
    pub fn with_read_through(&self, read_through: Arc<[haste_fhir_search::AccessFilter]>) -> Self {
        ServerCTX {
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_version: self.fhir_version.clone(),
            user: self.user.clone(),
            client: self.client.clone(),
            rate_limit: self.rate_limit.clone(),
            tracing_id: self.tracing_id.clone(),
            compartment: self.compartment.clone(),
            prefer_async: self.prefer_async,
            access_filters: self.access_filters.clone(),
            read_through,
            channel: self.channel,
        }
    }

    pub fn new(
        tenant: TenantId,
        project: ProjectId,
        fhir_version: SupportedFHIRVersions,
        user: Arc<User>,
        client: Arc<Client>,
        rate_limit: Arc<dyn haste_rate_limit::RateLimit>,
    ) -> Self {
        ServerCTX {
            tenant,
            project,
            fhir_version,
            user,
            client,
            rate_limit,
            tracing_id: None,
            compartment: None,
            prefer_async: false,
            access_filters: Arc::default(),
            read_through: Arc::default(),
            channel: Channel::Rest,
        }
    }

    /// The server's own context in `project`, which is served as
    /// `fhir_version`.
    pub fn system(
        tenant: TenantId,
        project: ProjectId,
        fhir_version: SupportedFHIRVersions,
        client: Arc<Client>,
        rate_limit: Arc<dyn haste_rate_limit::RateLimit>,
    ) -> Self {
        ServerCTX {
            tenant: tenant.clone(),
            project: project.clone(),
            fhir_version: fhir_version.clone(),
            user: Arc::new(User {
                token: None,
                claims: haste_jwt::claims::UserTokenClaims {
                    sub: AuthorId::System,
                    exp: 0,
                    aud: AuthorKind::System.to_string(),
                    user_role: UserRole::Owner,
                    project: Some(project),
                    tenant,
                    subscription_tier: SubscriptionTier::Unlimited,
                    scope: Scopes(vec![Scope::SMART(SmartScope::Resource(
                        SMARTResourceScope {
                            user: SmartResourceScopeUser::System,
                            level: SmartResourceScopeLevel::AllResources,
                            permissions: SmartResourceScopePermissions::new(vec![
                                SmartResourceScopePermission::Create,
                                SmartResourceScopePermission::Read,
                                SmartResourceScopePermission::Update,
                                SmartResourceScopePermission::Delete,
                                SmartResourceScopePermission::Search,
                            ]),
                            constraints: vec![],
                        },
                    ))]),
                    fhir_user: None,
                    patient: None,
                    encounter: None,
                    client_id: None,
                    user_id: AuthorId::System,
                    resource_type: AuthorKind::System,
                    membership: None,
                    fhir_version,
                },
            }),
            client,
            rate_limit,
            tracing_id: None,
            compartment: None,
            prefer_async: false,
            access_filters: Arc::default(),
            read_through: Arc::default(),
            channel: Channel::Rest,
        }
    }

    pub fn with_tracing_id(mut self, tracing_id: Option<String>) -> Self {
        self.tracing_id = tracing_id;
        self
    }

    #[must_use]
    pub fn with_prefer_async(mut self, prefer_async: bool) -> Self {
        self.prefer_async = prefer_async;
        self
    }

    #[must_use]
    pub fn with_channel(mut self, channel: Channel) -> Self {
        self.channel = channel;
        self
    }
}

/// What every layer runs on. The transaction middleware swaps the repository
/// for a transaction's; the rest is fixed for the client's lifetime.
pub struct ClientState<B: Backend> {
    repo: Arc<B::Repo>,
    search: Arc<B::Search>,
    terminology: Arc<B::Terminology>,
    audit_repo: Option<Arc<B::Repo>>,
    config: Arc<ServerConfig>,
    deno_pool: Arc<DenoPool>,
    /// Document storage for large `Binary.data`; `None` when it is off.
    binary_storage: Option<Arc<dyn DocumentStorage>>,
    /// Which access policies apply to a caller, shared by every client of the
    /// server.
    policy_cache: Arc<ServerPolicyCache<B::Repo, B::Search>>,
    /// What the de-identification policies in use compile to, shared likewise.
    compiled_policies: Arc<CompiledPolicies>,
    /// Encryption under each tenant's own key, shared likewise. It keeps the
    /// repository it was built with, also inside a transaction.
    tenant_keys: Arc<TenantKeys<B::Repo>>,
}

impl<B: Backend> ClientState<B> {
    /// This state reading and writing through `repo`.
    fn with_repo(&self, repo: Arc<B::Repo>) -> Self {
        ClientState {
            repo,
            search: self.search.clone(),
            terminology: self.terminology.clone(),
            audit_repo: self.audit_repo.clone(),
            config: self.config.clone(),
            deno_pool: self.deno_pool.clone(),
            binary_storage: self.binary_storage.clone(),
            policy_cache: self.policy_cache.clone(),
            compiled_policies: self.compiled_policies.clone(),
            tenant_keys: self.tenant_keys.clone(),
        }
    }
}

impl<B: Backend> ClientState<B> {
    /// What a client like this one is built from: give it another `repo` for
    /// a client that reads and writes through that one, and shares the rest.
    pub(crate) fn client_config(
        &self,
    ) -> ServerClientConfigBuilder<B::Repo, B::Search, B::Terminology> {
        ServerClientConfig::builder()
            .repo(self.repo.clone())
            .audit_repo(self.audit_repo.clone())
            .search(self.search.clone())
            .terminology(self.terminology.clone())
            .config(self.config.clone())
            .deno_pool(self.deno_pool.clone())
            .binary_storage(self.binary_storage.clone())
            .policy_cache(self.policy_cache.clone())
            .compiled_policies(self.compiled_policies.clone())
            .tenant_keys(self.tenant_keys.clone())
    }
}

impl<B: Backend> Clone for ClientState<B> {
    fn clone(&self) -> Self {
        self.with_repo(self.repo.clone())
    }
}

/// The pipelines a request is dispatched to after the cross-cutting chain.
/// Each ends in storage, the operation executor or the capability statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Clinical,
    Artifact,
    OperationDefinition,
    ProjectAuth,
    TenantAuth,
    AccessPolicy,
    DeidentificationPolicy,
    Operation,
    Capabilities,
}

impl Lane {
    /// The lane that stores `resource_type`.
    fn of(resource_type: &AnyResourceType) -> Lane {
        match resource_type {
            AnyResourceType::ValueSet
            | AnyResourceType::CodeSystem
            | AnyResourceType::StructureDefinition
            | AnyResourceType::SearchParameter => Lane::Artifact,
            AnyResourceType::OperationDefinition => Lane::OperationDefinition,
            AnyResourceType::Membership => Lane::ProjectAuth,
            AnyResourceType::AccessPolicyV3 => Lane::AccessPolicy,
            AnyResourceType::DeidentificationPolicy => Lane::DeidentificationPolicy,
            AnyResourceType::User
            | AnyResourceType::Project
            | AnyResourceType::IdentityProvider => Lane::TenantAuth,
            _ => Lane::Clinical,
        }
    }
}

/// Rejects a create or update whose body is another type than the request
/// names. Access control, the lane and storage all go by the requested type,
/// so a body of another type would be checked as one type and stored as
/// another.
fn check_body_type(request: &FHIRRequest) -> Result<(), StorageError> {
    let (requested, resource) = match request {
        FHIRRequest::Create(create) => (&create.resource_type, &create.resource),
        FHIRRequest::Update(UpdateRequest::Instance(update)) => {
            (&update.resource_type, &update.resource)
        }
        FHIRRequest::Update(UpdateRequest::Conditional(update)) => {
            (&update.resource_type, &update.resource)
        }
        _ => return Ok(()),
    };

    let actual = resource.resource_type();
    if &actual == requested {
        Ok(())
    } else {
        Err(StorageError::TypeMismatch(
            actual.as_ref().to_string(),
            requested.as_ref().to_string(),
        ))
    }
}

/// Rejects a request for a resource type the project's FHIR version does not
/// define. A request names its type by `AnyResourceType`, the types of every
/// version, and only a request read from a URL was asked the version before.
fn check_release(release: FHIRRelease, request: &FHIRRequest) -> Result<(), StorageError> {
    match request_to_resource_type(request) {
        Some(resource_type) if !resource_type.defined_in(release) => Err(StorageError::InvalidType),
        _ => Ok(()),
    }
}

/// The lane for `request`. Every variant is matched: a new one fails to
/// compile here.
fn route(request: &FHIRRequest) -> Result<Lane, StorageError> {
    match request {
        FHIRRequest::Capabilities => Ok(Lane::Capabilities),
        FHIRRequest::Invocation(_) => Ok(Lane::Operation),
        // Bundle entries and compartment searches are re-dispatched through
        // `ctx.client`, so each is routed on its own. System-level requests
        // have no type to route by.
        FHIRRequest::Batch(_)
        | FHIRRequest::Transaction(_)
        | FHIRRequest::Compartment(_)
        | FHIRRequest::Search(SearchRequest::System(_))
        | FHIRRequest::History(HistoryRequest::System(_))
        | FHIRRequest::Delete(DeleteRequest::System(_)) => Ok(Lane::Clinical),
        FHIRRequest::Create(_)
        | FHIRRequest::Read(_)
        | FHIRRequest::VersionRead(_)
        | FHIRRequest::Update(_)
        | FHIRRequest::Patch(_)
        | FHIRRequest::Delete(DeleteRequest::Instance(_) | DeleteRequest::Type(_))
        | FHIRRequest::History(HistoryRequest::Instance(_) | HistoryRequest::Type(_))
        | FHIRRequest::Search(SearchRequest::Type(_)) => request_to_resource_type(request)
            .map(Lane::of)
            .ok_or(StorageError::InvalidType),
    }
}

/// Ends the cross-cutting pipeline: runs the request's lane.
struct Router<B: Backend> {
    clinical: Pipeline<B>,
    artifact: Pipeline<B>,
    operation_definition: Pipeline<B>,
    project_auth: Pipeline<B>,
    tenant_auth: Pipeline<B>,
    access_policy: Pipeline<B>,
    deidentification_policy: Pipeline<B>,
    operation: Pipeline<B>,
    capabilities: Pipeline<B>,
}

impl<B: Backend> Handler<B> for Router<B> {
    fn handle<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
    ) -> Output<'a> {
        match route(&request) {
            Ok(Lane::Clinical) => &self.clinical,
            Ok(Lane::Artifact) => &self.artifact,
            Ok(Lane::OperationDefinition) => &self.operation_definition,
            Ok(Lane::ProjectAuth) => &self.project_auth,
            Ok(Lane::TenantAuth) => &self.tenant_auth,
            Ok(Lane::AccessPolicy) => &self.access_policy,
            Ok(Lane::DeidentificationPolicy) => &self.deidentification_policy,
            Ok(Lane::Operation) => &self.operation,
            Ok(Lane::Capabilities) => &self.capabilities,
            Err(error) => return Box::pin(std::future::ready(Err(error.into()))),
        }
        .run(state, ctx, request)
    }
}

pub struct FHIRServerClient<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> {
    state: ClientState<Self>,
    pipeline: Pipeline<Self>,
    builtin_operations: Builtins,
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> Backend for FHIRServerClient<Repo, Search, Terminology>
{
    type Repo = Repo;
    type Search = Search;
    type Terminology = Terminology;

    fn builtin_operations(&self) -> &Builtins {
        &self.builtin_operations
    }
}

pub struct ServerClientConfig<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> {
    pub repo: Arc<Repo>,
    pub audit_repo: Option<Arc<Repo>>,
    pub search: Arc<Search>,
    pub terminology: Arc<Terminology>,
    pub config: Arc<ServerConfig>,
    pub deno_pool: Arc<DenoPool>,
    /// Document storage for large `Binary.data`; `None` when it is off.
    pub binary_storage: Option<Arc<dyn DocumentStorage>>,
    pub policy_cache: Arc<ServerPolicyCache<Repo, Search>>,
    pub compiled_policies: Arc<CompiledPolicies>,
    pub tenant_keys: Arc<TenantKeys<Repo>>,
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> ServerClientConfig<Repo, Search, Terminology>
{
    /// A builder with no part set.
    #[must_use]
    pub fn builder() -> ServerClientConfigBuilder<Repo, Search, Terminology> {
        ServerClientConfigBuilder {
            repo: None,
            search: None,
            terminology: None,
            config: None,
            deno_pool: None,
            policy_cache: None,
            compiled_policies: None,
            tenant_keys: None,
            audit_repo: None,
            binary_storage: None,
        }
    }
}

/// Builds a [`ServerClientConfig`] part by part. Every client needs each part
/// but `audit_repo` and `binary_storage`: [`build`](Self::build) fails without
/// one.
pub struct ServerClientConfigBuilder<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> {
    repo: Option<Arc<Repo>>,
    search: Option<Arc<Search>>,
    terminology: Option<Arc<Terminology>>,
    config: Option<Arc<ServerConfig>>,
    deno_pool: Option<Arc<DenoPool>>,
    policy_cache: Option<Arc<ServerPolicyCache<Repo, Search>>>,
    compiled_policies: Option<Arc<CompiledPolicies>>,
    tenant_keys: Option<Arc<TenantKeys<Repo>>>,
    audit_repo: Option<Arc<Repo>>,
    binary_storage: Option<Arc<dyn DocumentStorage>>,
}

/// A part every client needs, or the error that names the one not given.
fn required<Part>(part: Option<Part>, name: &'static str) -> Result<Part, ClientConfigError> {
    part.ok_or(ClientConfigError::Missing(name))
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> ServerClientConfigBuilder<Repo, Search, Terminology>
{
    /// What the client reads and writes through: the pool, or a transaction.
    #[must_use]
    pub fn repo(mut self, repo: Arc<Repo>) -> Self {
        self.repo = Some(repo);
        self
    }

    #[must_use]
    pub fn search(mut self, search: Arc<Search>) -> Self {
        self.search = Some(search);
        self
    }

    #[must_use]
    pub fn terminology(mut self, terminology: Arc<Terminology>) -> Self {
        self.terminology = Some(terminology);
        self
    }

    #[must_use]
    pub fn config(mut self, config: Arc<ServerConfig>) -> Self {
        self.config = Some(config);
        self
    }

    /// The server's pool, shared by every client derived from the first.
    #[must_use]
    pub fn deno_pool(mut self, deno_pool: Arc<DenoPool>) -> Self {
        self.deno_pool = Some(deno_pool);
        self
    }

    /// The server's access policy cache, shared likewise.
    #[must_use]
    pub fn policy_cache(mut self, policy_cache: Arc<ServerPolicyCache<Repo, Search>>) -> Self {
        self.policy_cache = Some(policy_cache);
        self
    }

    /// The server's compiled de-identification policies, shared likewise.
    #[must_use]
    pub fn compiled_policies(mut self, compiled_policies: Arc<CompiledPolicies>) -> Self {
        self.compiled_policies = Some(compiled_policies);
        self
    }

    /// The server's tenant keys, shared likewise.
    #[must_use]
    pub fn tenant_keys(mut self, tenant_keys: Arc<TenantKeys<Repo>>) -> Self {
        self.tenant_keys = Some(tenant_keys);
        self
    }

    /// Where audit events are written; `None`, the default, writes none.
    #[must_use]
    pub fn audit_repo(mut self, audit_repo: Option<Arc<Repo>>) -> Self {
        self.audit_repo = audit_repo;
        self
    }

    /// Document storage for large `Binary.data`; `None`, the default, is off.
    #[must_use]
    pub fn binary_storage(mut self, binary_storage: Option<Arc<dyn DocumentStorage>>) -> Self {
        self.binary_storage = binary_storage;
        self
    }

    /// # Errors
    ///
    /// Fails when a part every client needs was not given.
    pub fn build(
        self,
    ) -> Result<ServerClientConfig<Repo, Search, Terminology>, OperationOutcomeError> {
        Ok(ServerClientConfig {
            repo: required(self.repo, "repo")?,
            audit_repo: self.audit_repo,
            search: required(self.search, "search")?,
            terminology: required(self.terminology, "terminology")?,
            config: required(self.config, "config")?,
            deno_pool: required(self.deno_pool, "deno_pool")?,
            binary_storage: self.binary_storage,
            policy_cache: required(self.policy_cache, "policy_cache")?,
            compiled_policies: required(self.compiled_policies, "compiled_policies")?,
            tenant_keys: required(self.tenant_keys, "tenant_keys")?,
        })
    }
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> FHIRServerClient<Repo, Search, Terminology>
{
    pub fn new(config: ServerClientConfig<Repo, Search, Terminology>) -> Self {
        let operations = Operations::new(config.deno_pool.clone());
        let builtin_operations = operations.operation_definitions();

        let router = Router {
            clinical: Pipeline::new(
                vec![
                    Box::new(ClientApplicationValidation),
                    Box::new(BinaryContent),
                ],
                Storage,
            ),
            artifact: Pipeline::new(
                vec![
                    Box::new(CanonicalCacheInvalidation),
                    Box::new(ReleaseDefinitions),
                ],
                Storage,
            ),
            // OperationDefinitions, served beside the built-in operations' own.
            operation_definition: Pipeline::new(
                vec![
                    // A PATCH runs as an update, so the patched resource gets
                    // the built-in collision checks.
                    Box::new(PatchAsUpdate),
                    Box::new(OperationDefinitions::new(builtin_operations.clone())),
                ],
                Storage,
            ),
            project_auth: Pipeline::new(
                vec![
                    Box::new(Transaction),
                    // A PATCH runs as an update, so the membership row stays in sync.
                    Box::new(PatchAsUpdate),
                    Box::new(MembershipSync),
                ],
                Storage,
            ),
            tenant_auth: Pipeline::new(
                vec![
                    // Users and Projects are read from any project of the
                    // tenant; IdentityProviders only from the system project.
                    Box::new(MoveReadsToProject::new(
                        ProjectId::System,
                        SupportedFHIRVersions::SYSTEM_PROJECT,
                        vec![AnyResourceType::User, AnyResourceType::Project],
                    )),
                    // Outside the system project, refuses what the line
                    // above does not move: writes, history and
                    // IdentityProvider reads.
                    Box::new(CheckProject::new(ProjectId::System)),
                    Box::new(Transaction),
                    // A PATCH runs as an update, so it gets the Project update
                    // checks and the IdentityProvider endpoint check, and the
                    // users table stays in sync.
                    Box::new(PatchAsUpdate),
                    Box::new(IdentityProviderValidation),
                    Box::new(ProjectSync),
                    Box::new(UserSync),
                ],
                Storage,
            ),
            access_policy: Pipeline::new(
                vec![
                    // A PATCH runs as an update, so the patched policy is checked too.
                    Box::new(PatchAsUpdate),
                    Box::new(AccessPolicyV3Validation),
                ],
                Storage,
            ),
            deidentification_policy: Pipeline::new(
                vec![
                    Box::new(PatchAsUpdate),
                    Box::new(DeidentificationPolicyValidation),
                ],
                Storage,
            ),
            operation: Pipeline::new(vec![], operations),
            capabilities: Pipeline::new(vec![], Capabilities),
        };

        FHIRServerClient {
            state: ClientState {
                repo: config.repo,
                audit_repo: config.audit_repo,
                search: config.search,
                terminology: config.terminology,
                config: config.config,
                deno_pool: config.deno_pool,
                binary_storage: config.binary_storage,
                policy_cache: config.policy_cache,
                compiled_policies: config.compiled_policies,
                tenant_keys: config.tenant_keys,
            },
            pipeline: Pipeline::new(
                vec![
                    Box::new(Auditing),
                    Box::new(TenantTierLimits),
                    Box::new(RateLimit),
                    Box::new(ElementFiltering),
                    Box::new(SmartScopeAccess),
                    Box::new(AccessControl),
                    Box::new(Validation),
                    // Last, so a response is masked before any layer above
                    // sees it, and a write's secret is stored as it is
                    // written: in every lane, and per entry of a bundle.
                    Box::new(SecretElements),
                ],
                router,
            ),
            builtin_operations,
        }
    }

    /// The `DenoPool` backing this client's custom-operations middleware.
    ///
    /// Used to hand the same pool to derived clients (transaction-scoped,
    /// batch-scoped, etc.) instead of each one spinning up its own set of
    /// worker threads.
    pub fn deno_pool(&self) -> Arc<DenoPool> {
        self.state.deno_pool.clone()
    }

    /// The server's access policy cache, for a client derived from this one.
    #[must_use]
    pub fn policy_cache(&self) -> Arc<ServerPolicyCache<Repo, Search>> {
        self.state.policy_cache.clone()
    }

    /// The server's compiled de-identification policies, for a client derived
    /// from this one.
    #[must_use]
    pub fn compiled_policies(&self) -> Arc<CompiledPolicies> {
        self.state.compiled_policies.clone()
    }

    /// Runs `request` through the pipeline.
    fn run(&self, ctx: Arc<ServerCTX<Self>>, request: FHIRRequest) -> Output<'_> {
        if let Err(error) = self.state.config.fhir.check_served(&ctx.fhir_version) {
            return Box::pin(async move { Err(error) });
        }
        if let Err(error) = check_release(ctx.fhir_version.release(), &request)
            .and_then(|()| check_body_type(&request))
        {
            return Box::pin(async move { Err(error.into()) });
        }
        self.pipeline.run(&self.state, ctx, request)
    }
}

impl<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
> FHIRClient<Arc<ServerCTX<Self>>, OperationOutcomeError>
    for FHIRServerClient<Repo, Search, Terminology>
{
    #[tracing::instrument(name = "fhir_server_client", skip(self))]
    async fn request(
        &self,
        _ctx: Arc<ServerCTX<Self>>,
        request: FHIRRequest,
    ) -> Result<FHIRResponse, OperationOutcomeError> {
        tracing::info!("Processing request");
        self.run(_ctx, request).await
    }

    async fn capabilities(
        &self,
        _ctx: Arc<ServerCTX<Self>>,
    ) -> Result<Resource, OperationOutcomeError> {
        match self.run(_ctx, FHIRRequest::Capabilities).await? {
            FHIRResponse::Capabilities(response) => Ok(response.capabilities),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn search_system(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        parameters: ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Search(SearchRequest::System(FHIRSearchSystemRequest {
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Search(SearchResponse::System(response)) => Ok(response.bundle),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn search_type(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type,
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Search(SearchResponse::Type(response)) => Ok(response.bundle),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn create(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Create(FHIRCreateRequest {
            resource_type,
            resource,
        });
        match self.run(ctx, request).await? {
            FHIRResponse::Create(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn update(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Update(UpdateRequest::Instance(FHIRUpdateInstanceRequest {
            resource_type,
            id,
            resource,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Create(response) => Ok(response.resource),
            FHIRResponse::Update(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn conditional_update(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request =
            FHIRRequest::Update(UpdateRequest::Conditional(FHIRConditionalUpdateRequest {
                resource_type,
                parameters,
                resource,
            }));
        match self.run(ctx, request).await? {
            FHIRResponse::Create(response) => Ok(response.resource),
            FHIRResponse::Update(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn patch(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
        patches: json_patch::Patch,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Patch(FHIRPatchRequest {
            resource_type,
            id,
            patch: patches,
        });
        match self.run(ctx, request).await? {
            FHIRResponse::Patch(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn read(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
    ) -> Result<Option<Resource>, OperationOutcomeError> {
        let request = FHIRRequest::Read(FHIRReadRequest { resource_type, id });
        match self.run(ctx, request).await? {
            FHIRResponse::Read(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn vread(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
        version_id: String,
    ) -> Result<Option<Resource>, OperationOutcomeError> {
        let request = FHIRRequest::VersionRead(FHIRVersionReadRequest {
            resource_type,
            id,
            version_id: VersionId::new(version_id),
        });
        match self.run(ctx, request).await? {
            FHIRResponse::VersionRead(response) => Ok(Some(response.resource)),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn delete_instance(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
    ) -> Result<(), OperationOutcomeError> {
        let request = FHIRRequest::Delete(DeleteRequest::Instance(FHIRDeleteInstanceRequest {
            resource_type,
            id,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Delete(DeleteResponse::Instance(_)) => Ok(()),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn delete_type(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> Result<(), OperationOutcomeError> {
        let request = FHIRRequest::Delete(DeleteRequest::Type(FHIRDeleteTypeRequest {
            resource_type,
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Delete(DeleteResponse::Type(_)) => Ok(()),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn delete_system(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        parameters: ParsedParameters,
    ) -> Result<(), OperationOutcomeError> {
        let request = FHIRRequest::Delete(DeleteRequest::System(FHIRDeleteSystemRequest {
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Delete(DeleteResponse::System(_)) => Ok(()),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn history_system(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        parameters: ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::History(HistoryRequest::System(FHIRHistorySystemRequest {
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::System(response)) => Ok(response.bundle),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn history_type(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        parameters: ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::History(HistoryRequest::Type(FHIRHistoryTypeRequest {
            resource_type,
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::Type(response)) => Ok(response.bundle),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn history_instance(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
        parameters: ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::History(HistoryRequest::Instance(FHIRHistoryInstanceRequest {
            resource_type,
            id,
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::Instance(response)) => Ok(response.bundle),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_instance(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        id: String,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request =
            FHIRRequest::Invocation(InvocationRequest::Instance(FHIRInvokeInstanceRequest {
                operation: Operation::new(&operation),
                resource_type,
                id,
                parameters,
            }));
        match self.run(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::Instance(response)) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_type(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        resource_type: AnyResourceType,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Invocation(InvocationRequest::Type(FHIRInvokeTypeRequest {
            operation: Operation::new(&operation),
            resource_type,
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::Type(response)) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_system(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Invocation(InvocationRequest::System(FHIRInvokeSystemRequest {
            operation: Operation::new(&operation),
            parameters,
        }));
        match self.run(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::System(response)) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn transaction(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        bundle: Bundle,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Transaction(FHIRTransactionRequest { resource: bundle });
        match self.run(ctx, request).await? {
            FHIRResponse::Transaction(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }

    async fn batch(
        &self,
        ctx: Arc<ServerCTX<Self>>,
        bundle: Bundle,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Batch(FHIRBatchRequest { resource: bundle });
        match self.run(ctx, request).await? {
            FHIRResponse::Batch(response) => Ok(response.resource),
            _ => Err(StorageError::UnexpectedResponse.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_search::config::SearchEngineBackend;
    use haste_fhir_terminology::client::FHIRCanonicalTerminology;
    use haste_repository::pg::PGConnection;

    /// A missing part is found when the client is built, not when a request
    /// first needs it.
    #[test]
    fn a_config_without_a_part_every_client_needs_is_not_built() {
        let built =
            ServerClientConfig::<PGConnection, SearchEngineBackend, FHIRCanonicalTerminology>::builder()
                .build();

        let error = built.err().expect("built without a repository");
        assert!(format!("{error:?}").contains("'repo'"), "{error:?}");
    }

    fn read(resource_type: AnyResourceType) -> FHIRRequest {
        FHIRRequest::Read(FHIRReadRequest {
            resource_type,
            id: "1".to_string(),
        })
    }

    /// The admin app reads any resource's history and versions, a project's
    /// ValueSets and profiles too.
    #[test]
    fn every_request_of_a_definition_type_reaches_its_lane() {
        let resource_type = AnyResourceType::ValueSet;
        for request in [
            read(resource_type),
            FHIRRequest::VersionRead(FHIRVersionReadRequest {
                resource_type,
                id: "1".to_string(),
                version_id: VersionId::new("1".to_string()),
            }),
            FHIRRequest::History(HistoryRequest::Instance(FHIRHistoryInstanceRequest {
                resource_type,
                id: "1".to_string(),
                parameters: ParsedParameters::new(vec![]),
            })),
            FHIRRequest::History(HistoryRequest::Type(FHIRHistoryTypeRequest {
                resource_type,
                parameters: ParsedParameters::new(vec![]),
            })),
        ] {
            assert_eq!(route(&request).ok(), Some(Lane::Artifact), "{request:?}");
        }
    }

    /// A request is not always read from a URL (a bundle entry, an operation,
    /// a job), so the type it names is checked where every request starts.
    #[test]
    fn a_request_for_a_type_the_projects_version_lacks_is_refused() {
        // R5 added `DeviceAssociation` and dropped `CatalogEntry`.
        for (release, defined, lacking) in [
            (
                FHIRRelease::R4,
                AnyResourceType::CatalogEntry,
                AnyResourceType::DeviceAssociation,
            ),
            (
                FHIRRelease::R5,
                AnyResourceType::DeviceAssociation,
                AnyResourceType::CatalogEntry,
            ),
        ] {
            assert!(check_release(release, &read(defined)).is_ok());
            assert!(check_release(release, &read(AnyResourceType::Patient)).is_ok());
            assert!(matches!(
                check_release(release, &read(lacking)),
                Err(StorageError::InvalidType)
            ));
            // A request that names no type has none to refuse.
            assert!(check_release(release, &FHIRRequest::Capabilities).is_ok());
        }
    }
}
