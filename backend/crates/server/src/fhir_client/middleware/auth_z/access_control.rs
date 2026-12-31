use super::{
    forbidden,
    policy_cache::{PolicyCache, PolicySource},
    scope_check::search_parameters,
};
use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
    utilities::{is_search_match, map_search_entries, request_to_resource_type},
};
use haste_access_control::{
    AssignedPolicies,
    context::{PolicyContext, PolicyEnvironment},
    request_reflection::Channel,
    v3::{self, Decision},
};
use haste_fhir_client::{
    FHIRClient,
    request::{FHIRReadRequest, FHIRRequest, FHIRResponse, FHIRSearchTypeRequest, SearchRequest},
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_model::{BundleEntry, shared::generated::resources::AccessPolicyV3RuleObligation};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{AccessFilter, AllOf, AnyOf, SearchEngine};
use haste_jwt::{ProjectId, TenantId, UserRole, VersionId};
use std::sync::Arc;

/// Reusable pieces for evaluating extra policy checks without re-deriving
/// them per resource.
struct IncludeAuthContext<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
> {
    client: Arc<Client>,
    system_ctx: Arc<ServerCTX<Client>>,
    tenant: TenantId,
    project: ProjectId,
    /// The caller as `AccessPolicyV3` expressions see it, `%principal`.
    principal: v3::Principal,
    /// How the request reached the server, `%request.channel`.
    channel: Channel,
}

/// Decides `request` under `policies`; `Err` (forbidden) unless they permit
/// it and every obligation of the permit is enforced.
///
/// Shared by the primary per-request check and the per-resource include
/// check, so the two can't drift apart.
///
/// Evaluates a clone rather than recovering a "rewritten" request via
/// `Arc::try_unwrap` — that always failed once a rule referenced `%request`
/// at all, and no rule can rewrite the request anyway
/// (`RequestReflection::get_field_mut` is always `None`).
async fn evaluate_request_policy<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    auth: &IncludeAuthContext<Client>,
    request: &FHIRRequest,
    policies: &AssignedPolicies,
) -> Result<(), OperationOutcomeError> {
    evaluate_request_policy_on(auth, request, None, policies).await
}

/// [`evaluate_request_policy`] of a request whose instance, `target`, the
/// caller already holds: `%target` without a lookup.
async fn evaluate_request_policy_on<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    auth: &IncludeAuthContext<Client>,
    request: &FHIRRequest,
    target: Option<&Resource>,
    policies: &AssignedPolicies,
) -> Result<(), OperationOutcomeError> {
    let evaluation = haste_access_control::evaluate_policies(
        policy_context(auth, request.clone()),
        &auth.principal,
        policies,
        target,
    )
    .await;
    verdict(evaluation)
}

/// What `request`'s evaluation sees and reads through.
fn policy_context<Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static>(
    auth: &IncludeAuthContext<Client>,
    request: FHIRRequest,
) -> PolicyContext<Arc<ServerCTX<Client>>, Client> {
    PolicyContext::new(
        auth.client.clone(),
        auth.system_ctx.clone(),
        PolicyEnvironment::new(
            auth.tenant.clone(),
            auth.project.clone(),
            auth.system_ctx.fhir_version.release(),
            request,
            auth.channel,
        ),
    )
}

/// `Err` (forbidden) unless the policies permitted the request and every
/// obligation of the permit is enforced.
fn verdict((decision, obligations): v3::Evaluation<'_>) -> Result<(), OperationOutcomeError> {
    match decision {
        Decision::Permit => enforce(&obligations),
        Decision::NotApplicable => Err(forbidden("No policy has granted access to your request.")),
        Decision::Deny | Decision::Indeterminate => {
            Err(forbidden("An access policy denies your request."))
        }
    }
}

/// A permit stands only when every obligation that comes with it is enforced
/// on the request. None is enforced yet, so a permit carrying one is refused
/// rather than granted without it.
fn enforce(obligations: &[&AccessPolicyV3RuleObligation]) -> Result<(), OperationOutcomeError> {
    match obligations.first() {
        None => Ok(()),
        Some(obligation) => Err(forbidden(format!(
            "The access policy's '{}' obligation cannot be enforced on this request.",
            obligation.code.as_str().unwrap_or_default()
        ))),
    }
}

/// Whether `policies` permit a direct `Read` of `resource`.
async fn resource_is_readable<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    resource: &Resource,
    auth: &IncludeAuthContext<Client>,
    policies: &AssignedPolicies,
) -> bool {
    let Some(id) = resource.id().clone() else {
        return false;
    };

    let read_request = FHIRRequest::Read(FHIRReadRequest {
        resource_type: resource.resource_type(),
        id,
    });

    evaluate_request_policy_on(auth, &read_request, Some(resource), policies)
        .await
        .is_ok()
}

/// Drops include/revinclude entries the caller's policies don't grant `Read`
/// on — an include must not bypass the check a direct read would face.
async fn filter_unauthorized_includes<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    entries: Vec<BundleEntry>,
    auth: &IncludeAuthContext<Client>,
    policies: &AssignedPolicies,
) -> Vec<BundleEntry> {
    let mut kept = Vec::with_capacity(entries.len());

    for entry in entries {
        if is_search_match(&entry) {
            kept.push(entry);
            continue;
        }
        let Some(resource) = entry.resource.as_deref() else {
            continue;
        };
        if resource_is_readable(resource, auth, policies).await {
            kept.push(entry);
        }
    }

    kept
}

/// A member's access policies, ready to evaluate requests: those the member
/// sends, and those the server makes on their behalf outside this middleware
/// (a transaction's conditional references are looked up that way).
pub(crate) struct RequestPolicy<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
> {
    auth: IncludeAuthContext<Client>,
    policies: AssignedPolicies,
    /// The version of each policy, to record what decided the request.
    version_ids: Vec<VersionId>,
}

impl<B: Backend> RequestPolicy<B> {
    /// The caller's policies, or `None` when their role is not subject to
    /// any: Admin and Owner proceed without restrictions.
    pub(crate) async fn of_caller(
        state: &ClientState<B>,
        ctx: &ServerCTX<B>,
    ) -> Result<Option<Self>, OperationOutcomeError> {
        match ctx.user.claims.user_role {
            UserRole::Admin | UserRole::Owner => Ok(None),
            UserRole::Member => Ok(Some(Self::member(state, ctx).await?)),
        }
    }

    async fn member(
        state: &ClientState<B>,
        ctx: &ServerCTX<B>,
    ) -> Result<Self, OperationOutcomeError> {
        // Looked up for the request rather than read from the token, so a
        // change to the caller's policies or assignments applies within the
        // policy cache's lifetime.
        let resolved = state
            .policy_cache
            .resolve(&ctx.tenant, &ctx.project, &ctx.user.claims)
            .await?;

        // Use System context for policy evaluation.
        let system_ctx = Arc::new(ServerCTX::system(
            ctx.tenant.clone(),
            ctx.project.clone(),
            ctx.fhir_version.clone(),
            ctx.client.clone(),
            ctx.rate_limit.clone(),
        ));
        let mut principal = v3::Principal {
            user: ctx.user.claims.user_id.as_ref().to_string(),
            practitioner: resolved.practitioner,
            attributes: v3::AttributeValues::default(),
        };
        principal.attributes = principal_attributes(
            state.policy_cache.as_ref(),
            ctx.client.as_ref(),
            &system_ctx,
            &principal,
            &resolved.policies,
        )
        .await;

        let auth = IncludeAuthContext {
            client: ctx.client.clone(),
            system_ctx,
            tenant: ctx.tenant.clone(),
            project: ctx.project.clone(),
            principal,
            channel: ctx.channel,
        };

        Ok(RequestPolicy {
            auth,
            policies: resolved.policies,
            version_ids: resolved.version_ids,
        })
    }
}

/// The principal-scope attributes `policies` reference, V3 and translated V2
/// alike, for `principal`: kept in `cache`, or looked up through `client` as
/// `system_ctx`, the system in the request's project, and kept. An attribute
/// whose lookup fails is left without a value, which makes the rules that read
/// it indeterminate.
async fn principal_attributes<Source, Client>(
    cache: &PolicyCache<Source>,
    client: &Client,
    system_ctx: &Arc<ServerCTX<Client>>,
    principal: &v3::Principal,
    policies: &AssignedPolicies,
) -> v3::AttributeValues
where
    Source: PolicySource,
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
{
    let kept_or_looked_up = |query: v3::AttributeQuery| async move {
        let lookup =
            v3::run_attribute_query(client, system_ctx.clone(), &query, v3::Limits::PRINCIPAL);
        cache
            .attribute(
                &system_ctx.tenant,
                &system_ctx.project,
                query.clone(),
                lookup,
            )
            .await
    };
    v3::principal_attributes(
        system_ctx.fhir_version.release(),
        principal,
        policies.v3.iter().chain(&policies.v2).map(AsRef::as_ref),
        kept_or_looked_up,
    )
    .await
}

impl<B: Backend> RequestPolicy<B> {
    /// `own`, the access filters a request was granted with, and one more
    /// for each type its search `parameters` read through that the policies
    /// narrow: a type a chained parameter is followed into, or `List` for
    /// `_list`, held to what a search of that type returns for the caller
    /// ([`search_filter`](Self::search_filter)). A search of `resource_type`
    /// by `parameters` is run with them. `Err` (forbidden) when the policies
    /// grant no search of such a type.
    ///
    /// What such a search returns tells which rows of that type match, so it
    /// reads only the rows a search of that type would return.
    pub(crate) async fn check_read_through(
        &self,
        state: &ClientState<B>,
        ctx: &ServerCTX<B>,
        own: Arc<[AccessFilter]>,
        resource_type: Option<&AnyResourceType>,
        parameters: &ParsedParameters,
    ) -> Result<Arc<[AccessFilter]>, OperationOutcomeError> {
        // Nearly every search reads only the rows it returns.
        let reads_another_type = parameters.parameters().iter().any(|parameter| {
            matches!(
                parameter,
                ParsedParameter::Resource(parameter)
                    if parameter.is_chained() || parameter.name == "_list"
            )
        });
        if !reads_another_type {
            return Ok(own);
        }

        let read = state
            .search
            .read_through(
                &ctx.fhir_version,
                &ctx.tenant,
                &ctx.project,
                resource_type,
                parameters,
            )
            .await?;
        self.reading_through(own, &read).await
    }
}

impl<Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static>
    RequestPolicy<Client>
{
    /// `own` and, for each of the types `read` through that the policies
    /// narrow, what a search of it returns for the caller. `Err` (forbidden)
    /// when the policies grant no search of one of them.
    async fn reading_through(
        &self,
        own: Arc<[AccessFilter]>,
        read: &[AnyResourceType],
    ) -> Result<Arc<[AccessFilter]>, OperationOutcomeError> {
        let mut added = Vec::new();
        for &resource_type in read {
            let filter = self.search_filter(resource_type).await.map_err(|_| {
                forbidden(format!(
                    "The search reads {resource_type} resources through a chained parameter or \
                     _list, and the caller's access policies do not grant a search of \
                     {resource_type}.",
                    resource_type = resource_type.as_ref()
                ))
            })?;
            // The request's own filter of the type is often the same one.
            added.extend(filter.filter(|filter| !own.contains(filter) && !added.contains(filter)));
        }
        Ok(if added.is_empty() {
            own
        } else {
            own.iter().cloned().chain(added).collect()
        })
    }

    /// What a search of `resource_type` by no parameter returns for the
    /// caller: `Err` (forbidden) when the policies grant no such search,
    /// `None` when they narrow none of its rows.
    ///
    /// A request is held to it for a type it reads and does not search: one
    /// its parameters read through, or one it includes. The policies that
    /// grant a search of the type decide it, not those that grant the request
    /// in hand: another policy may grant that one.
    pub(crate) async fn search_filter(
        &self,
        resource_type: AnyResourceType,
    ) -> Result<Option<AccessFilter>, OperationOutcomeError> {
        let search = FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type,
            parameters: ParsedParameters::new(Vec::new()),
        }));
        self.check_filtered_of(&search, resource_type).await
    }

    /// `Err` (forbidden) unless the caller's policies permit `request`.
    pub(crate) async fn check(&self, request: &FHIRRequest) -> Result<(), OperationOutcomeError> {
        let decision = evaluate_request_policy(&self.auth, request, &self.policies).await;
        tracing::debug!(
            access_policy_versions = ?self.version_ids,
            permitted = decision.is_ok(),
            "access policies decided the request"
        );
        decision
    }

    /// What a resource of `resource_type` that a search includes is held to:
    /// the filters of the type in `own`, the search's own, and what a search
    /// of the type returns for the caller
    /// ([`search_filter`](Self::search_filter)). `None` when none of the
    /// type is shown: the policies grant no search of it, or let one reach
    /// none of its rows.
    ///
    /// An included resource is one the caller did not search for, and that it
    /// is included says what references what, so it is shown only if a search
    /// of its type would return it.
    pub(crate) async fn included(
        &self,
        own: &[AccessFilter],
        resource_type: AnyResourceType,
    ) -> Option<Arc<[AccessFilter]>> {
        let searched = self.search_filter(resource_type).await.ok()?;
        let filters: Arc<[AccessFilter]> = AccessFilter::of(own, &resource_type)
            .cloned()
            .chain(searched.filter(|searched| !own.contains(searched)))
            .collect();
        (!filters.iter().any(AccessFilter::matches_nothing)).then_some(filters)
    }

    /// [`check`](Self::check) with `%target` the instance the request answers
    /// with, `returned`, where that is not the one a read by its id finds.
    pub(crate) async fn check_returned(
        &self,
        request: &FHIRRequest,
        returned: &Resource,
    ) -> Result<(), OperationOutcomeError> {
        evaluate_request_policy_on(&self.auth, request, Some(returned), &self.policies).await
    }

    /// [`check`](Self::check) for a search; when the policies permit it, the
    /// access filter of each type their constraint rules narrow the rows it
    /// returns to. A type not listed is not narrowed.
    pub(crate) async fn check_search(
        &self,
        request: &SearchRequest,
    ) -> Result<Arc<[AccessFilter]>, OperationOutcomeError> {
        self.check_filtered(&FHIRRequest::Search(request.clone()))
            .await
    }

    /// [`check`](Self::check) for a request that returns rows it finds rather
    /// than one it names (a search, a history, an operation such as
    /// `$everything`); when the policies permit it, the access filter of each
    /// type their constraint rules narrow the rows it returns to. A type not
    /// listed is not narrowed.
    ///
    /// A search of one type returns rows of that type alone, so only that
    /// type's is worked out.
    pub(crate) async fn check_filtered(
        &self,
        request: &FHIRRequest,
    ) -> Result<Arc<[AccessFilter]>, OperationOutcomeError> {
        if let FHIRRequest::Search(SearchRequest::Type(search)) = request {
            let filter = self
                .check_filtered_of(request, search.resource_type)
                .await?;
            return Ok(filter.map_or_else(Arc::default, |filter| Arc::from([filter])));
        }

        let (evaluation, visible) = haste_access_control::evaluate_search(
            policy_context(&self.auth, request.clone()),
            &self.auth.principal,
            &self.policies,
        )
        .await;
        self.decided(evaluation)?;
        Ok(visible
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(resource_type, visible)| access_filter_of(resource_type, visible))
            .collect())
    }

    /// [`check_filtered`](Self::check_filtered) for the rows of one type: the
    /// access filter of `resource_type`, when the policies narrow it.
    async fn check_filtered_of(
        &self,
        request: &FHIRRequest,
        resource_type: AnyResourceType,
    ) -> Result<Option<AccessFilter>, OperationOutcomeError> {
        let (evaluation, visible) = haste_access_control::evaluate_search_of(
            policy_context(&self.auth, request.clone()),
            &self.auth.principal,
            &self.policies,
            resource_type,
        )
        .await;
        self.decided(evaluation)?;
        Ok(visible.and_then(|visible| access_filter_of(resource_type, visible)))
    }

    /// `Err` (forbidden) unless `evaluation` permits its request.
    fn decided(&self, evaluation: v3::Evaluation<'_>) -> Result<(), OperationOutcomeError> {
        let decision = verdict(evaluation);
        tracing::debug!(
            access_policy_versions = ?self.version_ids,
            permitted = decision.is_ok(),
            "access policies decided the request and the rows it may return"
        );
        decision
    }
}

/// A visible set that narrows `resource_type`, as the search backends take
/// it. `None` when it is every row.
fn access_filter_of(resource_type: AnyResourceType, visible: v3::Visible) -> Option<AccessFilter> {
    let any_of = |branches: Vec<v3::Branch>| AnyOf(branches.into_iter().map(AllOf).collect());
    (!visible.is_everything()).then(|| AccessFilter {
        resource_type,
        permit: visible.permit.map(any_of),
        deny: any_of(visible.deny),
    })
}

/// Enforces a member's access policies: the request must be granted, and a
/// search page keeps only the includes a direct read of them would be granted.
pub struct AccessControl;

impl<B: Backend> Middleware<B> for AccessControl {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        match ctx.user.claims.user_role {
            // Admin and Owner roles are allowed to proceed without restrictions
            UserRole::Admin | UserRole::Owner => next.run(state, ctx, request),
            UserRole::Member => Box::pin(async move {
                let policy = RequestPolicy::member(state, &ctx).await?;
                // What returns rows it finds is narrowed to those the policies
                // let it see: a search in its query and in what it includes, a
                // history in the versions it returns, an operation in the
                // searches and reads it makes. A write is held to them too: it
                // may change only a resource a search could reach, and leave it
                // reachable. What its search parameters read of another type
                // is held to what a search of that type returns. A compartment
                // search is made of searches, and a batch or transaction of
                // requests, each narrowed when it comes through here.
                let ctx = match &request {
                    FHIRRequest::Search(_)
                    | FHIRRequest::History(_)
                    | FHIRRequest::Invocation(_)
                    | FHIRRequest::Create(_)
                    | FHIRRequest::Update(_)
                    | FHIRRequest::Patch(_)
                    | FHIRRequest::Delete(_) => {
                        let own = policy.check_filtered(&request).await?;
                        let access_filters = match search_parameters(&request) {
                            Some(parameters) => {
                                policy
                                    .check_read_through(
                                        state,
                                        &ctx,
                                        own,
                                        request_to_resource_type(&request),
                                        parameters,
                                    )
                                    .await?
                            }
                            None => own,
                        };
                        if access_filters.is_empty() {
                            ctx
                        } else {
                            Arc::new(ctx.with_access_filters(access_filters))
                        }
                    }
                    _ => {
                        policy.check(&request).await?;
                        ctx
                    }
                };

                // A version read names a version, and the check above read the
                // current one as `%target`: the version it returns is checked too.
                let version_read =
                    matches!(request, FHIRRequest::VersionRead(_)).then(|| request.clone());
                let response = next.run(state, ctx, request).await?;
                if let (Some(request), FHIRResponse::VersionRead(read)) = (&version_read, &response)
                {
                    policy.check_returned(request, &read.resource).await?;
                }

                Ok(map_search_entries(response, |entries| {
                    filter_unauthorized_includes(entries, &policy.auth, &policy.policies)
                })
                .await)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_n::middleware::jwt::User;
    use crate::fhir_client::middleware::custom_models::access_policy_v3::load_v2;
    use haste_fhir_client::request::{
        DeleteRequest, FHIRCreateRequest, FHIRDeleteInstanceRequest, FHIRSearchSystemRequest,
        FHIRVersionReadRequest,
    };
    use haste_fhir_client::{
        request::{FHIRRequest, FHIRResponse, FHIRSearchTypeRequest, SearchRequest},
        url::{ParsedParameter, ParsedParameters},
    };
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::{AnyResourceType, terminology::IssueType};
    use haste_fhir_model::{
        Bundle, Parameters,
        r4::generated::resources::{CareTeam, Encounter, Observation, Patient, Practitioner},
        shared::generated::resources::{
            AccessPolicyV2, AccessPolicyV2Attribute, AccessPolicyV2AttributeOperation,
            AccessPolicyV2Rule, AccessPolicyV2RuleCondition, AccessPolicyV2RuleTargetExpression,
            AccessPolicyV3, AccessPolicyV3Attribute, AccessPolicyV3AttributeOperation,
            AccessPolicyV3Manifest, AccessPolicyV3ManifestAttribute, AccessPolicyV3Rule,
            AccessPolicyV3RuleCondition, AccessPolicyV3RuleTarget, BundleEntrySearch,
        },
        terminology::{
            AccessPolicyAttributeOperationTypes, AccessPolicyRuleEffect, AccessPolicyv2Engine,
            Accesspolicyv3attributescope, Accesspolicyv3combining, Accesspolicyv3obligation,
            Accesspolicyv3rulekind, Accesspolicyv3ruletype, BoundCode, ObservationStatus,
            SearchEntryMode,
        },
        types::{CodeableConcept, FHIRBoolean, FHIRCode, FHIRId, FHIRString, Reference},
    };
    use haste_jwt::{
        AuthorId, AuthorKind, ProjectId, ResourceId, TenantId, UserRole,
        claims::{SubscriptionTier, UserTokenClaims},
        scopes::Scopes,
    };
    use haste_rate_limit::{RateLimit, RateLimitError};
    use haste_repository::types::SupportedFHIRVersions;
    use json_patch::Patch;
    use std::{collections::HashMap, pin::Pin, time::Duration};

    struct NoopRateLimit;
    impl RateLimit for NoopRateLimit {
        fn check<'a>(
            &'a self,
            _rate_key: &'a str,
            _max: i32,
            _points: i32,
            _window_in_seconds: i32,
        ) -> Pin<Box<dyn Future<Output = Result<i32, RateLimitError>> + Send + 'a>> {
            Box::pin(async { Ok(0) })
        }
    }

    /// Stands in for the server so PIP's attribute lookup resolves without
    /// Postgres/search-engine wiring. Every other method is unused here.
    #[derive(Clone, Default)]
    struct FakeClient {
        resources: HashMap<(AnyResourceType, String), Resource>,
        /// What a search of each type matches, whatever its parameters.
        matches: HashMap<AnyResourceType, Vec<Resource>>,
        /// The parameters of every search, shared by the clones.
        searches: Arc<std::sync::Mutex<Vec<ParsedParameters>>>,
        /// Every read, shared by the clones.
        reads: Arc<std::sync::Mutex<Vec<(AnyResourceType, String)>>>,
        /// How long a search takes.
        search_delay: Option<Duration>,
    }

    impl FHIRClient<Arc<ServerCTX<FakeClient>>, OperationOutcomeError> for FakeClient {
        async fn read(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            resource_type: AnyResourceType,
            id: String,
        ) -> Result<Option<Resource>, OperationOutcomeError> {
            self.reads.lock().unwrap().push((resource_type, id.clone()));
            Ok(self.resources.get(&(resource_type, id)).cloned())
        }

        async fn request(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _request: FHIRRequest,
        ) -> Result<FHIRResponse, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn capabilities(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn search_system(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _parameters: ParsedParameters,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn search_type(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            resource_type: AnyResourceType,
            parameters: ParsedParameters,
        ) -> Result<Bundle, OperationOutcomeError> {
            self.searches.lock().unwrap().push(parameters);
            if let Some(delay) = self.search_delay {
                tokio::time::sleep(delay).await;
            }
            let entries = self
                .matches
                .get(&resource_type)
                .into_iter()
                .flatten()
                .map(|resource| BundleEntry {
                    resource: Some(Box::new(resource.clone())),
                    search: Some(BundleEntrySearch {
                        mode: Some(SearchEntryMode::match_()),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect();
            Ok(Bundle {
                entry: Some(entries),
                ..Default::default()
            })
        }
        async fn create(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _resource: Resource,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn update(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
            _resource: Resource,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn conditional_update(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _parameters: ParsedParameters,
            _resource: Resource,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn patch(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
            _patches: Patch,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn vread(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
            _version_id: String,
        ) -> Result<Option<Resource>, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn delete_instance(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
        ) -> Result<(), OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn delete_type(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _parameters: ParsedParameters,
        ) -> Result<(), OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn delete_system(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _parameters: ParsedParameters,
        ) -> Result<(), OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn history_system(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _parameters: ParsedParameters,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn history_type(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _parameters: ParsedParameters,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn history_instance(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
            _parameters: ParsedParameters,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn invoke_instance(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _id: String,
            _operation: String,
            _parameters: Parameters,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn invoke_type(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _resource_type: AnyResourceType,
            _operation: String,
            _parameters: Parameters,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn invoke_system(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _operation: String,
            _parameters: Parameters,
        ) -> Result<Resource, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn transaction(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _bundle: Bundle,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
        async fn batch(
            &self,
            _ctx: Arc<ServerCTX<FakeClient>>,
            _bundle: Bundle,
        ) -> Result<Bundle, OperationOutcomeError> {
            unimplemented!("not needed for policy evaluation")
        }
    }

    fn text_fhirpath(expression: &str) -> AccessPolicyV2RuleTargetExpression {
        AccessPolicyV2RuleTargetExpression {
            language: Box::new(FHIRCode::from("text/fhirpath".to_string())),
            expression: Some(Box::new(FHIRString::from(expression.to_string()))),
            ..Default::default()
        }
    }

    /// Permits `Read` only when the PIP-fetched resource's `subject.reference`
    /// names the caller's own id — the untested compartment-policy pattern
    /// this file adds coverage for.
    fn compartment_policy() -> AccessPolicyV2 {
        AccessPolicyV2 {
            name: Box::new(FHIRString::from("compartment-test-policy".to_string())),
            engine: AccessPolicyv2Engine::rule_engine(),
            attribute: Some(vec![AccessPolicyV2Attribute {
                attributeId: Box::new(FHIRId::from("target".to_string())),
                operation: Some(AccessPolicyV2AttributeOperation {
                    type_: AccessPolicyAttributeOperationTypes::read(),
                    path: Some(text_fhirpath("%request.resource_type + '/' + %request.id")),
                    params: None,
                }),
            }]),
            rule: Some(vec![AccessPolicyV2Rule {
                name: Box::new(FHIRString::from("subject-is-caller".to_string())),
                condition: Some(AccessPolicyV2RuleCondition {
                    expression: text_fhirpath("%target.subject.reference = 'Patient/' + %user.id"),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    fn observation(id: &str, subject_patient_id: &str) -> Resource {
        Resource::R4(r4::Resource::Observation(Observation {
            id: Some(id.to_string()),
            status: ObservationStatus::final_(),
            code: Box::new(CodeableConcept::default()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(format!(
                    "Patient/{subject_patient_id}"
                )))),
                ..Default::default()
            })),
            ..Default::default()
        }))
    }

    fn member_auth(
        client_resources: HashMap<(AnyResourceType, String), Resource>,
        user_id: &str,
    ) -> IncludeAuthContext<FakeClient> {
        member_auth_with(
            FakeClient {
                resources: client_resources,
                ..Default::default()
            },
            user_id,
        )
    }

    fn member_auth_with(client: FakeClient, user_id: &str) -> IncludeAuthContext<FakeClient> {
        let tenant = TenantId::new("test-tenant".to_string()).unwrap();
        let project = ProjectId::new("test-project".to_string()).unwrap();
        let fake_client = Arc::new(client);

        let user = Arc::new(User {
            token: None,
            claims: UserTokenClaims {
                sub: AuthorId::new(user_id.to_string()),
                exp: 0,
                aud: AuthorKind::Membership.as_ref().to_string(),
                user_role: UserRole::Member,
                project: Some(project.clone()),
                tenant: tenant.clone(),
                subscription_tier: SubscriptionTier::Free,
                scope: Scopes(vec![]),
                fhir_user: None,
                patient: None,
                encounter: None,
                client_id: None,
                user_id: AuthorId::new(user_id.to_string()),
                resource_type: AuthorKind::Membership,
                membership: None,
                fhir_version: SupportedFHIRVersions::R4,
            },
        });

        let system_ctx = Arc::new(ServerCTX::new(
            tenant.clone(),
            project.clone(),
            SupportedFHIRVersions::R4,
            user,
            fake_client.clone(),
            Arc::new(NoopRateLimit),
        ));

        IncludeAuthContext {
            client: fake_client,
            system_ctx,
            tenant,
            project,
            principal: v3::Principal {
                user: user_id.to_string(),
                ..Default::default()
            },
            channel: Channel::Rest,
        }
    }

    /// `policy` as the server loads it.
    fn v2(policy: &AccessPolicyV2) -> Arc<AccessPolicyV3> {
        Arc::new(load_v2(haste_fhir_model::FHIRRelease::R4, policy).unwrap())
    }

    fn v2_only(policy: AccessPolicyV2) -> AssignedPolicies {
        AssignedPolicies {
            v2: vec![v2(&policy)],
            ..Default::default()
        }
    }

    /// Regression test: the old `Arc::try_unwrap`-based
    /// `evaluate_request_policy` denied every request once a rule referenced
    /// `%request` at all, regardless of the condition's actual verdict.
    #[tokio::test]
    async fn a_condition_referencing_request_does_not_break_policy_evaluation() {
        let resources = HashMap::new();
        let auth = member_auth(resources, "auth-patient");
        let policy = AccessPolicyV2 {
            name: Box::new(FHIRString::from("minimal".to_string())),
            engine: AccessPolicyv2Engine::rule_engine(),
            rule: Some(vec![AccessPolicyV2Rule {
                name: Box::new(FHIRString::from("r".to_string())),
                condition: Some(AccessPolicyV2RuleCondition {
                    expression: text_fhirpath("%request.type = 'read'"),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let policies = v2_only(policy);
        let read_request = FHIRRequest::Read(FHIRReadRequest {
            resource_type: AnyResourceType::Observation,
            id: "whatever".to_string(),
        });
        let result = evaluate_request_policy(&auth, &read_request, &policies).await;
        assert!(result.is_ok(), "policy evaluation error: {result:?}");
    }

    /// A search the server runs for a member, such as a transaction's
    /// conditional reference lookup, is held to the member's policies.
    #[tokio::test]
    async fn request_policy_denies_a_search_the_policies_do_not_grant() {
        let read_only = AccessPolicyV2 {
            name: Box::new(FHIRString::from("read only".to_string())),
            engine: AccessPolicyv2Engine::rule_engine(),
            rule: Some(vec![AccessPolicyV2Rule {
                name: Box::new(FHIRString::from("r".to_string())),
                condition: Some(AccessPolicyV2RuleCondition {
                    expression: text_fhirpath("%request.type = 'read'"),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let policy = RequestPolicy {
            auth: member_auth(HashMap::new(), "auth-patient"),
            policies: v2_only(read_only),
            version_ids: vec![],
        };

        let read = FHIRRequest::Read(FHIRReadRequest {
            resource_type: AnyResourceType::Practitioner,
            id: "whatever".to_string(),
        });
        let search = FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Practitioner,
            parameters: ParsedParameters::try_from("identifier=http://hl7.org/fhir/sid/us-npi|1")
                .unwrap(),
        }));

        assert!(policy.check(&read).await.is_ok());
        assert!(policy.check(&search).await.is_err());
    }

    #[tokio::test]
    async fn a_compartment_policy_permits_reading_the_callers_own_resource() {
        let mut resources = HashMap::new();
        resources.insert(
            (AnyResourceType::Observation, "auth-obs".to_string()),
            observation("auth-obs", "auth-patient"),
        );
        let auth = member_auth(resources, "auth-patient");
        let policies = v2_only(compartment_policy());

        let target = observation("auth-obs", "auth-patient");
        assert!(resource_is_readable(&target, &auth, &policies).await);
    }

    #[tokio::test]
    async fn a_compartment_policy_denies_reading_someone_elses_resource() {
        let mut resources = HashMap::new();
        resources.insert(
            (AnyResourceType::Observation, "other-obs".to_string()),
            observation("other-obs", "other-patient"),
        );
        let auth = member_auth(resources, "auth-patient");
        let policies = v2_only(compartment_policy());

        let target = observation("other-obs", "other-patient");
        assert!(!resource_is_readable(&target, &auth, &policies).await);
    }

    #[tokio::test]
    async fn filter_unauthorized_includes_drops_only_the_denied_resource() {
        let mut resources = HashMap::new();
        resources.insert(
            (AnyResourceType::Observation, "auth-obs".to_string()),
            observation("auth-obs", "auth-patient"),
        );
        resources.insert(
            (AnyResourceType::Observation, "other-obs".to_string()),
            observation("other-obs", "other-patient"),
        );
        let auth = member_auth(resources, "auth-patient");
        let policies = v2_only(compartment_policy());

        let match_entry = BundleEntry {
            resource: Some(Box::new(observation("match-obs", "irrelevant"))),
            search: Some(BundleEntrySearch {
                mode: Some(SearchEntryMode::match_()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let authorized_include = BundleEntry {
            resource: Some(Box::new(observation("auth-obs", "auth-patient"))),
            search: Some(BundleEntrySearch {
                mode: Some(SearchEntryMode::include()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let denied_include = BundleEntry {
            resource: Some(Box::new(observation("other-obs", "other-patient"))),
            search: Some(BundleEntrySearch {
                mode: Some(SearchEntryMode::include()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let kept = filter_unauthorized_includes(
            vec![match_entry, authorized_include, denied_include],
            &auth,
            &policies,
        )
        .await;

        assert_eq!(
            kept.len(),
            2,
            "the match and the authorized include both survive"
        );
        let ids: Vec<_> = kept
            .iter()
            .filter_map(|e| e.resource.as_deref())
            .filter_map(|r| r.id().clone())
            .collect();
        assert!(ids.contains(&"match-obs".to_string()));
        assert!(ids.contains(&"auth-obs".to_string()));
        assert!(!ids.contains(&"other-obs".to_string()));
    }

    /// A V3 policy with one decision rule of `type_` whose target is `target`.
    fn v3_policy(id: &str, type_: &str, target: &str) -> AccessPolicyV3 {
        AccessPolicyV3 {
            id: Some(id.to_string()),
            combining: Accesspolicyv3combining::deny_overrides(),
            rule: Some(vec![AccessPolicyV3Rule {
                kind: Accesspolicyv3rulekind::decision(),
                type_: if type_ == "permit" {
                    Accesspolicyv3ruletype::permit()
                } else {
                    Accesspolicyv3ruletype::deny()
                },
                target: Some(AccessPolicyV3RuleTarget {
                    expression: Box::new(FHIRString::from(target.to_string())),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    /// Regression test: every request was evaluated as a REST one, so a rule
    /// on `%request.channel` could not tell an MCP request from it.
    #[tokio::test]
    async fn a_policy_sees_the_channel_a_request_came_over() {
        let over = |channel| IncludeAuthContext {
            channel,
            ..member_auth(HashMap::new(), "auth-patient")
        };
        let policies = |denied: &str| AssignedPolicies {
            v3: vec![
                Arc::new(v3_policy("any", "permit", "true")),
                Arc::new(v3_policy(
                    "not-over",
                    "deny",
                    &format!("%request.channel = '{denied}'"),
                )),
            ],
            ..Default::default()
        };
        let request = read(AnyResourceType::Patient);

        for (channel, denied, permitted) in [
            (Channel::Rest, "mcp", true),
            (Channel::Mcp, "mcp", false),
            (Channel::Rest, "rest", false),
            (Channel::Mcp, "rest", true),
        ] {
            let decision =
                evaluate_request_policy(&over(channel), &request, &policies(denied)).await;
            assert_eq!(decision.is_ok(), permitted, "{channel:?}, denying {denied}");
        }
    }

    /// Denies writing an Observation.
    fn guardrail() -> AccessPolicyV3 {
        v3_policy(
            "guardrail",
            "deny",
            "%request.resource_type = 'Observation' and %request.type in ('create' | 'update' | 'patch' | 'delete')",
        )
    }

    /// V2's full access: any request.
    fn full_access() -> AccessPolicyV2 {
        AccessPolicyV2 {
            name: Box::new(FHIRString::from("full access".to_string())),
            engine: AccessPolicyv2Engine::full_access(),
            ..Default::default()
        }
    }

    fn create_observation() -> FHIRRequest {
        FHIRRequest::Create(FHIRCreateRequest {
            resource_type: AnyResourceType::Observation,
            resource: observation("new-obs", "auth-patient"),
        })
    }

    fn read(resource_type: AnyResourceType) -> FHIRRequest {
        FHIRRequest::Read(FHIRReadRequest {
            resource_type,
            id: "whatever".to_string(),
        })
    }

    fn request_policy(policies: AssignedPolicies) -> RequestPolicy<FakeClient> {
        RequestPolicy {
            auth: member_auth(HashMap::new(), "auth-patient"),
            policies,
            version_ids: vec![],
        }
    }

    fn diagnostics(error: &OperationOutcomeError) -> String {
        error.outcome().issue[0]
            .diagnostics
            .as_ref()
            .and_then(|d| d.value.clone())
            .unwrap_or_default()
    }

    /// A guardrail assigned to the caller holds against a V2 policy that
    /// grants everything: the two engines combine deny-overrides.
    #[tokio::test]
    async fn a_v3_deny_wins_over_a_v2_permit() {
        let policy = request_policy(AssignedPolicies {
            v2: vec![v2(&full_access())],
            v3: vec![Arc::new(guardrail())],
        });

        let error = policy.check(&create_observation()).await.unwrap_err();
        assert_eq!(error.outcome().issue[0].code, IssueType::forbidden());
        assert_eq!(diagnostics(&error), "An access policy denies your request.");
        assert!(
            policy
                .check(&read(AnyResourceType::Observation))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_v3_deny_wins_over_a_v3_permit() {
        let policy = request_policy(AssignedPolicies {
            v3: vec![
                Arc::new(v3_policy("any", "permit", "true")),
                Arc::new(guardrail()),
            ],
            ..Default::default()
        });

        assert!(policy.check(&create_observation()).await.is_err());
        assert!(policy.check(&read(AnyResourceType::Patient)).await.is_ok());
    }

    #[tokio::test]
    async fn no_applicable_rule_is_forbidden() {
        let policy = request_policy(AssignedPolicies {
            v3: vec![
                Arc::new(v3_policy(
                    "patients",
                    "permit",
                    "%request.resource_type = 'Patient'",
                )),
                Arc::new(guardrail()),
            ],
            ..Default::default()
        });

        let error = policy
            .check(&read(AnyResourceType::Practitioner))
            .await
            .unwrap_err();
        assert_eq!(error.outcome().issue[0].code, IssueType::forbidden());
        assert_eq!(
            diagnostics(&error),
            "No policy has granted access to your request."
        );
    }

    #[tokio::test]
    async fn no_policy_at_all_is_forbidden() {
        let policy = request_policy(AssignedPolicies::default());

        assert!(policy.check(&read(AnyResourceType::Patient)).await.is_err());
    }

    /// No obligation is enforced yet, so a permit that carries one does not
    /// grant the request.
    #[tokio::test]
    async fn a_permit_with_an_obligation_is_refused() {
        let mut capped = v3_policy("capped", "permit", "true");
        capped.rule.as_mut().unwrap()[0].obligation = Some(vec![AccessPolicyV3RuleObligation {
            code: Accesspolicyv3obligation::max_results(),
            value: Some(Box::new(FHIRString::from("50".to_string()))),
        }]);
        let policy = request_policy(AssignedPolicies {
            v3: vec![Arc::new(capped)],
            ..Default::default()
        });

        let error = policy
            .check(&read(AnyResourceType::Patient))
            .await
            .unwrap_err();
        assert_eq!(
            diagnostics(&error),
            "The access policy's 'max-results' obligation cannot be enforced on this request."
        );
    }

    /// V2 policies keep granting what no V3 policy reaches.
    #[tokio::test]
    async fn a_v2_permit_grants_what_no_v3_policy_reaches() {
        let read_only = AccessPolicyV2 {
            name: Box::new(FHIRString::from("read only".to_string())),
            engine: AccessPolicyv2Engine::rule_engine(),
            rule: Some(vec![AccessPolicyV2Rule {
                name: Box::new(FHIRString::from("r".to_string())),
                condition: Some(AccessPolicyV2RuleCondition {
                    expression: text_fhirpath("%request.type = 'read'"),
                }),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let policy = request_policy(AssignedPolicies {
            v2: vec![v2(&read_only)],
            v3: vec![Arc::new(guardrail())],
        });

        assert!(
            policy
                .check(&read(AnyResourceType::Practitioner))
                .await
                .is_ok()
        );
        assert!(policy.check(&create_observation()).await.is_err());
    }

    fn v2_rule(effect: BoundCode<AccessPolicyRuleEffect>, condition: &str) -> AccessPolicyV2Rule {
        AccessPolicyV2Rule {
            name: Box::new(FHIRString::from("r".to_string())),
            effect: Some(effect),
            condition: Some(AccessPolicyV2RuleCondition {
                expression: text_fhirpath(condition),
            }),
            ..Default::default()
        }
    }

    fn rule_engine(id: &str, rules: Vec<AccessPolicyV2Rule>) -> AccessPolicyV2 {
        AccessPolicyV2 {
            id: Some(id.to_string()),
            name: Box::new(FHIRString::from(id.to_string())),
            engine: AccessPolicyv2Engine::rule_engine(),
            rule: Some(rules),
            ..Default::default()
        }
    }

    /// Among V2 policies a deny decides nothing for the others, as before the
    /// shim; a deny rule whose condition is false no longer permits.
    #[tokio::test]
    async fn a_v2_deny_decides_nothing_for_another_v2_policy() {
        let no_deletes = || {
            rule_engine(
                "no-deletes",
                vec![v2_rule(
                    AccessPolicyRuleEffect::deny(),
                    "%request.type = 'delete'",
                )],
            )
        };
        let delete = FHIRRequest::Delete(DeleteRequest::Instance(FHIRDeleteInstanceRequest {
            resource_type: AnyResourceType::Patient,
            id: "p".to_string(),
        }));

        let alone = request_policy(v2_only(no_deletes()));
        assert!(alone.check(&read(AnyResourceType::Patient)).await.is_err());
        assert!(alone.check(&delete).await.is_err());

        let beside_full_access = request_policy(AssignedPolicies {
            v2: vec![v2(&no_deletes()), v2(&full_access())],
            ..Default::default()
        });
        assert!(beside_full_access.check(&delete).await.is_ok());
    }

    /// A V2 attribute about the caller alone is principal scope: looked up for
    /// any request, a search too, and kept.
    #[tokio::test]
    async fn a_v2_attribute_about_the_caller_is_looked_up_for_a_search() {
        let client = finding(vec![care_team("ct-1", "Patient/a")]);
        let searches = client.searches.clone();
        let mut auth = member_auth_with(client, "nurse-user");
        let mut policy = rule_engine(
            "teams",
            vec![v2_rule(
                AccessPolicyRuleEffect::permit(),
                "%teams.entry.resource.where(subject.reference = 'Patient/a').exists()",
            )],
        );
        policy.attribute = Some(vec![AccessPolicyV2Attribute {
            attributeId: Box::new(FHIRId::from("teams".to_string())),
            operation: Some(AccessPolicyV2AttributeOperation {
                type_: AccessPolicyAttributeOperationTypes::search_type(),
                path: Some(text_fhirpath("'CareTeam'")),
                params: Some(text_fhirpath("'participant=' + %user.id")),
            }),
        }]);
        let policies = v2_only(policy);
        let cache = PolicyCache::with_source(NoPolicies, Duration::from_secs(60));
        auth.principal.attributes = principal_attributes(
            &cache,
            auth.client.as_ref(),
            &auth.system_ctx,
            &auth.principal,
            &policies,
        )
        .await;

        let search = FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Patient,
            parameters: ParsedParameters::try_from("name=a").unwrap(),
        }));
        assert!(
            evaluate_request_policy(&auth, &search, &policies)
                .await
                .is_ok()
        );
        let searches = searches.lock().unwrap();
        assert_eq!(searches.len(), 1);
        assert_eq!(values(&searches[0], "participant"), ["nurse-user"]);
    }

    /// Finds no policies: the tests below hand theirs in.
    struct NoPolicies;

    impl PolicySource for NoPolicies {
        async fn find_linked(
            &self,
            _tenant: &TenantId,
            _project: &ProjectId,
            _fhir_version: &SupportedFHIRVersions,
            _principal: &str,
        ) -> Result<Vec<(AnyResourceType, String)>, OperationOutcomeError> {
            Ok(vec![])
        }

        async fn read_current(
            &self,
            _tenant: &TenantId,
            _project: &ProjectId,
            _keys: &[(AnyResourceType, ResourceId)],
        ) -> Result<Vec<Resource>, OperationOutcomeError> {
            Ok(vec![])
        }
    }

    fn string(value: &str) -> FHIRString {
        FHIRString::from(value.to_string())
    }

    fn care_team(id: &str, subject: &str) -> Resource {
        Resource::R4(r4::Resource::CareTeam(CareTeam {
            id: Some(id.to_string()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(string(subject))),
                ..Default::default()
            })),
            ..Default::default()
        }))
    }

    /// Permits reading a Patient one of the caller's active care teams is about.
    fn care_team_policy() -> AccessPolicyV3 {
        let care_teams = || Box::new(FHIRId::from("careTeams".to_string()));
        AccessPolicyV3 {
            id: Some("care-team".to_string()),
            combining: Accesspolicyv3combining::deny_overrides(),
            attribute: Some(vec![AccessPolicyV3Attribute {
                attributeId: care_teams(),
                scope: Accesspolicyv3attributescope::principal(),
                operation: Some(AccessPolicyV3AttributeOperation {
                    type_: AccessPolicyAttributeOperationTypes::search_type(),
                    resourceType: Some(Box::new(FHIRCode::from("CareTeam".to_string()))),
                    parameters: Some(Box::new(string(
                        "participant={{%principal.practitioner}}&status=active",
                    ))),
                }),
            }]),
            rule: Some(vec![AccessPolicyV3Rule {
                kind: Accesspolicyv3rulekind::decision(),
                type_: Accesspolicyv3ruletype::permit(),
                target: Some(AccessPolicyV3RuleTarget {
                    expression: Box::new(string("%request.resource_type = 'Patient'")),
                }),
                condition: Some(AccessPolicyV3RuleCondition {
                    expression: Box::new(string(
                        "('Patient/' + %request.id) in %principal.careTeams.subject.reference",
                    )),
                }),
                ..Default::default()
            }]),
            // As the server computes it on save.
            manifest: Some(vec![AccessPolicyV3Manifest {
                rule: Box::new(string("rule[0]")),
                attribute: vec![AccessPolicyV3ManifestAttribute {
                    attributeId: care_teams(),
                    scope: Accesspolicyv3attributescope::principal(),
                }],
            }]),
            ..Default::default()
        }
    }

    fn read_patient(id: &str) -> FHIRRequest {
        FHIRRequest::Read(FHIRReadRequest {
            resource_type: AnyResourceType::Patient,
            id: id.to_string(),
        })
    }

    /// A nurse whose membership links `Practitioner/p-1`.
    fn nurse() -> v3::Principal {
        v3::Principal {
            user: "nurse-user".to_string(),
            practitioner: Some("Practitioner/p-1".to_string()),
            ..Default::default()
        }
    }

    /// A client whose CareTeam searches match `teams`.
    fn finding(teams: Vec<Resource>) -> FakeClient {
        FakeClient {
            matches: HashMap::from([(AnyResourceType::CareTeam, teams)]),
            ..Default::default()
        }
    }

    async fn attributes_of(
        principal: &v3::Principal,
        cache: &PolicyCache<NoPolicies>,
        auth: &IncludeAuthContext<FakeClient>,
        policies: &[Arc<AccessPolicyV3>],
    ) -> v3::AttributeValues {
        principal_attributes(
            cache,
            auth.client.as_ref(),
            &auth.system_ctx,
            principal,
            &AssignedPolicies {
                v3: policies.to_vec(),
                ..Default::default()
            },
        )
        .await
    }

    /// The values of `name`, escapes resolved.
    fn values(parameters: &ParsedParameters, name: &str) -> Vec<String> {
        match parameters.get(name) {
            Some(ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter)) => {
                parameter.values().into_owned()
            }
            None => vec![],
        }
    }

    #[tokio::test]
    async fn a_principal_attribute_is_looked_up_once_within_the_lifetime() {
        let client = finding(vec![care_team("ct-1", "Patient/a")]);
        let searches = client.searches.clone();
        let auth = member_auth_with(client, "nurse-user");
        let cache = PolicyCache::with_source(NoPolicies, Duration::from_secs(60));
        let policies = [Arc::new(care_team_policy())];

        attributes_of(&nurse(), &cache, &auth, &policies).await;
        attributes_of(&nurse(), &cache, &auth, &policies).await;

        let searches = searches.lock().unwrap();
        assert_eq!(searches.len(), 1);
        assert_eq!(values(&searches[0], "participant"), ["Practitioner/p-1"]);
        assert_eq!(values(&searches[0], "status"), ["active"]);
        // One more than an attribute may hold, so a full page is known to be cut short.
        assert_eq!(
            values(&searches[0], "_count"),
            [(v3::Limits::PRINCIPAL.resources + 1).to_string()]
        );
    }

    #[tokio::test]
    async fn a_principal_attribute_decides_by_the_callers_care_teams() {
        let mut auth =
            member_auth_with(finding(vec![care_team("ct-1", "Patient/a")]), "nurse-user");
        let cache = PolicyCache::with_source(NoPolicies, Duration::from_secs(60));
        let policies = AssignedPolicies {
            v2: vec![],
            v3: vec![Arc::new(care_team_policy())],
        };
        auth.principal = v3::Principal {
            attributes: attributes_of(&nurse(), &cache, &auth, &policies.v3).await,
            ..nurse()
        };

        assert!(
            evaluate_request_policy(&auth, &read_patient("a"), &policies)
                .await
                .is_ok()
        );
        let error = evaluate_request_policy(&auth, &read_patient("b"), &policies)
            .await
            .unwrap_err();
        assert_eq!(
            diagnostics(&error),
            "No policy has granted access to your request."
        );
    }

    #[tokio::test]
    async fn a_principal_attribute_matching_too_much_denies_the_rules_that_read_it() {
        let teams = (0..=v3::Limits::PRINCIPAL.resources)
            .map(|n| care_team(&format!("ct-{n}"), "Patient/a"))
            .collect();
        let mut auth = member_auth_with(finding(teams), "nurse-user");
        let cache = PolicyCache::with_source(NoPolicies, Duration::from_secs(60));
        let policies = AssignedPolicies {
            v2: vec![],
            v3: vec![Arc::new(care_team_policy())],
        };
        auth.principal = v3::Principal {
            attributes: attributes_of(&nurse(), &cache, &auth, &policies.v3).await,
            ..nurse()
        };

        let error = evaluate_request_policy(&auth, &read_patient("a"), &policies)
            .await
            .unwrap_err();
        assert_eq!(diagnostics(&error), "An access policy denies your request.");
    }

    #[tokio::test]
    async fn a_caller_without_a_practitioner_has_no_care_teams_to_look_up() {
        let client = finding(vec![care_team("ct-1", "Patient/a")]);
        let searches = client.searches.clone();
        let mut auth = member_auth_with(client, "user");
        let cache = PolicyCache::with_source(NoPolicies, Duration::from_secs(60));
        let policies = AssignedPolicies {
            v2: vec![],
            v3: vec![Arc::new(care_team_policy())],
        };
        let caller = v3::Principal {
            user: "user".to_string(),
            ..Default::default()
        };
        auth.principal = v3::Principal {
            attributes: attributes_of(&caller, &cache, &auth, &policies.v3).await,
            ..caller
        };

        assert!(searches.lock().unwrap().is_empty());
        // An empty list, not a missing value: the rule does not apply.
        let error = evaluate_request_policy(&auth, &read_patient("a"), &policies)
            .await
            .unwrap_err();
        assert_eq!(
            diagnostics(&error),
            "No policy has granted access to your request."
        );
    }

    fn reference(target: &str) -> Reference {
        Reference {
            reference: Some(Box::new(string(target))),
            ..Default::default()
        }
    }

    /// Patient `id`, whose general practitioner is `practitioner`.
    fn patient(id: &str, practitioner: &str) -> Resource {
        Resource::R4(r4::Resource::Patient(Patient {
            id: Some(id.to_string()),
            generalPractitioner: Some(vec![reference(practitioner)]),
            ..Default::default()
        }))
    }

    /// A decision rule permitting what `target` reaches when `condition` holds.
    fn permit_when(target: &str, condition: &str) -> AccessPolicyV3Rule {
        AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::decision(),
            type_: Accesspolicyv3ruletype::permit(),
            target: Some(AccessPolicyV3RuleTarget {
                expression: Box::new(string(target)),
            }),
            condition: Some(AccessPolicyV3RuleCondition {
                expression: Box::new(string(condition)),
            }),
            ..Default::default()
        }
    }

    /// Policy `id` with `rules`, `attributes`, and the manifest the server computes on
    /// save, which lists `reads` for each rule: request-scope attributes.
    fn request_scope_policy(
        id: &str,
        attributes: Vec<AccessPolicyV3Attribute>,
        rules: Vec<AccessPolicyV3Rule>,
        reads: &[&str],
    ) -> AccessPolicyV3 {
        let manifest = (0..rules.len())
            .map(|index| AccessPolicyV3Manifest {
                rule: Box::new(string(&format!("rule[{index}]"))),
                attribute: reads
                    .iter()
                    .map(|attribute| AccessPolicyV3ManifestAttribute {
                        attributeId: Box::new(FHIRId::from((*attribute).to_string())),
                        scope: Accesspolicyv3attributescope::request(),
                    })
                    .collect(),
            })
            .collect();
        AccessPolicyV3 {
            id: Some(id.to_string()),
            combining: Accesspolicyv3combining::deny_overrides(),
            attribute: Some(attributes),
            rule: Some(rules),
            manifest: Some(manifest),
            ..Default::default()
        }
    }

    /// Permits reading a Patient whose general practitioner is the caller, by `%target`.
    fn own_patients(id: &str) -> AccessPolicyV3 {
        request_scope_policy(
            id,
            vec![],
            vec![
                permit_when(
                    "%request.resource_type = 'Patient'",
                    "%principal.practitioner in %target.generalPractitioner.reference",
                ),
                permit_when(
                    "%request.resource_type = 'Patient'",
                    "%target.generalPractitioner.reference = %principal.practitioner",
                ),
            ],
            &["target"],
        )
    }

    /// A request-scope attribute `id` whose `type_` operation on `resource_type` has
    /// `parameters`.
    fn request_attribute(
        id: &str,
        type_: haste_fhir_model::terminology::BoundCode<AccessPolicyAttributeOperationTypes>,
        resource_type: &str,
        parameters: &str,
    ) -> AccessPolicyV3Attribute {
        AccessPolicyV3Attribute {
            attributeId: Box::new(FHIRId::from(id.to_string())),
            scope: Accesspolicyv3attributescope::request(),
            operation: Some(AccessPolicyV3AttributeOperation {
                type_,
                resourceType: Some(Box::new(FHIRCode::from(resource_type.to_string()))),
                parameters: Some(Box::new(string(parameters))),
            }),
        }
    }

    /// Permits reading a Patient that has encounters, found by a request-scope search.
    fn with_encounters() -> AccessPolicyV3 {
        request_scope_policy(
            "with-encounters",
            vec![request_attribute(
                "encounters",
                AccessPolicyAttributeOperationTypes::search_type(),
                "Encounter",
                "subject={{%request.resource_type}}/{{%request.id}}",
            )],
            vec![permit_when(
                "%request.resource_type = 'Patient'",
                "%encounters.exists()",
            )],
            &["encounters"],
        )
    }

    fn encounters(count: usize) -> Vec<Resource> {
        (0..count)
            .map(|n| {
                Resource::R4(r4::Resource::Encounter(Encounter {
                    id: Some(format!("e-{n}")),
                    subject: Some(Box::new(reference("Patient/p1"))),
                    ..Default::default()
                }))
            })
            .collect()
    }

    fn v3_only(policies: Vec<AccessPolicyV3>) -> AssignedPolicies {
        AssignedPolicies {
            v2: vec![],
            v3: policies.into_iter().map(Arc::new).collect(),
        }
    }

    /// A nurse's context, the client holding `resources` and finding `matches`.
    fn nurse_with(client: FakeClient) -> IncludeAuthContext<FakeClient> {
        let mut auth = member_auth_with(client, "nurse-user");
        auth.principal = nurse();
        auth
    }

    #[tokio::test]
    async fn rules_reading_target_cost_one_read() {
        let client = FakeClient {
            resources: HashMap::from([(
                (AnyResourceType::Patient, "p1".to_string()),
                patient("p1", "Practitioner/p-1"),
            )]),
            ..Default::default()
        };
        let reads = client.reads.clone();
        let auth = nurse_with(client);
        // Two rules of one policy and a rule of another all read %target.
        let policies = v3_only(vec![own_patients("a"), own_patients("b")]);

        assert!(
            evaluate_request_policy(&auth, &read_patient("p1"), &policies)
                .await
                .is_ok()
        );
        assert_eq!(
            *reads.lock().unwrap(),
            [(AnyResourceType::Patient, "p1".to_string())]
        );
    }

    /// The current version is the nurse's own patient; an earlier one was not.
    #[tokio::test]
    async fn a_version_read_is_decided_on_the_version_it_returns() {
        let client = FakeClient {
            resources: HashMap::from([(
                (AnyResourceType::Patient, "p1".to_string()),
                patient("p1", "Practitioner/p-1"),
            )]),
            ..Default::default()
        };
        let policy = RequestPolicy {
            auth: nurse_with(client),
            policies: v3_only(vec![own_patients("a")]),
            version_ids: vec![],
        };
        let version_read = FHIRRequest::VersionRead(FHIRVersionReadRequest {
            resource_type: AnyResourceType::Patient,
            id: "p1".to_string(),
            version_id: VersionId::new("1".to_string()),
        });

        // By the id it names, the request reads the current version.
        assert!(policy.check(&version_read).await.is_ok());
        let earlier = patient("p1", "Practitioner/p-2");
        let error = policy
            .check_returned(&version_read, &earlier)
            .await
            .unwrap_err();
        assert_eq!(
            diagnostics(&error),
            "No policy has granted access to your request."
        );
        let current = patient("p1", "Practitioner/p-1");
        assert!(policy.check_returned(&version_read, &current).await.is_ok());
    }

    #[tokio::test]
    async fn a_search_reads_no_target() {
        let client = FakeClient::default();
        let reads = client.reads.clone();
        let auth = nurse_with(client);
        let policies = v3_only(vec![own_patients("a")]);
        let search = FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Patient,
            parameters: ParsedParameters::new(vec![]),
        }));

        // The rules reach the search, and %target has no value there: they are
        // indeterminate, so the search is denied rather than granted.
        let error = evaluate_request_policy(&auth, &search, &policies)
            .await
            .unwrap_err();
        assert_eq!(diagnostics(&error), "An access policy denies your request.");
        assert!(reads.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_request_outside_the_rules_reads_no_target() {
        let client = FakeClient::default();
        let reads = client.reads.clone();
        let auth = nurse_with(client);
        let policies = v3_only(vec![own_patients("a")]);

        assert!(
            evaluate_request_policy(&auth, &read(AnyResourceType::Observation), &policies)
                .await
                .is_err()
        );
        assert!(reads.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_include_check_reads_no_target() {
        let client = FakeClient::default();
        let reads = client.reads.clone();
        let auth = nurse_with(client);
        let policies = v3_only(vec![own_patients("a")]);

        assert!(resource_is_readable(&patient("p1", "Practitioner/p-1"), &auth, &policies).await);
        assert!(!resource_is_readable(&patient("p2", "Practitioner/p-2"), &auth, &policies).await);
        assert!(reads.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_request_attribute_search_matching_over_100_denies() {
        let within = FakeClient {
            matches: HashMap::from([(
                AnyResourceType::Encounter,
                encounters(v3::Limits::REQUEST.resources),
            )]),
            ..Default::default()
        };
        let searches = within.searches.clone();
        let policies = v3_only(vec![with_encounters()]);
        assert!(
            evaluate_request_policy(&nurse_with(within), &read_patient("p1"), &policies)
                .await
                .is_ok()
        );
        let searched = searches.lock().unwrap()[0].clone();
        assert_eq!(values(&searched, "subject"), ["Patient/p1"]);
        assert_eq!(
            values(&searched, "_count"),
            [(v3::Limits::REQUEST.resources + 1).to_string()]
        );

        let over = FakeClient {
            matches: HashMap::from([(
                AnyResourceType::Encounter,
                encounters(v3::Limits::REQUEST.resources + 1),
            )]),
            ..Default::default()
        };
        let error = evaluate_request_policy(&nurse_with(over), &read_patient("p1"), &policies)
            .await
            .unwrap_err();
        assert_eq!(diagnostics(&error), "An access policy denies your request.");
    }

    #[tokio::test]
    async fn a_request_attribute_search_slower_than_its_timeout_denies() {
        let slow = FakeClient {
            matches: HashMap::from([(AnyResourceType::Encounter, encounters(1))]),
            search_delay: v3::Limits::REQUEST
                .search_timeout
                .map(|timeout| timeout * 5),
            ..Default::default()
        };
        let policies = v3_only(vec![with_encounters()]);

        let error = evaluate_request_policy(&nurse_with(slow), &read_patient("p1"), &policies)
            .await
            .unwrap_err();
        assert_eq!(diagnostics(&error), "An access policy denies your request.");
    }

    #[tokio::test]
    async fn a_request_attribute_reads_one_hop_from_target() {
        let practitioner = Resource::R4(r4::Resource::Practitioner(Practitioner {
            id: Some("p-9".to_string()),
            active: Some(Box::new(FHIRBoolean::from(true))),
            ..Default::default()
        }));
        let client = FakeClient {
            resources: HashMap::from([
                (
                    (AnyResourceType::Patient, "p1".to_string()),
                    patient("p1", "Practitioner/p-9"),
                ),
                (
                    (AnyResourceType::Practitioner, "p-9".to_string()),
                    practitioner,
                ),
            ]),
            ..Default::default()
        };
        let reads = client.reads.clone();
        let policies = v3_only(vec![request_scope_policy(
            "active-practitioner",
            vec![request_attribute(
                "practitioner",
                AccessPolicyAttributeOperationTypes::read(),
                "Practitioner",
                "{{%target.generalPractitioner.reference}}",
            )],
            vec![permit_when(
                "%request.resource_type = 'Patient'",
                "%practitioner.active = true",
            )],
            &["practitioner"],
        )]);

        assert!(
            evaluate_request_policy(&nurse_with(client), &read_patient("p1"), &policies)
                .await
                .is_ok()
        );
        assert_eq!(
            *reads.lock().unwrap(),
            [
                (AnyResourceType::Patient, "p1".to_string()),
                (AnyResourceType::Practitioner, "p-9".to_string()),
            ]
        );
    }

    /// A constraint rule of `type_` on the Observations matching `search`.
    fn observation_constraint(type_: &str, search: &str) -> AccessPolicyV3Rule {
        AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::constraint(),
            type_: if type_ == "permit" {
                Accesspolicyv3ruletype::permit()
            } else {
                Accesspolicyv3ruletype::deny()
            },
            data: Some(vec![
                haste_fhir_model::shared::generated::resources::AccessPolicyV3RuleData {
                    resourceType: Box::new(FHIRCode::from("Observation".to_string())),
                    search: Box::new(string(search)),
                },
            ]),
            ..Default::default()
        }
    }

    /// A policy that grants searches and makes visible the Observations matching `search`.
    fn granting(id: &str, search: &str) -> AccessPolicyV3 {
        let mut policy = v3_policy(id, "permit", "%request.type = 'search'");
        policy
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("permit", search));
        policy
    }

    /// Grants nothing, and hides patient B's Observations.
    fn hides_b() -> AccessPolicyV3 {
        AccessPolicyV3 {
            id: Some("hides-b".to_string()),
            combining: Accesspolicyv3combining::deny_overrides(),
            rule: Some(vec![observation_constraint("deny", "patient=Patient/B")]),
            ..Default::default()
        }
    }

    /// Observations of patients A, B and C.
    fn rows() -> Vec<Resource> {
        vec![
            observation("obs-a", "A"),
            observation("obs-b", "B"),
            observation("obs-c", "C"),
        ]
    }

    /// Of `rows`, the ids a search of Observation may return under `policies`, as
    /// the middleware narrows it, checked row by row as the in-memory backend
    /// searches.
    async fn visible_rows(policies: &AssignedPolicies, rows: &[Resource]) -> Vec<String> {
        use haste_fhir_search::memory::search::satisfies;

        let search = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::try_from("status=final").unwrap(),
        });
        let narrowed = request_policy(policies.clone())
            .check_search(&search)
            .await
            .unwrap();

        let mut ids = Vec::new();
        for row in rows {
            let mut visible = true;
            for filter in AccessFilter::of(&narrowed, &row.resource_type()) {
                let permitted = match &filter.permit {
                    None => true,
                    Some(permit) => satisfies(haste_fhir_model::FHIRRelease::R4, row, permit)
                        .await
                        .unwrap(),
                };
                visible &= permitted
                    && (filter.deny.0.is_empty()
                        || !satisfies(haste_fhir_model::FHIRRelease::R4, row, &filter.deny)
                            .await
                            .unwrap());
            }
            if visible {
                ids.extend(row.id().clone());
            }
        }
        ids
    }

    /// #1173: a permit on patient A and a deny on patient B return A's rows and none of
    /// B's.
    #[tokio::test]
    async fn a_search_returns_the_permitted_patients_rows_and_none_of_the_denied() {
        let mut policy = granting("rows", "patient=Patient/A");
        policy
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("deny", "patient=Patient/B"));

        assert_eq!(
            visible_rows(&v3_only(vec![policy]), &rows()).await,
            ["obs-a"]
        );
    }

    /// Deny-overrides for rows: a deny in one policy hides what another policy's permit
    /// shows, and what a V2 policy grants.
    #[tokio::test]
    async fn a_deny_constraint_hides_rows_any_policy_grants() {
        let v3_grants = v3_only(vec![
            granting("a", "patient=Patient/A"),
            granting("b", "patient=Patient/B"),
            hides_b(),
        ]);
        assert_eq!(visible_rows(&v3_grants, &rows()).await, ["obs-a"]);

        let v2_grants = AssignedPolicies {
            v2: vec![v2(&full_access())],
            v3: vec![Arc::new(hides_b())],
        };
        assert_eq!(visible_rows(&v2_grants, &rows()).await, ["obs-a", "obs-c"]);
    }

    /// A principal whose policies constrain nothing gets no access filter: its
    /// searches are not narrowed. A search of one type gets that type's alone,
    /// a search of every type each constrained type's, and a refused search
    /// none.
    #[tokio::test]
    async fn a_search_gets_the_access_filters_of_what_it_returns() {
        use AnyResourceType::{Observation, Patient};

        let search_of = |resource_type, query: &str| {
            SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type,
                parameters: ParsedParameters::try_from(query).unwrap(),
            })
        };
        let types = |filters: &[AccessFilter]| -> Vec<AnyResourceType> {
            filters.iter().map(|filter| filter.resource_type).collect()
        };
        let patients = search_of(Patient, "name=a");
        let observations = search_of(Observation, "status=final");
        let every_type = SearchRequest::System(FHIRSearchSystemRequest {
            parameters: ParsedParameters::try_from("_id=a").unwrap(),
        });

        let plain = request_policy(v3_only(vec![v3_policy("plain", "permit", "true")]));
        assert!(plain.check_search(&patients).await.unwrap().is_empty());
        assert!(plain.check_search(&every_type).await.unwrap().is_empty());

        let narrowed = request_policy(v3_only(vec![granting("a", "patient=Patient/A")]));
        assert!(narrowed.check_search(&patients).await.unwrap().is_empty());
        let filters = narrowed.check_search(&observations).await.unwrap();
        assert_eq!(types(&filters), [Observation]);
        let filters = narrowed.check_search(&every_type).await.unwrap();
        assert_eq!(types(&filters), [Observation]);

        let refused = request_policy(v3_only(vec![hides_b()]));
        assert!(refused.check_search(&patients).await.is_err());
        assert!(refused.check_search(&observations).await.is_err());
    }

    /// The types `filters` narrow, with how many permit and deny branches.
    fn narrowed(filters: &[AccessFilter]) -> Vec<(AnyResourceType, Option<usize>, usize)> {
        filters
            .iter()
            .map(|filter| {
                let permit = filter.permit.as_ref().map(|permit| permit.0.len());
                (filter.resource_type, permit, filter.deny.0.len())
            })
            .collect()
    }

    /// A search that reads another type, through a chained parameter or
    /// `_list`, needs a search of that type to be granted, and reads the rows
    /// of it such a search would return.
    #[tokio::test]
    async fn a_search_reads_through_the_rows_a_search_of_the_type_returns() {
        use AnyResourceType::{DiagnosticReport, List, Observation, Patient};

        let none = || Arc::<[AccessFilter]>::default();
        let observations_only = request_policy(v2_only(rule_engine(
            "observations",
            vec![v2_rule(
                AccessPolicyRuleEffect::permit(),
                "%request.resource_type = 'Observation'",
            )],
        )));
        let read = |types| observations_only.reading_through(none(), types);
        assert!(read(&[]).await.unwrap().is_empty());
        assert!(read(&[Observation]).await.unwrap().is_empty());
        for types in [&[Patient][..], &[List], &[Observation, Patient]] {
            let refused = read(types).await.unwrap_err();
            assert_eq!(refused.outcome().issue[0].code, IssueType::forbidden());
            assert!(
                diagnostics(&refused).contains(types[types.len() - 1].as_ref()),
                "{}",
                diagnostics(&refused)
            );
        }

        let everything = request_policy(v2_only(full_access()));
        let in_full = everything.reading_through(none(), &[Patient, List]).await;
        assert!(in_full.unwrap().is_empty());

        // Granted the search, but only some of the type's rows: those.
        let some_rows = request_policy(v3_only(vec![granting("rows", "patient=Patient/A")]));
        let read = |types| some_rows.reading_through(none(), types);
        assert!(read(&[Patient]).await.unwrap().is_empty());
        let filters = read(&[Patient, Observation]).await.unwrap();
        assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);

        // Another policy's deny constraint hides rows of the type.
        let hidden_rows = request_policy(v3_only(vec![
            v3_policy("searches", "permit", "%request.type = 'search'"),
            hides_b(),
        ]));
        let read = |types| hidden_rows.reading_through(none(), types);
        assert!(read(&[Patient]).await.unwrap().is_empty());
        let filters = read(&[Observation]).await.unwrap();
        assert_eq!(narrowed(&filters), [(Observation, None, 1)]);

        // The rows are those of a search of the type itself. One policy
        // grants a search of DiagnosticReport and constrains nothing; another
        // grants a search of Observation, of patient A's alone. The first
        // search is not narrowed, and what it reads of Observation is.
        let mut patient_a = v3_policy(
            "observations-of-a",
            "permit",
            "%request.resource_type = 'Observation'",
        );
        patient_a
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("permit", "patient=Patient/A"));
        let two_policies = request_policy(v3_only(vec![
            v3_policy(
                "reports",
                "permit",
                "%request.resource_type = 'DiagnosticReport'",
            ),
            patient_a,
        ]));
        let reports = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: DiagnosticReport,
            parameters: ParsedParameters::try_from("result.code=a").unwrap(),
        });
        let own = two_policies.check_search(&reports).await.unwrap();
        assert!(own.is_empty());
        let filters = two_policies
            .reading_through(own, &[Observation])
            .await
            .unwrap();
        assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);
    }

    /// A request's own access filter of a type and what a search of the type
    /// returns are one entry when they are the same rows, and two when they
    /// are not: the rows are then held to both.
    #[tokio::test]
    async fn a_type_read_through_is_listed_once_when_its_rows_are_the_same() {
        use AnyResourceType::Observation;

        // A search of Observation that follows a chain back into Observation.
        let chained = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: Observation,
            parameters: ParsedParameters::try_from("has-member.code=a").unwrap(),
        });
        let one_policy = request_policy(v3_only(vec![granting("rows", "patient=Patient/A")]));
        let own = one_policy.check_search(&chained).await.unwrap();
        let filters = one_policy
            .reading_through(own.clone(), &[Observation, Observation])
            .await
            .unwrap();
        assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);
        // Nothing to add: the request's own list is passed on as it is.
        assert!(Arc::ptr_eq(&own, &filters));

        // One policy grants writes, of patient A's rows; another searches, of
        // patient C's. A write that finds its target through a chain into
        // Observation gets both.
        let mut writes = v3_policy("writes", "permit", "%request.type != 'search'");
        writes
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("permit", "patient=Patient/A"));
        let two_policies = request_policy(v3_only(vec![
            writes,
            granting("searches", "patient=Patient/C"),
        ]));
        let own = two_policies
            .check_filtered(&create_observation())
            .await
            .unwrap();
        assert_eq!(narrowed(&own), [(Observation, Some(1), 0)]);
        let filters = two_policies
            .reading_through(own.clone(), &[Observation])
            .await
            .unwrap();
        assert_eq!(
            narrowed(&filters),
            [(Observation, Some(1), 0), (Observation, Some(1), 0)]
        );
        assert_ne!(filters[0], filters[1]);
        // No row is of both patients: the chain reaches none.
        let mut reached = Vec::new();
        for row in rows() {
            if super::super::access_filters::reaches(
                haste_fhir_model::FHIRRelease::R4,
                &filters,
                &row,
            )
            .await
            {
                reached.extend(row.id().clone());
            }
        }
        assert!(reached.is_empty(), "{reached:?}");
    }

    /// What a search includes of a type is held to what a search of that
    /// type returns for the caller, and to the search's own filter of it.
    #[tokio::test]
    async fn an_included_type_is_held_to_what_a_search_of_it_returns() {
        use AnyResourceType::{DiagnosticReport, Observation, Patient};

        // Granted a search of Observation alone: nothing else is included.
        let observations_only = request_policy(v2_only(rule_engine(
            "observations",
            vec![v2_rule(
                AccessPolicyRuleEffect::permit(),
                "%request.resource_type = 'Observation'",
            )],
        )));
        assert!(observations_only.included(&[], Patient).await.is_none());
        let in_full = observations_only.included(&[], Observation).await;
        assert!(in_full.unwrap().is_empty());

        // One policy grants a search of DiagnosticReport and constrains
        // nothing; another a search of Observation, of patient A's alone.
        // The reports include only patient A's Observations.
        let mut patient_a = v3_policy(
            "observations-of-a",
            "permit",
            "%request.resource_type = 'Observation'",
        );
        patient_a
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("permit", "patient=Patient/A"));
        let two_policies = request_policy(v3_only(vec![
            v3_policy(
                "reports",
                "permit",
                "%request.resource_type = 'DiagnosticReport'",
            ),
            patient_a,
        ]));
        let reports = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: DiagnosticReport,
            parameters: ParsedParameters::try_from("_include=DiagnosticReport:result").unwrap(),
        });
        let own = two_policies.check_search(&reports).await.unwrap();
        assert!(own.is_empty());
        let filters = two_policies.included(&own, Observation).await.unwrap();
        assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);
        assert!(two_policies.included(&own, Patient).await.is_none());

        // The searched type included again (Observation:has-member) is held
        // to the one filter, listed once.
        let one_policy = request_policy(v3_only(vec![granting("rows", "patient=Patient/A")]));
        let observations = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: Observation,
            parameters: ParsedParameters::try_from("_include=Observation:has-member").unwrap(),
        });
        let own = one_policy.check_search(&observations).await.unwrap();
        let filters = one_policy.included(&own, Observation).await.unwrap();
        assert_eq!(&*filters, &*own);
        assert!(one_policy.included(&own, Patient).await.unwrap().is_empty());

        // A type none of whose rows a search reaches is not included.
        let nothing = AccessFilter {
            resource_type: Patient,
            permit: Some(AnyOf(vec![])),
            deny: AnyOf(vec![]),
        };
        assert!(one_policy.included(&[nothing], Patient).await.is_none());
    }

    /// A policy that permits the requests `granted` holds for, and requests on
    /// Observation by a rule of its own that holds `constraint`.
    fn observations_by_their_own_rule(
        granted: &str,
        constraint: AccessPolicyV3Rule,
    ) -> RequestPolicy<FakeClient> {
        let mut policy = v3_policy("typed", "permit", granted);
        policy.rule.as_mut().unwrap().push(AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::decision(),
            type_: Accesspolicyv3ruletype::permit(),
            combining: Some(Accesspolicyv3combining::deny_overrides()),
            target: Some(AccessPolicyV3RuleTarget {
                expression: Box::new(FHIRString::from(
                    "%request.resource_type = 'Observation'".to_string(),
                )),
            }),
            rule: Some(vec![
                AccessPolicyV3Rule {
                    kind: Accesspolicyv3rulekind::decision(),
                    type_: Accesspolicyv3ruletype::permit(),
                    ..Default::default()
                },
                constraint,
            ]),
            ..Default::default()
        });
        request_policy(v3_only(vec![policy]))
    }

    /// Of [`rows`], the ids `filters` let through.
    async fn shown(filters: &[AccessFilter]) -> Vec<String> {
        let mut ids = Vec::new();
        for row in rows() {
            let release = haste_fhir_model::FHIRRelease::R4;
            if super::super::access_filters::reaches(release, filters, &row).await {
                ids.extend(row.id().clone());
            }
        }
        ids
    }

    /// A constraint nested under a rule that targets its type narrows what
    /// is included of that type: the rule's target is read for a search of
    /// the included type, not for the search in hand.
    #[tokio::test]
    async fn an_included_type_is_narrowed_by_a_constraint_under_its_own_rule() {
        use AnyResourceType::{Observation, Patient};

        let patients = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: Patient,
            parameters: ParsedParameters::try_from("_revinclude=Observation:subject").unwrap(),
        });

        let for_patients = "%request.resource_type = 'Patient'";
        let permits_a = observations_by_their_own_rule(
            for_patients,
            observation_constraint("permit", "patient=Patient/A"),
        );
        let own = permits_a.check_search(&patients).await.unwrap();
        assert!(own.is_empty());
        let filters = permits_a.included(&own, Observation).await.unwrap();
        assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);
        assert_eq!(shown(&filters).await, ["obs-a"]);

        let denies_b = observations_by_their_own_rule(
            for_patients,
            observation_constraint("deny", "patient=Patient/B"),
        );
        let own = denies_b.check_search(&patients).await.unwrap();
        assert!(own.is_empty());
        let filters = denies_b.included(&own, Observation).await.unwrap();
        assert_eq!(narrowed(&filters), [(Observation, None, 1)]);
        assert_eq!(shown(&filters).await, ["obs-a", "obs-c"]);
    }

    /// A request that names no type (an operation, a search across types)
    /// returns rows of any. A constraint under a rule for requests on a type
    /// narrows that type's rows for it, as it does for a search of the type.
    #[tokio::test]
    async fn a_request_of_no_type_is_narrowed_by_a_constraint_under_a_types_own_rule() {
        use AnyResourceType::{Observation, Patient};
        use haste_fhir_client::request::{FHIRInvokeInstanceRequest, InvocationRequest, Operation};

        let everything =
            FHIRRequest::Invocation(InvocationRequest::Instance(FHIRInvokeInstanceRequest {
                operation: Operation::new("everything"),
                resource_type: Patient,
                id: "A".to_string(),
                parameters: Parameters::default(),
            }));
        let across_types = FHIRRequest::Search(SearchRequest::System(FHIRSearchSystemRequest {
            parameters: ParsedParameters::new(vec![]),
        }));
        let of_no_type = "%request.type = 'invoke' or %request.level = 'system'";

        let permits_a = observations_by_their_own_rule(
            of_no_type,
            observation_constraint("permit", "patient=Patient/A"),
        );
        let denies_b = observations_by_their_own_rule(
            of_no_type,
            observation_constraint("deny", "patient=Patient/B"),
        );
        for request in [everything, across_types] {
            let filters = permits_a.check_filtered(&request).await.unwrap();
            assert_eq!(narrowed(&filters), [(Observation, Some(1), 0)]);
            assert_eq!(shown(&filters).await, ["obs-a"]);

            let filters = denies_b.check_filtered(&request).await.unwrap();
            assert_eq!(narrowed(&filters), [(Observation, None, 1)]);
            assert_eq!(shown(&filters).await, ["obs-a", "obs-c"]);
        }
    }

    /// A write is held to the rows of the types its policies constrain, as a
    /// search is: storage checks the versions it changes against them.
    #[tokio::test]
    async fn a_write_gets_the_rows_of_the_constrained_types() {
        let mut policy = v3_policy("writes", "permit", "true");
        policy
            .rule
            .as_mut()
            .unwrap()
            .push(observation_constraint("permit", "patient=Patient/A"));
        let filters = request_policy(v3_only(vec![policy]))
            .check_filtered(&create_observation())
            .await
            .unwrap();
        assert_eq!(
            filters
                .iter()
                .map(|filter| filter.resource_type)
                .collect::<Vec<_>>(),
            [AnyResourceType::Observation]
        );
    }
}
