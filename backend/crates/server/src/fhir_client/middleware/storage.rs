use crate::error::ServerError;
use crate::services::TransactionError;
use crate::{
    fhir_client::{
        ClientState, FHIRServerClient, ServerCTX,
        batch_transaction_processing::{
            build_sorted_transaction_graph, process_batch_bundle, process_transaction_bundle,
        },
        compartment::process_compartment_request,
        middleware::{
            Backend, Handler, Output,
            auth_z::{access_filters, forbidden, granular_scope, patient_scope},
            search_includes,
        },
    },
    route_path::{api_fhir_root_url, append_path_segments},
};
use haste_fhir_client::{
    FHIRClient,
    request::{
        DeleteRequest, DeleteResponse, FHIRBatchResponse, FHIRCreateResponse,
        FHIRDeleteInstanceResponse, FHIRDeleteSystemResponse, FHIRDeleteTypeResponse,
        FHIRHistoryInstanceResponse, FHIRHistorySystemResponse, FHIRHistoryTypeResponse,
        FHIRPatchRequest, FHIRPatchResponse, FHIRReadResponse, FHIRRequest, FHIRResponse,
        FHIRSearchSystemRequest, FHIRSearchSystemResponse, FHIRSearchTypeRequest,
        FHIRSearchTypeResponse, FHIRTransactionResponse, FHIRUpdateResponse,
        FHIRVersionReadResponse, HistoryRequest, HistoryResponse, SearchRequest, SearchResponse,
        UpdateRequest,
    },
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{
    Bundle, BundleEntry,
    shared::generated::resources::{BundleEntryRequest, BundleEntrySearch},
    terminology::{BoundCode, BundleType, HttpVerb, SearchEntryMode},
    types::{FHIRUnsignedInt, FHIRUri},
};
use haste_fhir_model::{Json, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{SearchEngine, SearchEntry, SearchOptions};
use haste_jwt::{
    AuthorId, AuthorKind, ProjectId, ResourceId, TenantId, scopes::SmartResourceScopePermission,
};
use haste_reflect::MetaValue;
use haste_repository::{
    Repository,
    fhir::FHIRRepository,
    utilities::{is_fhir_id, set_resource_id, set_resource_meta},
};
use std::sync::Arc;
use url::Url;

/// Applies a PATCH to the latest version of a resource and returns the patched
/// resource, without saving it. The patch may not change the resource's type
/// or `id`.
///
/// Storage saves the result as an update. Routes whose middleware must see the
/// change as an update (tenant and project auth resources) use it through
/// [`super::patch_as_update`].
pub async fn apply_patch<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    fhir_patch_request: &FHIRPatchRequest,
    max_bytes: usize,
) -> Result<Resource, OperationOutcomeError> {
    let resource = read_patch_target(repo, tenant, project, fhir_patch_request).await?;
    patch_resource(&resource, fhir_patch_request, max_bytes)
}

/// The latest version of the resource a patch names.
///
/// # Errors
///
/// Returns a `not-found` error when there is none.
pub async fn read_patch_target<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    fhir_patch_request: &FHIRPatchRequest,
) -> Result<Resource, OperationOutcomeError> {
    repo.read_latest(
        tenant,
        project,
        &fhir_patch_request.resource_type,
        &ResourceId::new(fhir_patch_request.id.clone()),
    )
    .await?
    .ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::not_found(),
            format!("Resource with id '{}' not found", fhir_patch_request.id),
        )
    })
}

/// The most bytes the `copy` operations of one patch may add to a resource.
/// `copy` is the only operation that adds more than its request carries. A
/// `move` to a deeper path spends it too: it adds nothing, but what it moves is
/// measured as a copy is, and a patch may repeat it any number of times.
const MAX_PATCH_COPY_BYTES: usize = 4 * 1024 * 1024;

/// The memory a copy of `value` takes, in bytes.
fn json_size(value: &serde_json::Value) -> usize {
    use serde_json::Value;

    size_of::<Value>()
        + match value {
            Value::String(text) => text.len(),
            Value::Array(items) => items.iter().map(json_size).sum(),
            Value::Object(fields) => fields
                .iter()
                .map(|(name, value)| name.len() + json_size(value))
                .sum(),
            _ => 0,
        }
}

/// Refuses a patch whose copies, and moves to a deeper path, exceed
/// [`MAX_PATCH_COPY_BYTES`].
fn copies_too_much() -> OperationOutcomeError {
    let error = OperationOutcomeError::error(
        IssueType::too_costly(),
        format!(
            "JSON patch copies, or moves to a deeper path, more than {MAX_PATCH_COPY_BYTES} bytes."
        ),
    );

    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// The deepest a patched resource may nest objects and arrays: as deep as a
/// request body may, which is read with `serde_json`'s limit of 128 levels and
/// so holds at most 127.
const MAX_PATCH_DEPTH: usize = 127;

/// How deep `value` nests objects and arrays. Anything else is 0.
fn json_depth(value: &serde_json::Value) -> usize {
    use serde_json::Value;

    match value {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(fields) => 1 + fields.values().map(json_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Whether `operation` would leave `json`, which nests no deeper than
/// [`MAX_PATCH_DEPTH`], nesting deeper than that.
///
/// An operation writes one value at one path, so only that value can be
/// deeper than before: by the members of its path and its own depth. A value
/// copied or moved no deeper than it was is not walked.
fn nests_too_deep(json: &serde_json::Value, operation: &json_patch::PatchOperation) -> bool {
    use json_patch::PatchOperation;

    let (path, value) = match operation {
        PatchOperation::Add(add) => (&add.path, Some(&add.value)),
        PatchOperation::Replace(replace) => (&replace.path, Some(&replace.value)),
        PatchOperation::Copy(copy) if copy.path.count() > copy.from.count() => {
            (&copy.path, json.pointer(copy.from.as_str()))
        }
        PatchOperation::Move(moved) if moved.path.count() > moved.from.count() => {
            (&moved.path, json.pointer(moved.from.as_str()))
        }
        _ => return false,
    };

    value.is_some_and(|value| path.count() + json_depth(value) > MAX_PATCH_DEPTH)
}

/// Refuses a patch that leaves a resource nested deeper than a request may carry.
fn result_too_deep() -> OperationOutcomeError {
    let error = OperationOutcomeError::error(
        IssueType::too_costly(),
        format!(
            "The patched resource nests deeper than {MAX_PATCH_DEPTH} levels, the most a \
             request may carry."
        ),
    );

    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// The bytes `value` takes as JSON, counted without building it.
fn json_bytes(value: &serde_json::Value) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // Counting cannot fail, and a value that does not serialize is refused as it is read back.
    let _ = serde_json::to_writer(&mut count, value);
    count.0
}

/// Refuses a patch that leaves a resource larger than a request may carry.
fn result_too_large(max_bytes: usize) -> OperationOutcomeError {
    let error = OperationOutcomeError::error(
        IssueType::too_costly(),
        format!(
            "The patched resource is larger than {max_bytes} bytes, the most a request may carry."
        ),
    );

    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// Applies the patch to `resource`, which may not change its type or `id`.
///
/// What a patch stores is bounded like what a request carries: its result may
/// be at most `max_bytes` of JSON, so no number of patches grows a resource
/// past what a client could have sent whole. A resource already past that can
/// still be patched smaller. Nor may it nest deeper than a request body does
/// ([`MAX_PATCH_DEPTH`]), after any of its operations: the value is measured,
/// read back as a resource and dropped by functions that call themselves once
/// for each level.
///
/// # Errors
///
/// Returns an error when the patch does not apply, copies or moves deeper more
/// than [`MAX_PATCH_COPY_BYTES`], its result is too large, too deeply nested or
/// not a valid resource, or the type or `id` changed.
pub fn patch_resource(
    resource: &Resource,
    fhir_patch_request: &FHIRPatchRequest,
    max_bytes: usize,
) -> Result<Resource, OperationOutcomeError> {
    let mut json = resource.to_json_value().map_err(ServerError::from)?;

    // `json` is dropped when the patch fails, so the operations are applied
    // one by one without the undo log `json_patch::patch` keeps.
    let mut copy_budget = MAX_PATCH_COPY_BYTES;
    for (index, operation) in fhir_patch_request.patch.iter().enumerate() {
        if nests_too_deep(&json, operation) {
            return Err(result_too_deep());
        }

        // What a copy copies and what a move puts deeper are both measured, so
        // both are charged: no number of either has more than the budget walked.
        let measured = match operation {
            json_patch::PatchOperation::Copy(copy) => Some(&copy.from),
            json_patch::PatchOperation::Move(moved) if moved.path.count() > moved.from.count() => {
                Some(&moved.from)
            }
            _ => None,
        };
        if let Some(source) = measured.and_then(|from| json.pointer(from.as_str())) {
            copy_budget = copy_budget
                .checked_sub(json_size(source))
                .ok_or_else(copies_too_much)?;
        }

        json_patch::patch_unsafe(&mut json, std::slice::from_ref(operation)).map_err(|mut e| {
            e.operation = index;
            OperationOutcomeError::error(
                IssueType::invalid(),
                format!("Failed to apply JSON patch: '{e}'"),
            )
        })?;
    }

    let patched_bytes = json_bytes(&json);
    // The resource's own size is asked only of a result over the limit, so
    // its text is built to be measured: counting it would compile every
    // resource type's writer again, for the counter.
    if patched_bytes > max_bytes && patched_bytes >= resource.to_json().map_or(0, |json| json.len())
    {
        return Err(result_too_large(max_bytes));
    }

    let patched_resource = resource.release().parse_any_type_value(json).map_err(|e| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            format!("Failed to deserialize patched resource '{e}'."),
        )
    })?;

    if resource.resource_type() != patched_resource.resource_type() {
        return Err(OperationOutcomeError::error(
            IssueType::conflict(),
            "Resource type mismatch after patching".to_string(),
        ));
    }

    let patched_id = patched_resource
        .get_field("id")
        .ok_or_else(|| {
            OperationOutcomeError::error(IssueType::invalid(), "Missing resource ID".to_string())
        })?
        .as_any()
        .downcast_ref::<String>()
        .cloned()
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Invalid resource ID type".to_string(),
            )
        })?;

    if fhir_patch_request.id != patched_id {
        return Err(OperationOutcomeError::error(
            IssueType::conflict(),
            "Resource ID mismatch after patching".to_string(),
        ));
    }

    Ok(patched_resource)
}

/// Ends a lane: reads and writes the repository and search index.
pub struct Storage;

/// The bundle entry that holds `resource`.
///
/// # Errors
///
/// Returns an error if `resource` is not R4's: the bundle is.
pub fn to_bundle_entry(
    fhir_api_url: &Url,
    resource: Resource,
    request_method: Option<String>,
) -> Result<BundleEntry, OperationOutcomeError> {
    let resource_type = resource.resource_type();
    let id = resource.id().as_ref().map(|s| s.as_str()).unwrap_or("");

    let mut entry = BundleEntry::default();

    if let Some(request_method) = request_method {
        let http_verb = BoundCode::<HttpVerb>::new(&request_method).unwrap_or(HttpVerb::post());
        entry.request = Some(BundleEntryRequest {
            url: Box::new(FHIRUri {
                value: match &http_verb {
                    h if h == &HttpVerb::post() => Some(resource_type.as_ref().to_string()),
                    h if h == &HttpVerb::delete()
                        || h == &HttpVerb::put()
                        || h == &HttpVerb::patch() =>
                    {
                        Some(format!("{}/{}", resource_type.as_ref(), id))
                    }
                    _ => None,
                },
                ..Default::default()
            }),
            method: http_verb,
            ..Default::default()
        });
    }

    entry.fullUrl = append_path_segments(fhir_api_url, [resource_type.as_ref(), id]).map(|url| {
        Box::new(FHIRUri {
            value: Some(url.to_string()),
            ..Default::default()
        })
    });

    entry.resource = Some(Box::new(resource));

    Ok(entry)
}

/// Refuses an id a caller gives a resource that does not exist yet unless it
/// is a FHIR id: any other could not be addressed in a URL afterwards. A
/// stored resource keeps the id it has, and so does one the server itself
/// writes (`author` is the system): a federated user's `User` and
/// `Membership` are named after their provider and subject, `<provider>|<hash>`.
fn new_resource_id(author: &AuthorKind, id: &str) -> Result<(), OperationOutcomeError> {
    if *author == AuthorKind::System || is_fhir_id(id) {
        Ok(())
    } else {
        Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "A new resource's id must be 1 to 64 letters, digits, '-' or '.'.".to_string(),
        ))
    }
}

/// The options a search runs with: one list of access filters. A caller
/// confined to a patient's compartment gets the one that keeps a search of
/// the type there; one whose scopes on the type are all granular, the one
/// that keeps it to the resources they reach; one whose access policies
/// narrow a type it reads, that type's.
pub(crate) fn search_options<B: Backend>(
    ctx: &ServerCTX<B>,
    request: &SearchRequest,
    count_limit: Option<u64>,
) -> Option<SearchOptions> {
    let resource_type = match request {
        SearchRequest::Type(search) => Some(&search.resource_type),
        SearchRequest::System(_) => None,
    };
    let compartment = ctx.compartment.as_deref().and_then(|patient_id| {
        patient_scope::search_filter(ctx.fhir_version.release(), patient_id, resource_type)
    });
    let granular = resource_type.and_then(|resource_type| {
        granular_scope::search_filter(
            &ctx.user.claims.scope,
            resource_type,
            &SmartResourceScopePermission::Search,
        )
    });
    Some(SearchOptions {
        count_limit,
        access_filters: match resource_type {
            Some(resource_type) => access_filters::with_scoped(
                *resource_type,
                compartment.into_iter().chain(granular),
                &ctx.access_filters,
            ),
            None => ctx.access_filters.clone(),
        },
    })
}

/// The parameters of a search request, whichever level it is at.
fn search_request_parameters(request: &SearchRequest) -> &ParsedParameters {
    match request {
        SearchRequest::Type(r) => &r.parameters,
        SearchRequest::System(r) => &r.parameters,
    }
}

/// One page's entries: the matches, then whatever `_include` added.
///
/// `search.mode` is set on every entry. FHIR requires it to distinguish a
/// match from an include, and a client that renders an included Patient as a
/// search hit is showing the user a result they did not ask for.
fn search_entries(
    fhir_api_root: &Url,
    matches: Vec<Resource>,
    included: Vec<Resource>,
) -> Result<Vec<BundleEntry>, OperationOutcomeError> {
    let entry = |resource, mode: BoundCode<SearchEntryMode>| {
        let mut entry = to_bundle_entry(fhir_api_root, resource, None)?;
        entry.search = Some(BundleEntrySearch {
            mode: Some(mode),
            ..Default::default()
        });
        Ok(entry)
    };

    matches
        .into_iter()
        .map(|resource| entry(resource, SearchEntryMode::match_()))
        .chain(
            included
                .into_iter()
                .map(|resource| entry(resource, SearchEntryMode::include())),
        )
        .collect()
}

pub fn to_bundle(
    bundle_type: BoundCode<BundleType>,
    total: Option<i64>,
    entries: Vec<BundleEntry>,
) -> Bundle {
    Bundle {
        id: None,
        meta: None,
        total: total.map(|t| {
            Box::new(FHIRUnsignedInt {
                value: Some(t as u64),
                ..Default::default()
            })
        }),
        type_: bundle_type,
        entry: Some(entries),
        ..Default::default()
    }
}

/// Refuses a write unless the caller's access policies let a search reach
/// `resource` ([`ServerCTX::access_filters`]): the version stored before it, and the one
/// it would store. A caller can then neither change what they could not find
/// nor move a resource out of, or into, what they can.
async fn writable<B: Backend>(
    ctx: &ServerCTX<B>,
    resource: &Resource,
) -> Result<(), OperationOutcomeError> {
    if access_filters::reaches(ctx.fhir_version.release(), &ctx.access_filters, resource).await {
        Ok(())
    } else {
        Err(forbidden(
            "An access policy's constraints do not let you write this resource.",
        ))
    }
}

/// Gives `resource` the id and `meta` the repository will store it with for
/// `author`: `id`, or a new one for a create, and the repository's own version,
/// time and author in place of what the body says of them. It is done in
/// place, with the two functions the repository itself uses, so nothing is
/// copied; the repository sets the same fields again when it writes.
fn stamp_as_stored(
    resource: &mut Resource,
    id: Option<&str>,
    author_kind: &AuthorKind,
    author: &AuthorId,
) -> Result<(), OperationOutcomeError> {
    set_resource_id(resource, id.map(str::to_string))?;
    set_resource_meta(resource, author_kind, author)
}

/// [`writable`] for the body of a write, checked as the repository will store
/// it rather than as the caller sent it.
///
/// The two differ. A body carries whatever id and `meta` its sender chose, and
/// the repository then replaces them: a create gets a new id, an update or a
/// patch is stored under the id in the URL, and every write gets the
/// repository's version, time and author. A constraint on those, checked on
/// the body as sent, would be answered by the caller. Say a policy lets
/// someone write `Patient?_id=a` and the Patients of their own organization:
/// a create of a Patient of another organization whose body says `"id": "a"`
/// would pass as Patient `a`, and then be stored under a new id as a Patient
/// they may not write. The same holds for a patch that rewrites `/id`, and
/// for a body whose `meta.lastUpdated` is picked to meet a `_lastUpdated`
/// constraint.
///
/// So `resource` is first stamped with what the repository will write
/// ([`stamp_as_stored`]): under `id` for an update or a patch, under a new id
/// (`None`) for a create. A caller with no constraints is let through with
/// `resource` untouched.
async fn writable_once_stored<B: Backend>(
    ctx: &ServerCTX<B>,
    resource: &mut Resource,
    id: Option<&str>,
) -> Result<(), OperationOutcomeError> {
    if ctx.access_filters.is_empty() {
        return Ok(());
    }
    let claims = &ctx.user.claims;
    stamp_as_stored(resource, id, &claims.resource_type, &claims.sub)?;
    writable(ctx, resource).await
}

/// Deletes every match of `search`, each as its own instance delete through
/// the client so it gets its lane's checks and sync hooks. The deletes commit
/// together: in the lane's transaction when it opened one, else in one here.
async fn delete_matches<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    search: SearchRequest,
) -> Result<(), OperationOutcomeError> {
    let delete_limit = state.config.fhir.delete_limit;
    let found = state
        .search
        .search(
            &ctx.fhir_version,
            &ctx.tenant,
            &ctx.project,
            &search,
            search_options(ctx, &search, Some(delete_limit + 1)),
        )
        .await?;
    if found.entries.len() as u64 > delete_limit {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            format!("Too many resources to delete at once. Limit to '{delete_limit}'."),
        ));
    }

    if state.repo.in_transaction() {
        return delete_each(state, state.repo.clone(), ctx, found.entries).await;
    }

    let repo = Arc::new(state.repo.transaction(true).await?);
    let result = delete_each(state, repo.clone(), ctx, found.entries).await;
    let repo = Arc::try_unwrap(repo).map_err(|_| TransactionError::ClientStillShared)?;
    match result {
        Ok(()) => repo.commit().await,
        Err(error) => {
            repo.rollback().await?;
            Err(error)
        }
    }
}

/// One instance delete per entry, through a client on `repo`.
async fn delete_each<B: Backend>(
    state: &ClientState<B>,
    repo: Arc<B::Repo>,
    ctx: &ServerCTX<B>,
    entries: Vec<SearchEntry>,
) -> Result<(), OperationOutcomeError> {
    let client = FHIRServerClient::new(state.client_config().repo(repo).build()?);
    let ctx = Arc::new(ctx.swap_client(Arc::new(client)));
    for entry in entries {
        ctx.client
            .delete_instance(
                ctx.clone(),
                entry.resource_type,
                entry.id.as_ref().to_string(),
            )
            .await?;
    }
    Ok(())
}

impl<B: Backend> Handler<B> for Storage {
    #[tracing::instrument(name = "storage_middleware", skip(self, state))]
    fn handle<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
    ) -> Output<'a> {
        Box::pin(async move {
            match request {
                FHIRRequest::Create(mut create_request) => {
                    writable_once_stored(&ctx, &mut create_request.resource, None).await?;
                    Ok(FHIRResponse::Create(FHIRCreateResponse {
                        resource: FHIRRepository::create(
                            state.repo.as_ref(),
                            &ctx.tenant,
                            &ctx.project,
                            &ctx.user.claims,
                            &ctx.fhir_version,
                            create_request.resource,
                        )
                        .await?,
                    }))
                }
                FHIRRequest::Read(read_request) => {
                    let resource = state
                        .repo
                        .read_latest(
                            &ctx.tenant,
                            &ctx.project,
                            &read_request.resource_type,
                            &ResourceId::new(read_request.id),
                        )
                        .await?;

                    Ok(FHIRResponse::Read(FHIRReadResponse { resource }))
                }
                FHIRRequest::Delete(DeleteRequest::Instance(delete_request)) => {
                    let current_resource = FHIRRepository::read_latest(
                        state.repo.as_ref(),
                        &ctx.tenant,
                        &ctx.project,
                        &delete_request.resource_type,
                        &ResourceId::new(delete_request.id.clone()),
                    )
                    .await?;
                    let Some(resource) = current_resource else {
                        return Err(OperationOutcomeError::error(
                            IssueType::not_found(),
                            format!("Resource with id '{}' not found", delete_request.id),
                        ));
                    };
                    writable(&ctx, &resource).await?;

                    Ok(FHIRResponse::Delete(DeleteResponse::Instance(Box::new(
                        FHIRDeleteInstanceResponse {
                            resource: FHIRRepository::delete(
                                state.repo.as_ref(),
                                &ctx.tenant,
                                &ctx.project,
                                &ctx.user.claims,
                                &ctx.fhir_version,
                                resource,
                                &delete_request.id,
                            )
                            .await?,
                        },
                    ))))
                }
                FHIRRequest::Delete(DeleteRequest::Type(delete_request)) => {
                    delete_matches(
                        state,
                        &ctx,
                        SearchRequest::Type(FHIRSearchTypeRequest {
                            resource_type: delete_request.resource_type,
                            parameters: delete_request.parameters,
                        }),
                    )
                    .await?;

                    Ok(FHIRResponse::Delete(DeleteResponse::Type(
                        FHIRDeleteTypeResponse {},
                    )))
                }
                FHIRRequest::Delete(DeleteRequest::System(delete_request)) => {
                    delete_matches(
                        state,
                        &ctx,
                        SearchRequest::System(FHIRSearchSystemRequest {
                            parameters: delete_request.parameters,
                        }),
                    )
                    .await?;

                    Ok(FHIRResponse::Delete(DeleteResponse::System(
                        FHIRDeleteSystemResponse {},
                    )))
                }
                FHIRRequest::VersionRead(vread_request) => {
                    let resource = state
                        .repo
                        .read_version(
                            &ctx.tenant,
                            &ctx.project,
                            &vread_request.resource_type,
                            &ResourceId::new(vread_request.id.clone()),
                            &vread_request.version_id,
                        )
                        .await?;

                    let Some(resource) = resource else {
                        return Err(OperationOutcomeError::error(
                            IssueType::not_found(),
                            format!(
                                "Version '{}' of resource '{}/{}' not found",
                                vread_request.version_id.as_ref(),
                                vread_request.resource_type.as_ref(),
                                vread_request.id
                            ),
                        ));
                    };
                    Ok(FHIRResponse::VersionRead(FHIRVersionReadResponse {
                        resource,
                    }))
                }
                FHIRRequest::History(history_request) => {
                    let history_resources = state
                        .repo
                        .history(&ctx.tenant, &ctx.project, &history_request)
                        .await?;
                    // Only the versions the caller's access policies let a search
                    // of their type reach, each checked as it was written. A
                    // hidden resource's history is empty, as a missing one's is.
                    let history_resources = access_filters::reached(
                        ctx.fhir_version.release(),
                        &ctx.access_filters,
                        history_resources,
                        |entry| &entry.resource,
                    )
                    .await;

                    let fhir_api_root =
                        api_fhir_root_url(&state.config.api_uri, &ctx.tenant, &ctx.project)?;

                    let bundle = to_bundle(
                        BundleType::history(),
                        None,
                        history_resources
                            .into_iter()
                            .map(|r| {
                                to_bundle_entry(&fhir_api_root, r.resource, Some(r.request_method))
                            })
                            .collect::<Result<_, _>>()?,
                    );

                    Ok(FHIRResponse::History(match history_request {
                        HistoryRequest::Instance(_) => {
                            HistoryResponse::Instance(FHIRHistoryInstanceResponse { bundle })
                        }
                        HistoryRequest::Type(_) => {
                            HistoryResponse::Type(FHIRHistoryTypeResponse { bundle })
                        }
                        HistoryRequest::System(_) => {
                            HistoryResponse::System(FHIRHistorySystemResponse { bundle })
                        }
                    }))
                }
                FHIRRequest::Update(UpdateRequest::Instance(mut update_request)) => {
                    // The URL names the resource. A body that names another
                    // one is a client error, not a request to move it.
                    if let Some(body_id) = update_request.resource.id()
                        && body_id != &update_request.id
                    {
                        return Err(OperationOutcomeError::error(
                            IssueType::invalid(),
                            format!(
                                "The resource's id '{body_id}' does not match the id '{}' in the request URL.",
                                update_request.id
                            ),
                        ));
                    }

                    let current = state
                        .repo
                        .read_latest(
                            &ctx.tenant,
                            &ctx.project,
                            &update_request.resource_type,
                            &ResourceId::new(update_request.id.clone()),
                        )
                        .await?;
                    match &current {
                        Some(current) => writable(&ctx, current).await?,
                        None => {
                            new_resource_id(&ctx.user.claims.resource_type, &update_request.id)?;
                        }
                    }
                    writable_once_stored(
                        &ctx,
                        &mut update_request.resource,
                        Some(&update_request.id),
                    )
                    .await?;

                    let resource = FHIRRepository::update(
                        state.repo.as_ref(),
                        &ctx.tenant,
                        &ctx.project,
                        &ctx.user.claims,
                        &ctx.fhir_version,
                        update_request.resource,
                        &update_request.id,
                    )
                    .await?;

                    // Update as create: a resource that did not exist is
                    // created with the given id.
                    Ok(match current {
                        Some(_) => FHIRResponse::Update(FHIRUpdateResponse { resource }),
                        None => FHIRResponse::Create(FHIRCreateResponse { resource }),
                    })
                }
                FHIRRequest::Update(UpdateRequest::Conditional(mut update_request)) => {
                    let update_parameters = update_request
                        .parameters
                        .parameters()
                        .iter()
                        .filter(|p| matches!(p, ParsedParameter::Resource(_)))
                        .cloned()
                        .collect();

                    let update_search = SearchRequest::Type(FHIRSearchTypeRequest {
                        resource_type: update_request.resource_type,
                        parameters: ParsedParameters::new(update_parameters),
                    });
                    let search_results = state
                        .search
                        .search(
                            &ctx.fhir_version,
                            &ctx.tenant,
                            &ctx.project,
                            &update_search,
                            search_options(&ctx, &update_search, None),
                        )
                        .await?;
                    // No matches, no id provided:
                    //   The server creates the resource.
                    // No matches, id provided:
                    //   The server treats the interaction as an Update as Create interaction (or rejects it, if it does not support Update as Create)
                    match search_results.entries.len() {
                        0 => {
                            let id = update_request
                                .resource
                                .get_field("id")
                                .and_then(|id| id.as_any().downcast_ref::<String>())
                                .cloned();

                            // From R5 but Applying here on all versions to dissallow updating a Resource if it already exists
                            if let Some(id) = id {
                                let latest = state
                                    .repo
                                    .read_latest(
                                        &ctx.tenant,
                                        &ctx.project,
                                        &update_request.resource_type,
                                        &ResourceId::new(id.clone()),
                                    )
                                    .await?;

                                if latest.is_some() {
                                    return Err(OperationOutcomeError::error(
                                        IssueType::conflict(),
                                        "Resource exists but not found in conditional criteria."
                                            .to_string(),
                                    ));
                                }
                                new_resource_id(&ctx.user.claims.resource_type, &id)?;
                                writable_once_stored(&ctx, &mut update_request.resource, Some(&id))
                                    .await?;

                                // Update as create, answered as the instance
                                // update answers it: the resource is new.
                                Ok(FHIRResponse::Create(FHIRCreateResponse {
                                    resource: FHIRRepository::update(
                                        state.repo.as_ref(),
                                        &ctx.tenant,
                                        &ctx.project,
                                        &ctx.user.claims,
                                        &ctx.fhir_version,
                                        update_request.resource,
                                        &id,
                                    )
                                    .await?,
                                }))
                            } else {
                                writable_once_stored(&ctx, &mut update_request.resource, None)
                                    .await?;
                                Ok(FHIRResponse::Create(FHIRCreateResponse {
                                    resource: FHIRRepository::create(
                                        state.repo.as_ref(),
                                        &ctx.tenant,
                                        &ctx.project,
                                        &ctx.user.claims,
                                        &ctx.fhir_version,
                                        update_request.resource,
                                    )
                                    .await?,
                                }))
                            }
                        }
                        1 => {
                            let search_result = search_results.entries.into_iter().next().unwrap();

                            if update_request.resource_type != search_result.resource_type {
                                return Err(OperationOutcomeError::error(
                                    IssueType::conflict(),
                                    "Resource type mismatch".to_string(),
                                ));
                            }

                            let resource_id_body = update_request
                                .resource
                                .get_field("id")
                                .and_then(|id| id.as_any().downcast_ref::<String>());

                            // If body has resource Id verify it's the same as one in search result.
                            if resource_id_body.is_some()
                                && resource_id_body.map(String::as_str)
                                    != Some(search_result.id.as_ref())
                            {
                                return Err(OperationOutcomeError::error(
                                    IssueType::invalid(),
                                    format!(
                                        "The resource's id does not match the id '{}' of the resource the search matched.",
                                        search_result.id.as_ref()
                                    ),
                                ));
                            }

                            // The search found it through the index, which can lag:
                            // the stored version decides.
                            if !ctx.access_filters.is_empty()
                                && let Some(current) = state
                                    .repo
                                    .read_latest(
                                        &ctx.tenant,
                                        &ctx.project,
                                        &search_result.resource_type,
                                        &search_result.id,
                                    )
                                    .await?
                            {
                                writable(&ctx, &current).await?;
                            }
                            writable_once_stored(
                                &ctx,
                                &mut update_request.resource,
                                Some(search_result.id.as_ref()),
                            )
                            .await?;

                            Ok(FHIRResponse::Update(FHIRUpdateResponse {
                                resource: FHIRRepository::update(
                                    state.repo.as_ref(),
                                    &ctx.tenant,
                                    &ctx.project,
                                    &ctx.user.claims,
                                    &ctx.fhir_version,
                                    update_request.resource,
                                    search_result.id.as_ref(),
                                )
                                .await?,
                            }))
                        }
                        _ => Err(OperationOutcomeError::error(
                            IssueType::conflict(),
                            "Multiple resources found for conditional update.".to_string(),
                        )),
                    }
                }
                FHIRRequest::Search(search_request) => {
                    let fhir_api_root =
                        api_fhir_root_url(&state.config.api_uri, &ctx.tenant, &ctx.project)?;

                    let search_results = state
                        .search
                        .search(
                            &ctx.fhir_version,
                            &ctx.tenant,
                            &ctx.project,
                            &search_request,
                            search_options(&ctx, &search_request, None),
                        )
                        .await?;
                    let version_ids = search_results
                        .entries
                        .iter()
                        .map(|v| &v.version_id)
                        .collect::<Vec<_>>();

                    let resources = state
                        .repo
                        .read_by_version_ids(
                            &ctx.tenant,
                            &ctx.project,
                            version_ids.as_slice(),
                            haste_repository::fhir::CachePolicy::NoCache,
                        )
                        .await?;

                    // `_include` and `_revinclude` add entries beside this
                    // page of matches; neither changes which resources
                    // matched, so `total` is untouched.
                    let parameters = search_request_parameters(&search_request);
                    let included =
                        search_includes::resolve(state, &ctx, parameters, &resources).await?;

                    let bundle = to_bundle(
                        BundleType::searchset(),
                        search_results.total,
                        search_entries(&fhir_api_root, resources, included)?,
                    );

                    Ok(FHIRResponse::Search(match search_request {
                        SearchRequest::Type(_) => {
                            SearchResponse::Type(FHIRSearchTypeResponse { bundle })
                        }
                        SearchRequest::System(_) => {
                            SearchResponse::System(FHIRSearchSystemResponse { bundle })
                        }
                    }))
                }
                FHIRRequest::Transaction(transaction_request) => {
                    // Run sort before creating transaction.
                    // So that transaction is only used for the direct submission of the sorted entries.
                    // We want to limit time within a transaction as much as possible.
                    let sorted_transaction = build_sorted_transaction_graph(
                        state,
                        &ctx,
                        transaction_request.resource.entry.unwrap_or_default(),
                    )
                    .await?;

                    let transaction_repo = Arc::new(state.repo.transaction(true).await?);

                    let bundle_response = {
                        let transaction_client = FHIRServerClient::new(
                            state
                                .client_config()
                                .repo(transaction_repo.clone())
                                .build()?,
                        );

                        let transaction_context =
                            Arc::new(ctx.swap_client(Arc::new(transaction_client)));

                        process_transaction_bundle(
                            transaction_context.client.as_ref(),
                            transaction_context.clone(),
                            sorted_transaction,
                        )
                        .await
                    };

                    let repo = Arc::try_unwrap(transaction_repo)
                        .map_err(|_| TransactionError::ClientStillShared)?;

                    match bundle_response {
                        Ok(transaction_bundle) => {
                            repo.commit().await?;
                            Ok(FHIRResponse::Transaction(FHIRTransactionResponse {
                                resource: transaction_bundle,
                            }))
                        }
                        Err(operation_error) => {
                            tracing::info!("Rolling back transaction due to error");
                            repo.rollback().await?;
                            Err(operation_error)
                        }
                    }
                }
                FHIRRequest::Batch(batch_request) => {
                    let batch_client = FHIRServerClient::new(state.client_config().build()?);

                    let batch_context = Arc::new(ctx.swap_client(Arc::new(batch_client)));

                    Ok(FHIRResponse::Batch(FHIRBatchResponse {
                        resource: process_batch_bundle(
                            batch_context.client.as_ref(),
                            batch_context.clone(),
                            batch_request.resource.entry.unwrap_or_default(),
                        )
                        .await?,
                    }))
                }
                FHIRRequest::Patch(patch_request) => {
                    let current = read_patch_target(
                        state.repo.as_ref(),
                        &ctx.tenant,
                        &ctx.project,
                        &patch_request,
                    )
                    .await?;
                    writable(&ctx, &current).await?;
                    let mut patched_resource = patch_resource(
                        &current,
                        &patch_request,
                        state.config.max_request_body_size,
                    )?;
                    writable_once_stored(&ctx, &mut patched_resource, Some(&patch_request.id))
                        .await?;

                    Ok(FHIRResponse::Patch(FHIRPatchResponse {
                        resource: FHIRRepository::update(
                            state.repo.as_ref(),
                            &ctx.tenant,
                            &ctx.project,
                            &ctx.user.claims,
                            &ctx.fhir_version,
                            patched_resource,
                            &patch_request.id,
                        )
                        .await?,
                    }))
                }
                FHIRRequest::Capabilities | FHIRRequest::Invocation(_) => {
                    Err(OperationOutcomeError::error(
                        IssueType::not_supported(),
                        "Unsupported FHIR operation".to_string(),
                    ))
                }
                FHIRRequest::Compartment(compartment_request) => {
                    process_compartment_request(
                        ctx.client.as_ref(),
                        ctx.clone(),
                        &compartment_request,
                    )
                    .await
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::r4::generated::resources::Patient;
    use haste_fhir_model::{AnyResourceType, FHIRRelease};

    /// A caller names a new resource with a FHIR id or not at all. The server
    /// names a federated user's `User` and `Membership` itself, with an id
    /// that is not one.
    #[test]
    fn only_the_server_gives_a_new_resource_an_id_that_is_not_a_fhir_id() {
        let federated = "okta|2jmj7l5rSw0yVb_vlWAYkK_YBwk";

        assert!(new_resource_id(&AuthorKind::System, federated).is_ok());
        for caller in [
            AuthorKind::Membership,
            AuthorKind::ClientApplication,
            AuthorKind::OperationDefinition,
        ] {
            assert!(new_resource_id(&caller, federated).is_err(), "{caller:?}");
            assert!(new_resource_id(&caller, "okta.2jmj7l5rSw0yVb-vlWAYkK").is_ok());
        }
    }

    /// `fullUrl` has to address the resource under the FHIR root. The root's
    /// last segment is `fhir`, which `Url::join` would treat as the document to
    /// resolve against and drop.
    #[test]
    fn bundle_entry_full_url_addresses_the_resource() {
        let root = Url::parse("https://api.haste.health/w/acme/default/api/v1/fhir").unwrap();

        let entry = to_bundle_entry(
            &root,
            Resource::R4(r4::Resource::Patient(Patient {
                id: Some("123".to_string()),
                ..Default::default()
            })),
            None,
        )
        .unwrap();

        assert_eq!(
            entry.fullUrl.and_then(|url| url.value).as_deref(),
            Some("https://api.haste.health/w/acme/default/api/v1/fhir/Patient/123")
        );
    }

    /// The most bytes a request may carry in these tests.
    const MAX_BYTES: usize = 4 * 1024 * 1024;

    /// The rows of a caller who may reach `Patient/a` and the Patients of organization 1.
    fn patient_a_or_organization_1() -> Vec<haste_fhir_search::AccessFilter> {
        use haste_fhir_client::url::{ParsedParameter, ParsedParameters};
        use haste_fhir_search::{AccessFilter, AllOf, AnyOf};

        let branch = |query: &str| {
            AllOf(
                ParsedParameters::try_from(query)
                    .unwrap()
                    .owned_parameters()
                    .into_iter()
                    .map(|parameter| match parameter {
                        ParsedParameter::Resource(p) | ParsedParameter::Result(p) => p,
                    })
                    .collect(),
            )
        };
        vec![AccessFilter {
            resource_type: AnyResourceType::Patient,
            permit: Some(AnyOf(vec![
                branch("_id=a"),
                branch("organization=Organization/1"),
            ])),
            deny: AnyOf(vec![]),
        }]
    }

    fn patient(json: serde_json::Value) -> Resource {
        FHIRRelease::R4.parse_any_type_value(json).unwrap()
    }

    /// Whether the caller's rows reach `resource` once stored under `id`, or created.
    async fn reaches_as_stored(resource: &Resource, id: Option<&str>) -> bool {
        let author = AuthorId::new("member-1".to_string());
        let mut stored = resource.clone();
        stamp_as_stored(&mut stored, id, &AuthorKind::Membership, &author).unwrap();
        access_filters::reaches(
            haste_fhir_model::FHIRRelease::R4,
            &patient_a_or_organization_1(),
            &stored,
        )
        .await
    }

    #[tokio::test]
    async fn a_create_is_checked_under_the_id_it_gets_not_the_one_it_names() {
        // Regression test: the body was checked as sent, and its id is replaced.
        let outside = patient(serde_json::json!({
            "resourceType": "Patient", "id": "a",
            "managingOrganization": {"reference": "Organization/2"}
        }));
        // As sent it looks like the Patient the caller may reach.
        assert!(
            access_filters::reaches(
                haste_fhir_model::FHIRRelease::R4,
                &patient_a_or_organization_1(),
                &outside
            )
            .await
        );
        assert!(!reaches_as_stored(&outside, None).await);

        let inside = patient(serde_json::json!({
            "resourceType": "Patient", "id": "anything",
            "managingOrganization": {"reference": "Organization/1"}
        }));
        assert!(reaches_as_stored(&inside, None).await);
    }

    #[tokio::test]
    async fn an_update_is_checked_under_the_id_it_is_stored_with() {
        let unnamed = patient(serde_json::json!({
            "resourceType": "Patient",
            "managingOrganization": {"reference": "Organization/2"}
        }));
        assert!(reaches_as_stored(&unnamed, Some("a")).await);
        assert!(!reaches_as_stored(&unnamed, Some("b")).await);
    }

    #[test]
    fn what_is_stored_has_the_meta_the_repository_writes() {
        let mut stored = patient(serde_json::json!({
            "resourceType": "Patient", "id": "a",
            "meta": {"versionId": "sent", "lastUpdated": "1999-01-01T00:00:00Z", "tag": [{"code": "kept"}]}
        }));
        let author = AuthorId::new("member-1".to_string());
        stamp_as_stored(&mut stored, Some("a"), &AuthorKind::Membership, &author).unwrap();
        let stored = serde_json::to_value(&stored).unwrap();

        assert_ne!(stored["meta"]["versionId"], "sent");
        assert_ne!(stored["meta"]["lastUpdated"], "1999-01-01T00:00:00Z");
        // What the repository leaves alone stays.
        assert_eq!(stored["meta"]["tag"][0]["code"], "kept");
        assert!(stored["meta"].to_string().contains("member-1"), "{stored}");
    }

    fn patch_patient(operations: serde_json::Value) -> Result<Resource, OperationOutcomeError> {
        let patient = FHIRRelease::R4
            .parse_any_type(
                br#"{"resourceType":"Patient","id":"jp","name":[{"family":"Doe","given":["Jo"]}]}"#,
            )
            .unwrap();

        patch_resource(
            &patient,
            &FHIRPatchRequest {
                resource_type: AnyResourceType::Patient,
                id: "jp".to_string(),
                patch: serde_json::from_value(operations).unwrap(),
            },
            MAX_BYTES,
        )
    }

    /// A Basic whose one extension holds `bytes` of text, and `operations` applied to it.
    fn patch_basic(
        bytes: usize,
        operations: serde_json::Value,
    ) -> Result<Resource, OperationOutcomeError> {
        let basic = FHIRRelease::R4
            .parse_any_type_value(serde_json::json!({
                "resourceType": "Basic", "id": "big", "code": {"text": "c"},
                "extension": [{"url": "http://example.com/e", "valueString": "x".repeat(bytes)}]
            }))
            .unwrap();

        patch_resource(
            &basic,
            &FHIRPatchRequest {
                resource_type: AnyResourceType::Basic,
                id: "big".to_string(),
                patch: serde_json::from_value(operations).unwrap(),
            },
            MAX_BYTES,
        )
    }

    #[test]
    fn a_patch_may_not_leave_a_resource_larger_than_a_request() {
        // Regression test: each patch was bounded and its result was not, so a copy a
        // request repeated grew a resource without end.
        let copy =
            serde_json::json!([{"op": "copy", "from": "/extension/0", "path": "/extension/-"}]);

        // Twice 1 MiB fits; twice 3 MiB does not, though the copy itself is within its budget.
        assert!(patch_basic(1024 * 1024, copy.clone()).is_ok());
        let refused = patch_basic(3 * 1024 * 1024, copy).unwrap_err();
        assert_eq!(refused.http_status(), 422);
        assert!(
            refused.to_string().contains("larger than 4194304 bytes"),
            "{refused}"
        );
    }

    #[test]
    fn a_resource_already_too_large_can_be_patched_smaller() {
        let add = serde_json::json!([{"op": "add", "path": "/extension/-", "value": {"url": "http://example.com/f", "valueString": "y"}}]);
        assert_eq!(
            patch_basic(5 * 1024 * 1024, add).unwrap_err().http_status(),
            422
        );

        let shorter = serde_json::json!([{"op": "replace", "path": "/extension/0/valueString", "value": "short"}]);
        assert!(patch_basic(5 * 1024 * 1024, shorter).is_ok());
        // Still past the limit, and smaller than it was.
        let still_large = serde_json::json!([{"op": "replace", "path": "/extension/0/valueString", "value": "x".repeat(5 * 1024 * 1024 - 1)}]);
        assert!(patch_basic(5 * 1024 * 1024, still_large).is_ok());
    }

    #[test]
    fn patch_copies_a_value() {
        let patched = patch_patient(serde_json::json!([
            {"op": "copy", "from": "/name/0", "path": "/name/-"}
        ]))
        .unwrap();

        let Resource::R4(r4::Resource::Patient(patient)) = patched else {
            panic!("patched resource is not a Patient");
        };
        assert_eq!(patient.name.map(|names| names.len()), Some(2));
    }

    /// Copying an array into itself doubles it, so 64 copies cannot be applied.
    #[test]
    fn patch_refuses_copies_over_the_limit() {
        let copy = serde_json::json!({"op": "copy", "from": "/name", "path": "/name/-"});

        let error = patch_patient(vec![copy; 64].into()).unwrap_err();

        assert_eq!(error.http_status(), 422);
        assert_eq!(error.outcome().issue[0].code.as_str(), Some("too-costly"));
    }

    /// A Patient whose extension holds one extension, and `operations` applied to it.
    fn patch_nested_patient(
        operations: serde_json::Value,
    ) -> Result<Resource, OperationOutcomeError> {
        let patient = FHIRRelease::R4
            .parse_any_type_value(serde_json::json!({
                "resourceType": "Patient", "id": "jp",
                "extension": [{"url": "http://example.com/a", "extension": [
                    {"url": "b", "valueString": "x"}
                ]}]
            }))
            .unwrap();

        patch_resource(
            &patient,
            &FHIRPatchRequest {
                resource_type: AnyResourceType::Patient,
                id: "jp".to_string(),
                patch: serde_json::from_value(operations).unwrap(),
            },
            MAX_BYTES,
        )
    }

    /// Each copy puts the outer extension into its own innermost one, so the
    /// resource nests twice as deep after every operation: 35 levels after
    /// four of them, 131 after six.
    #[test]
    fn a_patch_may_not_nest_a_resource_deeper_than_a_request() {
        let copy_into_itself = |copies: usize| {
            // The innermost `extension` array, from the outer extension.
            let mut innermost = "/extension".to_string();
            let operations: Vec<_> = (0..copies)
                .map(|_| {
                    let path = format!("/extension/0{innermost}/1");
                    innermost = format!("{innermost}/1{innermost}");
                    serde_json::json!({"op": "copy", "from": "/extension/0", "path": path})
                })
                .collect();
            patch_nested_patient(operations.into())
        };

        assert!(copy_into_itself(4).is_ok());
        let refused = copy_into_itself(6).unwrap_err();
        assert_eq!(refused.http_status(), 422);
        assert!(
            refused.to_string().contains("nests deeper than 127 levels"),
            "{refused}"
        );
        // Sixteen would nest 131,075 deep: refused before anything walks it.
        assert_eq!(copy_into_itself(16).unwrap_err().http_status(), 422);
    }

    /// A value a request carries is as deep as its own nesting and its path's
    /// together, wherever it is added, replaced or moved to.
    #[test]
    fn a_patch_counts_the_path_a_value_is_written_at() {
        // 62 extensions inside one another nest 125 deep.
        let deep = (0..62).fold(
            serde_json::json!({"url": "b", "valueString": "x"}),
            |inner, _| serde_json::json!({"url": "http://example.com/a", "extension": [inner]}),
        );
        let refused = |operation: serde_json::Value| {
            let error = patch_nested_patient(serde_json::json!([operation])).unwrap_err();
            assert_eq!(error.http_status(), 422);
            assert!(error.to_string().contains("nests deeper"), "{error}");
        };

        refused(serde_json::json!(
            {"op": "add", "path": "/extension/0/extension/-", "value": deep}
        ));
        refused(serde_json::json!(
            {"op": "replace", "path": "/extension/0/extension/0", "value": deep}
        ));

        // A value one extension shallower fits two levels down, and not moved to five.
        let shallower = deep["extension"][0].clone();
        let error = patch_nested_patient(serde_json::json!([
            {"op": "add", "path": "/extension/-", "value": shallower},
            {"op": "move", "from": "/extension/1", "path": "/extension/0/extension/0/extension"}
        ]))
        .unwrap_err();
        assert!(error.to_string().contains("nests deeper"), "{error}");
    }

    /// A move to a deeper path has its value measured, so it spends the copy
    /// budget as a copy does: 1 MiB moved up and back down fits three times and
    /// not four. A move to a path no deeper measures nothing and is free.
    #[test]
    fn a_patch_may_not_move_more_to_deeper_paths_than_it_may_copy() {
        const DEEP: &str = "/extension/0/extension/0/valueString";
        let there_and_back = |there: &str, times: usize| {
            let mut operations = vec![serde_json::json!(
                {"op": "replace", "path": DEEP, "value": "x".repeat(1024 * 1024)}
            )];
            for _ in 0..times {
                operations.push(serde_json::json!({"op": "move", "from": DEEP, "path": there}));
                operations.push(serde_json::json!({"op": "move", "from": there, "path": DEEP}));
            }
            patch_nested_patient(operations.into())
        };

        assert!(there_and_back("/extension/0/valueString", 3).is_ok());
        let refused = there_and_back("/extension/0/valueString", 4).unwrap_err();
        assert_eq!(refused.http_status(), 422);
        assert!(
            refused.to_string().contains("moves to a deeper path"),
            "{refused}"
        );

        assert!(there_and_back("/extension/0/extension/0/valueMarkdown", 64).is_ok());
    }

    /// A patch that leaves a valid resource of another type is refused: the
    /// types are compared, not which release's resource each is.
    #[test]
    fn a_patch_may_not_change_the_resource_type() {
        let error = patch_basic(
            1,
            serde_json::json!([
                {"op": "replace", "path": "/resourceType", "value": "Patient"},
                {"op": "remove", "path": "/code"}
            ]),
        )
        .unwrap_err();

        let diagnostics = error.outcome().issue[0].diagnostics.as_ref().unwrap();
        assert_eq!(
            diagnostics.value.as_deref(),
            Some("Resource type mismatch after patching")
        );
    }

    /// A failed operation is reported by its position in the patch.
    #[test]
    fn patch_error_names_the_failed_operation() {
        let error = patch_patient(serde_json::json!([
            {"op": "test", "path": "/id", "value": "jp"},
            {"op": "remove", "path": "/missing"}
        ]))
        .unwrap_err();

        let diagnostics = error.outcome().issue[0].diagnostics.as_ref().unwrap();
        assert!(
            diagnostics
                .value
                .as_deref()
                .unwrap()
                .contains("operation '/1'"),
            "{diagnostics:?}"
        );
    }
}
