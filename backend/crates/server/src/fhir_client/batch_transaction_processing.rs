use crate::{
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{
            Backend,
            auth_z::{access_control::RequestPolicy, scope_check},
        },
        utilities::request_to_resource_type,
    },
    fhir_http::{self, HTTPRequest},
};
use axum::http::Method;
use futures_util::{StreamExt as _, TryStreamExt as _, future, stream};
use haste_fhir_client::{
    request::{
        FHIRRequest, FHIRResponse, FHIRSearchTypeRequest, HistoryResponse, InvokeResponse,
        SearchRequest, SearchResponse,
    },
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_model::{
    Bundle, BundleEntry, BundleEntryResponse,
    terminology::BundleType,
    types::{FHIRString, FHIRUri, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{SearchEngine, SearchOptions};
use haste_reflect::MetaValue;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::{algo::toposort, visit::EdgeRef};
use std::{collections::HashMap, ptr::NonNull, str::FromStr, sync::Arc};

/// The entry of a request that failed: `error`'s outcome, as the release's
/// resource.
fn error_entry(release: FHIRRelease, error: &OperationOutcomeError) -> BundleEntry {
    BundleEntry {
        response: Some(BundleEntryResponse {
            outcome: Some(Box::new(release.outcome(error.outcome().issue.clone()))),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The entry that holds a response's resource.
fn resource_entry(resource: Resource) -> BundleEntry {
    BundleEntry {
        resource: Some(Box::new(resource)),
        ..Default::default()
    }
}

/// The entry that holds a response's Bundle, as the release's Bundle resource.
fn bundle_entry(release: FHIRRelease, bundle: Bundle) -> BundleEntry {
    match release.bundle(bundle) {
        Some(bundle) => resource_entry(bundle),
        None => error_entry(
            release,
            &OperationOutcomeError::error(
                IssueType::not_supported(),
                format!(
                    "A Bundle cannot be returned in a bundle of FHIR {}.",
                    release.name()
                ),
            ),
        ),
    }
}

fn convert_bundle_entry(
    release: FHIRRelease,
    fhir_response: Result<FHIRResponse, OperationOutcomeError>,
) -> BundleEntry {
    match fhir_response {
        Ok(FHIRResponse::Create(res)) => resource_entry(res.resource),
        Ok(FHIRResponse::Read(res)) => {
            if let Some(resource) = res.resource {
                resource_entry(resource)
            } else {
                error_entry(
                    release,
                    &OperationOutcomeError::error(
                        IssueType::not_found(),
                        "Resource not found".to_string(),
                    ),
                )
            }
        }
        Ok(FHIRResponse::Update(res)) => resource_entry(res.resource),
        Ok(FHIRResponse::VersionRead(res)) => resource_entry(res.resource),
        Ok(FHIRResponse::Delete(_res)) => BundleEntry {
            resource: None,
            ..Default::default()
        },
        Ok(FHIRResponse::History(res)) => match res {
            HistoryResponse::Instance(res) => bundle_entry(release, res.bundle),
            HistoryResponse::Type(res) => bundle_entry(release, res.bundle),
            HistoryResponse::System(res) => bundle_entry(release, res.bundle),
        },

        Ok(FHIRResponse::Search(res)) => match res {
            SearchResponse::Type(res) => bundle_entry(release, res.bundle),
            SearchResponse::System(res) => bundle_entry(release, res.bundle),
        },

        Ok(FHIRResponse::Patch(res)) => resource_entry(res.resource),

        Ok(FHIRResponse::Capabilities(res)) => resource_entry(res.capabilities),

        Ok(FHIRResponse::Invoke(res)) => match res {
            InvokeResponse::Instance(res) => resource_entry(res.resource),
            InvokeResponse::Type(res) => resource_entry(res.resource),
            InvokeResponse::System(res) => resource_entry(res.resource),
        },

        Ok(FHIRResponse::Batch(res)) => bundle_entry(release, res.resource),
        Ok(FHIRResponse::Transaction(res)) => bundle_entry(release, res.resource),
        // An entry queued as an asynchronous job: no resource yet, only the
        // status URL to poll, as the entry's `location`.
        Ok(FHIRResponse::Accepted(res)) => BundleEntry {
            response: Some(BundleEntryResponse {
                status: Box::new(FHIRString::from("202 Accepted".to_string())),
                location: Some(Box::new(FHIRUri::from(res.content_location))),
                ..Default::default()
            }),
            ..Default::default()
        },
        Err(operation_error) => error_entry(release, &operation_error),
    }
}

pub async fn bundle_entry_to_fhir_request<B: Backend>(
    entry: BundleEntry,
    ctx: &Arc<ServerCTX<B>>,
) -> Result<FHIRRequest, OperationOutcomeError> {
    if let Some(request) = entry.request.as_ref() {
        let url = request.url.value.as_deref().unwrap_or_default();

        let (path, query) = url.split_once("?").unwrap_or((url, ""));
        let request_method_string = request.method.as_str();
        let Ok(method) = Method::from_str(request_method_string.unwrap_or_default()) else {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Invalid HTTP Method".to_string(),
            ));
        };

        let http_request = HTTPRequest::new(
            method,
            path.to_string(),
            if let Some(body) = entry.resource {
                fhir_http::HTTPBody::Resource(*body)
            } else {
                fhir_http::HTTPBody::Bytes(axum::body::Bytes::new())
            },
            query,
        );

        fhir_http::http_request_to_fhir_request(http_request, ctx).await
    } else {
        Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Bundle entry missing request".to_string(),
        ))
    }
}

/// Refuses a batch or transaction as the entry of another: it is sent as a
/// request of its own, so what limits one bundle limits one request.
fn refuse_nested_bundle(request: &FHIRRequest) -> Result<(), OperationOutcomeError> {
    match request {
        FHIRRequest::Batch(_) | FHIRRequest::Transaction(_) => Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "A batch or transaction cannot be an entry of another Bundle. Send it as a request \
             of its own."
                .to_string(),
        )),
        _ => Ok(()),
    }
}

pub async fn process_batch_bundle<Client: Backend>(
    fhir_client: &Client,
    ctx: Arc<ServerCTX<Client>>,
    request_bundle_entries: Vec<BundleEntry>,
) -> Result<Bundle, OperationOutcomeError> {
    let mut bundle_response_entries = Vec::with_capacity(request_bundle_entries.len());
    for e in request_bundle_entries.into_iter() {
        let fhir_request = bundle_entry_to_fhir_request(e, &ctx).await?;
        refuse_nested_bundle(&fhir_request)?;

        let fhir_response = fhir_client.request(ctx.clone(), fhir_request).await;
        bundle_response_entries.push(convert_bundle_entry(
            ctx.fhir_version.release(),
            fhir_response,
        ));
    }

    Ok(Bundle {
        type_: BundleType::batch_response(),
        entry: Some(bundle_response_entries),
        ..Default::default()
    })
}

fn get_resource_from_response(response: &FHIRResponse) -> Option<&Resource> {
    match response {
        FHIRResponse::Create(res) => Some(&res.resource),
        FHIRResponse::Read(res) => res.resource.as_ref(),
        FHIRResponse::Update(res) => Some(&res.resource),
        FHIRResponse::VersionRead(res) => Some(&res.resource),
        FHIRResponse::Patch(res) => Some(&res.resource),
        _ => None,
    }
}

/// Calls `found` with every [`Reference`] `value` holds, one held inside another
/// before the one that holds it.
///
/// Each is borrowed once, after everything it holds, and the elements of a
/// repeating value one at a time. A [`ReferenceHandle`] made in `found` is then
/// the last the walk has to do with its reference.
fn for_each_reference(value: &mut dyn MetaValue, found: &mut dyn FnMut(&mut Reference)) {
    if value.is_many() {
        // `retain` hands over each element in turn; all are kept.
        value.retain(&mut |element| {
            for_each_reference(element, found);
            true
        });
        return;
    }

    let fields = value.fields();
    // A primitive, or a field without a value: nothing to look in, and no
    // reference itself.
    if fields.is_empty() {
        return;
    }
    for field in fields {
        if let Some(held) = value.get_field_mut(field) {
            for_each_reference(held, found);
        }
    }
    if let Some(reference) = value.as_any_mut().downcast_mut::<Reference>() {
        found(reference);
    }
}

/// The resource type a conditional reference (`Practitioner?identifier=...`)
/// searches, or `None` when `reference` is not one. Per
/// [https://hl7.org/fhir/R4/http.html#trules] it is relative to the server's
/// base and starts with a resource type, one of `release`.
fn conditional_reference_type(release: FHIRRelease, reference: &str) -> Option<AnyResourceType> {
    let (resource_type, _) = reference.split_once('?')?;
    AnyResourceType::parse(release, resource_type).ok()
}

/// The search a conditional reference describes.
///
/// # Errors
///
/// Invalid when `reference` is not a conditional reference, or its query does
/// not parse or holds anything but filtering parameters (none of `_count`,
/// `_sort` and the like apply), or none at all.
fn conditional_reference_search(
    release: FHIRRelease,
    reference: &str,
) -> Result<FHIRSearchTypeRequest, OperationOutcomeError> {
    let invalid = |reason: &str| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            format!("Conditional reference '{reference}' {reason}."),
        )
    };
    let (Some(resource_type), Some((_, query))) = (
        conditional_reference_type(release, reference),
        reference.split_once('?'),
    ) else {
        return Err(invalid("is not a resource type followed by a search"));
    };
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    let parameters = ParsedParameters::try_from(pairs.as_slice())
        .map_err(|_| invalid("has a query that does not parse"))?;
    if parameters.parameters().is_empty() {
        return Err(invalid("has no search parameters"));
    }
    if parameters
        .parameters()
        .iter()
        .any(|parameter| matches!(parameter, ParsedParameter::Result(_)))
    {
        return Err(invalid("may only use filtering parameters"));
    }

    Ok(FHIRSearchTypeRequest {
        resource_type,
        parameters,
    })
}

/// A [`Reference`] in a bundle entry of a [`SortedTransaction`], kept so that it
/// can be pointed at a resource once that resource is known: the one another
/// entry creates, or the one a conditional reference matches.
///
/// It is a pointer and not a borrow because the transaction that owns the
/// entries keeps the handles into them as well. It is made from the one mutable
/// borrow [`for_each_reference`] takes of its reference, and is used once.
struct ReferenceHandle {
    /// The node of the entry the reference is in.
    holder: NodeIndex,
    reference: NonNull<Reference>,
}

// SAFETY: a handle stands for the `&mut Reference` it was made from, kept for
// later, and that borrow is `Send` because `Reference` is.
unsafe impl Send for ReferenceHandle {}

impl ReferenceHandle {
    fn of(holder: NodeIndex, reference: &mut Reference) -> Self {
        Self {
            holder,
            reference: NonNull::from(reference),
        }
    }
}

/// Every conditional reference in a bundle, by its search URI, so each
/// distinct one is looked up once however many entries use it.
type ConditionalReferences = HashMap<String, Vec<ReferenceHandle>>;

/// A transaction's entries in the order to process them, with the references
/// among them that are still to be pointed at a resource.
///
/// The handles on those references point into the entries. An entry stays in
/// its node, as it was sorted, until [`process_transaction_bundle`] takes it
/// out, and no node is filled again. Until then the entry is changed only
/// through its handles, each of which replaces one reference's string.
pub struct SortedTransaction {
    /// Node `i` holds the request's `i`th entry until it is processed. An edge
    /// runs from an entry to one that references it by `fullUrl`, and carries
    /// the handle on that reference until it is used.
    graph: DiGraph<Option<BundleEntry>, Option<ReferenceHandle>>,
    /// The nodes, each after every node its entry references.
    order: Vec<NodeIndex>,
    /// The conditional references (`Type?search`) among the entries, until
    /// they are resolved.
    conditional_references: ConditionalReferences,
}

impl SortedTransaction {
    /// Takes the handles on the references to the entry at `index`.
    fn take_references_to(&mut self, index: NodeIndex) -> Vec<ReferenceHandle> {
        let edges = self
            .graph
            .edges(index)
            .map(|edge| edge.id())
            .collect::<Vec<_>>();
        edges
            .into_iter()
            // Taken from its edge, which stays: removing an edge moves others.
            .filter_map(|edge| self.graph.edge_weight_mut(edge)?.take())
            .collect()
    }

    /// Points each of `references`, handles this transaction held, at `literal`
    /// (`Type/id`). Only the string is replaced: the element keeps its id and
    /// extensions, so pointing one reference frees nothing another handle
    /// points into.
    ///
    /// # Errors
    ///
    /// The entry a reference is in has already been taken out to be processed.
    fn point_at(
        &mut self,
        references: Vec<ReferenceHandle>,
        literal: &str,
    ) -> Result<(), OperationOutcomeError> {
        for handle in references {
            if !matches!(self.graph.node_weight(handle.holder), Some(Some(_))) {
                return Err(OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "Failed to update reference - the entry that holds it was already processed."
                        .to_string(),
                ));
            }
            // SAFETY: `sort_entries` made the handle on a reference in the entry
            // at `handle.holder` of this graph, and handles stay with their
            // transaction. That entry is still in its node (checked above), so
            // it is the entry the handle was made on, changed since only by
            // other handles replacing a string: the reference is where it was,
            // boxed or in a `Vec` inside the entry. `&mut self` keeps everything
            // else from the entries, each reference has one handle, and this
            // one is used up here.
            let reference = unsafe { &mut *handle.reference.as_ptr() };
            if let Some(value) = reference.reference.as_mut() {
                value.value = Some(literal.to_string());
            }
        }
        Ok(())
    }
}

/// Puts `responses` in the order of the request. `responses[k]` answers the
/// entry at node `order[k]`, and node `i` held the request's `i`th entry.
///
/// Each swap puts one response where it belongs, and responses already in
/// place, all of them when the entries were processed as they came, are not
/// moved.
///
/// # Errors
///
/// `order` does not name each response's place once.
fn into_request_order(
    responses: &mut [BundleEntry],
    mut order: Vec<NodeIndex>,
) -> Result<(), OperationOutcomeError> {
    let out_of_order = || {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            "Failed to order the transaction's response entries".to_string(),
        )
    };
    if responses.len() != order.len() {
        return Err(out_of_order());
    }
    for at in 0..order.len() {
        loop {
            let to = order[at].index();
            if to == at {
                break;
            }
            // A place that is out of range, or already has its response, is
            // named twice.
            if order.get(to).is_none_or(|placed| placed.index() == to) {
                return Err(out_of_order());
            }
            responses.swap(at, to);
            order.swap(at, to);
        }
    }
    Ok(())
}

/// A search the engine could not build, naming a parameter the type does not
/// define ([`IssueType::not_found`]) or a modifier it does not support
/// ([`IssueType::not_supported`]), makes the conditional reference invalid:
/// the transaction is refused as a bad request, not as not found or not
/// implemented. Any other failure is the server's and passes through.
fn invalid_search(search_uri: &str, error: OperationOutcomeError) -> OperationOutcomeError {
    let issues = &error.outcome().issue;
    if !issues.iter().any(|issue| {
        issue.code == IssueType::not_found() || issue.code == IssueType::not_supported()
    }) {
        return error;
    }

    let reason = issues
        .iter()
        .filter_map(|issue| issue.diagnostics.as_ref()?.value.clone())
        .collect::<Vec<_>>()
        .join(" ");
    OperationOutcomeError::error(
        IssueType::invalid(),
        format!("Conditional reference '{search_uri}' is not a valid search: {reason}"),
    )
    .with_source(error)
}

/// Past `fhir.max_conditional_references`: well formed but past a server limit,
/// so 422 like other limit refusals.
fn too_many_conditional_references(count: usize, limit: usize) -> OperationOutcomeError {
    let error = OperationOutcomeError::error(
        IssueType::too_costly(),
        format!(
            "This transaction has {count} distinct conditional references, more than the \
             {limit} one transaction may resolve. Split it into smaller transactions."
        ),
    );
    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// Looks up each conditional reference among `sorted_transaction`'s entries and
/// points the references that share it at the one resource it matches.
async fn resolve_conditional_references<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    sorted_transaction: &mut SortedTransaction,
) -> Result<(), OperationOutcomeError> {
    let conditional_references = std::mem::take(&mut sorted_transaction.conditional_references);
    if conditional_references.is_empty() {
        return Ok(());
    }
    let limit = state.config.fhir.max_conditional_references;
    if conditional_references.len() > limit {
        return Err(too_many_conditional_references(
            conditional_references.len(),
            limit,
        ));
    }
    // 0 would stall `buffer_unordered`; floor at 1.
    let concurrency = state.config.fhir.conditional_reference_concurrency.max(1);

    let policy = RequestPolicy::of_caller(state, ctx).await?;
    let lookups = conditional_references
        .into_iter()
        .map(|(search_uri, references)| {
            conditional_reference_match(state, ctx, policy.as_ref(), search_uri, references)
        })
        .collect::<Vec<_>>();

    // The searches run together; the references are pointed here, one search's
    // at a time, as each finishes.
    stream::iter(lookups)
        .buffer_unordered(concurrency)
        .try_for_each(|(references, literal)| {
            future::ready(sorted_transaction.point_at(references, &literal))
        })
        .await
}

/// Runs one conditional reference's search: the single resource it matches, as
/// `Type/id`, with the `references` that share its URI, to be pointed at it.
/// Named (not an inline `async` block) so the lookups have a concrete future
/// type `buffer_unordered` can hold.
async fn conditional_reference_match<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    policy: Option<&RequestPolicy<B>>,
    search_uri: String,
    references: Vec<ReferenceHandle>,
) -> Result<(Vec<ReferenceHandle>, String), OperationOutcomeError> {
    let search = conditional_reference_search(ctx.fhir_version.release(), &search_uri)?;
    let filters =
        scope_check::search_filters(ctx.fhir_version.release(), &ctx.user.claims, &search)?;
    let search = SearchRequest::Type(search);
    // Held to the member's policies as their own search is, rows and the
    // types its parameters read through included, so a reference cannot
    // resolve to a resource they could not find.
    let (access_filters, read_through) = match policy {
        Some(policy) => {
            let access_filters = policy.check_search(&search).await?;
            let (resource_type, parameters) = match &search {
                SearchRequest::Type(search) => (Some(&search.resource_type), &search.parameters),
                SearchRequest::System(search) => (None, &search.parameters),
            };
            // The engine resolves a chain here before the search does, so one
            // it cannot build is refused as the search's would be.
            let read_through = policy
                .check_read_through(state, ctx, resource_type, parameters)
                .await
                .map_err(|error| invalid_search(&search_uri, error))?;
            (access_filters, read_through)
        }
        None => Default::default(),
    };

    let found = state
        .search
        .search(
            &ctx.fhir_version,
            &ctx.tenant,
            &ctx.project,
            &search,
            Some(SearchOptions {
                // Two tell one match from several.
                count_limit: Some(2),
                filters,
                access_filters,
                read_through,
            }),
        )
        .await
        .map_err(|error| invalid_search(&search_uri, error))?;

    let mut entries = found.entries.into_iter();
    match (entries.next(), entries.next()) {
        (Some(entry), None) => {
            let literal = format!("{}/{}", entry.resource_type.as_ref(), entry.id.as_ref());
            Ok((references, literal))
        }
        (None, _) => Err(OperationOutcomeError::error(
            IssueType::invalid(),
            format!("Conditional reference '{search_uri}' matched no resources."),
        )),
        (Some(_), Some(_)) => Err(OperationOutcomeError::error(
            IssueType::conflict(),
            format!("Conditional reference '{search_uri}' matched multiple resources."),
        )),
    }
}

/// Prepares a transaction bundle before its transaction opens, to keep that
/// short: orders the entries so each comes after those it references by
/// `fullUrl`, and points its conditional references (`Type?search`) at the
/// resources they match.
pub async fn build_sorted_transaction_graph<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    request_bundle_entries: Vec<BundleEntry>,
) -> Result<SortedTransaction, OperationOutcomeError> {
    let mut sorted_transaction = sort_entries(ctx.fhir_version.release(), request_bundle_entries)?;
    resolve_conditional_references(state, ctx, &mut sorted_transaction).await?;

    Ok(sorted_transaction)
}

/// The entries in dependency order, with the references among them to point at
/// a resource: those to another entry, and the conditional ones, each a search
/// of a resource type of `release`.
fn sort_entries(
    release: FHIRRelease,
    request_bundle_entries: Vec<BundleEntry>,
) -> Result<SortedTransaction, OperationOutcomeError> {
    let mut graph = DiGraph::<Option<BundleEntry>, Option<ReferenceHandle>>::new();
    // Used for index lookup when mutating.
    let mut indices_map = std::collections::HashMap::<String, NodeIndex>::new();

    // Instantiate the nodes, in the request's order: node `i` is its `i`th entry.
    // See [https://hl7.org/fhir/R4/bundle.html#references] for handling of refernces in bundle.
    // References to other entries (by fullUrl) become edges. Conditional references
    // (`Type?search`) are collected to be resolved against the server.
    for entry in request_bundle_entries {
        let full_url = entry.fullUrl.as_ref().and_then(|fu| fu.value.clone());
        let node_index = graph.add_node(Some(entry));
        if let Some(full_url) = full_url {
            indices_map.insert(full_url, node_index);
        }
    }

    let mut edges = vec![];
    let mut conditional_references = ConditionalReferences::new();
    for cur_index in graph.node_indices() {
        let Some(entry) = &mut graph[cur_index] else {
            continue;
        };
        // Each reference is either an edge or conditional, never both, so it
        // gets one handle at most. Reading its string comes before the handle
        // is made: the handle is the last use of the borrow.
        for_each_reference(entry, &mut |reference| {
            let Some(reference_string) =
                reference.reference.as_ref().and_then(|r| r.value.as_ref())
            else {
                return;
            };
            if let Some(reference_index) = indices_map.get(reference_string.as_str()) {
                edges.push((
                    *reference_index,
                    cur_index,
                    ReferenceHandle::of(cur_index, reference),
                ));
            } else if conditional_reference_type(release, reference_string).is_some() {
                conditional_references
                    .entry(reference_string.clone())
                    .or_default()
                    .push(ReferenceHandle::of(cur_index, reference));
            }
        });
    }

    for (referenced, referencing, reference) in edges {
        graph.add_edge(referenced, referencing, Some(reference));
    }

    let order = toposort(&graph, None).map_err(|e| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            format!(
                "Cyclic dependency detected in transaction bundle at node {:?}",
                e.node_id()
            ),
        )
    })?;

    Ok(SortedTransaction {
        graph,
        order,
        conditional_references,
    })
}

/// Process a transaction bundle, ensuring that references between entries are resolved correctly.
/// Sorts transactions using topological sort to ensure that dependencies are processed first.
pub async fn process_transaction_bundle<Client: Backend>(
    fhir_client: &Client,
    ctx: Arc<ServerCTX<Client>>,
    mut sorted_transaction: SortedTransaction,
) -> Result<Bundle, OperationOutcomeError> {
    let order = std::mem::take(&mut sorted_transaction.order);
    // One response per entry, in the order the entries are processed. The vector
    // owns each as soon as it is made, and they are put in the request's order
    // at the end.
    let mut response_entries = Vec::with_capacity(order.len());

    for &index in &order {
        let references = sorted_transaction.take_references_to(index);

        let entry = sorted_transaction.graph[index].take().ok_or_else(|| {
            OperationOutcomeError::fatal(
                IssueType::exception(),
                "Failed to get node from graph".to_string(),
            )
        })?;

        let fhir_request = bundle_entry_to_fhir_request(entry, &ctx).await?;
        refuse_nested_bundle(&fhir_request)?;
        let resource_type = request_to_resource_type(&fhir_request).copied();

        let fhir_response = fhir_client.request(ctx.clone(), fhir_request).await?;
        let resource = get_resource_from_response(&fhir_response);

        if !references.is_empty() {
            if let Some(resource_type) = resource_type
                && let Some(resource) = resource
                && let Some(id) = resource
                    .get_field("id")
                    .and_then(|mv| mv.as_any().downcast_ref::<String>())
            {
                let literal = format!("{}/{}", resource_type.as_ref(), id);
                sorted_transaction.point_at(references, &literal)?;
            } else {
                return Err(OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "Failed to update reference - response did not return valid resource with an id."
                        .to_string(),
                ));
            }
        }

        response_entries.push(convert_bundle_entry(
            ctx.fhir_version.release(),
            Ok(fhir_response),
        ));
    }

    into_request_order(&mut response_entries, order)?;

    Ok(Bundle {
        type_: BundleType::transaction_response(),
        entry: Some(response_entries),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::request::{FHIRBatchRequest, FHIRTransactionRequest};
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::{
        r4::generated::resources::Patient,
        shared::generated::resources::PatientContact,
        types::{Extension, ExtensionValueTypeChoice, FHIRString},
    };

    /// The `reference` strings of the references in `entry`, as they are found.
    fn references_in(entry: &mut BundleEntry) -> Vec<String> {
        let mut found = Vec::new();
        for_each_reference(entry, &mut |reference| {
            found.extend(reference.reference.as_ref().and_then(|s| s.value.clone()));
        });
        found
    }

    #[test]
    fn for_each_reference_finds_direct_and_nested_references() {
        let mut entry = BundleEntry {
            resource: Some(Box::new(Resource::from(r4::Resource::Patient(Patient {
                generalPractitioner: Some(vec![Reference {
                    reference: Some(Box::new(FHIRString {
                        value: Some("Practitioner/123".to_string()),
                        ..Default::default()
                    })),
                    ..Default::default()
                }]),
                contact: Some(vec![PatientContact {
                    organization: Some(Box::new(Reference {
                        reference: Some(Box::new(FHIRString {
                            value: Some("Organization/456".to_string()),
                            ..Default::default()
                        })),
                        ..Default::default()
                    })),
                    ..Default::default()
                }]),
                ..Default::default()
            })))),
            ..Default::default()
        };

        let mut found = references_in(&mut entry);
        found.sort();

        assert_eq!(found, vec!["Organization/456", "Practitioner/123"]);
    }

    fn reference(value: &str) -> Reference {
        Reference {
            reference: Some(Box::new(FHIRString {
                value: Some(value.to_string()),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    /// A reference to `outer` whose string element carries an extension holding a
    /// reference to `nested`.
    fn reference_holding(outer: &str, nested: &str) -> Reference {
        Reference {
            reference: Some(Box::new(FHIRString {
                value: Some(outer.to_string()),
                extension: Some(vec![Extension {
                    url: "http://example.com/also".to_string(),
                    value: Some(ExtensionValueTypeChoice::Reference(Box::new(reference(
                        nested,
                    )))),
                    ..Default::default()
                }]),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    /// An entry for a Patient managed by `organization`.
    fn managed_patient_entry(organization: Reference) -> BundleEntry {
        BundleEntry {
            resource: Some(Box::new(Resource::from(r4::Resource::Patient(Patient {
                managingOrganization: Some(Box::new(organization)),
                ..Default::default()
            })))),
            ..Default::default()
        }
    }

    /// The Patient's managing organization: the reference's string, and that of
    /// the reference its string element holds in an extension, if it still
    /// holds one.
    fn managing_organization(entry: &BundleEntry) -> (Option<String>, Option<String>) {
        let Some(r4::Resource::Patient(patient)) =
            entry.resource.as_deref().and_then(Resource::as_r4)
        else {
            panic!("the entry holds a Patient");
        };
        let element = patient
            .managingOrganization
            .as_ref()
            .and_then(|organization| organization.reference.as_ref())
            .expect("the Patient has a managing organization");
        let nested = element.extension.iter().flatten().find_map(|extension| {
            match extension.value.as_ref()? {
                ExtensionValueTypeChoice::Reference(nested) => {
                    nested.reference.as_ref()?.value.clone()
                }
                _ => None,
            }
        });
        (element.value.clone(), nested)
    }

    #[test]
    fn for_each_reference_finds_a_reference_inside_another_first() {
        let mut entry = managed_patient_entry(reference_holding("urn:uuid:b", "urn:uuid:a"));

        // The one held in an extension is a choice value, and comes before
        // the reference that holds it.
        assert_eq!(references_in(&mut entry), vec!["urn:uuid:a", "urn:uuid:b"]);
    }

    #[test]
    fn pointing_a_reference_keeps_the_reference_its_string_holds() {
        let entries = vec![
            patient_entry(Some("urn:uuid:a"), &[]),
            patient_entry(Some("urn:uuid:b"), &[]),
            managed_patient_entry(reference_holding("urn:uuid:b", "urn:uuid:a")),
        ];
        let holder = NodeIndex::new(2);

        let mut sorted = sort_entries(FHIRRelease::R4, entries).unwrap();
        assert_eq!(sorted.graph.edge_count(), 2);
        // `b` is processed first, so the outer reference is pointed while the
        // handle on the one it holds is still waiting for `a`.
        assert_eq!(
            sorted.order,
            vec![NodeIndex::new(1), NodeIndex::new(0), holder]
        );

        let to_b = sorted.take_references_to(NodeIndex::new(1));
        assert_eq!(to_b.len(), 1);
        sorted.point_at(to_b, "Patient/b-id").unwrap();
        assert_eq!(
            managing_organization(sorted.graph[holder].as_ref().unwrap()),
            (
                Some("Patient/b-id".to_string()),
                Some("urn:uuid:a".to_string())
            )
        );

        let to_a = sorted.take_references_to(NodeIndex::new(0));
        assert_eq!(to_a.len(), 1);
        sorted.point_at(to_a, "Patient/a-id").unwrap();
        assert_eq!(
            managing_organization(sorted.graph[holder].as_ref().unwrap()),
            (
                Some("Patient/b-id".to_string()),
                Some("Patient/a-id".to_string())
            )
        );
        // Each handle is taken once.
        assert!(sorted.take_references_to(NodeIndex::new(0)).is_empty());
    }

    #[test]
    fn a_reference_is_not_pointed_once_its_entry_has_been_taken() {
        let entries = vec![
            patient_entry(Some("urn:uuid:a"), &[]),
            patient_entry(None, &["urn:uuid:a"]),
        ];
        let mut sorted = sort_entries(FHIRRelease::R4, entries).unwrap();
        let to_a = sorted.take_references_to(NodeIndex::new(0));
        assert_eq!(to_a.len(), 1);

        // The entry that holds the reference leaves the graph first.
        let taken = sorted.graph[NodeIndex::new(1)].take().unwrap();

        let refused = sorted.point_at(to_a, "Patient/a-id").unwrap_err();
        assert_eq!(refused.http_status(), 500);
        assert_eq!(general_practitioners(&taken), vec!["urn:uuid:a"]);
    }

    /// A response entry that says which request entry it answers.
    fn response(answers: usize) -> BundleEntry {
        BundleEntry {
            id: Some(answers.to_string()),
            ..Default::default()
        }
    }

    /// `order` as nodes, and the responses in the order those nodes were processed.
    fn processed(order: &[usize]) -> (Vec<BundleEntry>, Vec<NodeIndex>) {
        (
            order.iter().copied().map(response).collect(),
            order.iter().copied().map(NodeIndex::new).collect(),
        )
    }

    fn answered(responses: &[BundleEntry]) -> Vec<&str> {
        responses
            .iter()
            .filter_map(|entry| entry.id.as_deref())
            .collect()
    }

    #[test]
    fn a_batch_or_transaction_is_refused_as_an_entry() {
        let nested = [
            FHIRRequest::Batch(FHIRBatchRequest {
                resource: Bundle::default(),
            }),
            FHIRRequest::Transaction(FHIRTransactionRequest {
                resource: Bundle::default(),
            }),
        ];
        for request in &nested {
            let error = refuse_nested_bundle(request).unwrap_err();
            assert_eq!(error.http_status(), 400);
        }

        assert!(refuse_nested_bundle(&FHIRRequest::Capabilities).is_ok());
    }

    #[test]
    fn responses_are_put_in_the_order_of_the_request() {
        for order in [
            vec![],
            vec![0],
            vec![0, 1, 2, 3],
            vec![3, 2, 1, 0],
            vec![2, 0, 1],
            vec![1, 3, 0, 4, 2],
        ] {
            let (mut responses, nodes) = processed(&order);
            into_request_order(&mut responses, nodes).unwrap();
            let expected = (0..order.len()).map(|i| i.to_string()).collect::<Vec<_>>();
            assert_eq!(answered(&responses), expected, "{order:?}");
        }
    }

    #[test]
    fn an_order_that_is_not_one_place_per_response_is_refused() {
        // A place named twice, a place past the end, and a response too few.
        for order in [vec![1, 1], vec![0, 2, 2], vec![0, 5, 1]] {
            let (mut responses, nodes) = processed(&order);
            assert!(
                into_request_order(&mut responses, nodes).is_err(),
                "{order:?}"
            );
        }
        let (mut responses, nodes) = processed(&[1, 0]);
        responses.pop();
        assert!(into_request_order(&mut responses, nodes).is_err());
    }

    fn patient_entry(full_url: Option<&str>, practitioners: &[&str]) -> BundleEntry {
        BundleEntry {
            fullUrl: full_url.map(|url| Box::new(FHIRUri::from(url.to_string()))),
            resource: Some(Box::new(Resource::from(r4::Resource::Patient(Patient {
                generalPractitioner: Some(practitioners.iter().map(|p| reference(p)).collect()),
                ..Default::default()
            })))),
            ..Default::default()
        }
    }

    fn general_practitioners(entry: &BundleEntry) -> Vec<String> {
        match entry.resource.as_deref().and_then(Resource::as_r4) {
            Some(r4::Resource::Patient(patient)) => patient
                .generalPractitioner
                .iter()
                .flatten()
                .filter_map(|r| r.reference.as_ref().and_then(|s| s.value.clone()))
                .collect(),
            _ => vec![],
        }
    }

    #[test]
    fn conditional_reference_type_needs_a_resource_type_before_the_query() {
        assert_eq!(
            conditional_reference_type(
                FHIRRelease::R4,
                "Practitioner?identifier=http://hl7.org/fhir/sid/us-npi|1"
            ),
            Some(AnyResourceType::Practitioner)
        );
        assert_eq!(
            conditional_reference_type(FHIRRelease::R4, "Practitioner/123"),
            None
        );
        assert_eq!(
            conditional_reference_type(FHIRRelease::R4, "Practitioner/123?x=y"),
            None
        );
        assert_eq!(
            conditional_reference_type(FHIRRelease::R4, "NotAType?identifier=1"),
            None
        );
        assert_eq!(
            conditional_reference_type(
                FHIRRelease::R4,
                "https://example.com/fhir/Practitioner?identifier=1"
            ),
            None
        );
    }

    /// R5 added `DeviceAssociation`, which no reference in an R4 project searches.
    #[test]
    fn a_conditional_reference_searches_a_resource_type_of_the_release() {
        let reference = "DeviceAssociation?identifier=1";
        assert_eq!(conditional_reference_type(FHIRRelease::R4, reference), None);
        assert_eq!(
            conditional_reference_type(FHIRRelease::R5, reference),
            Some(AnyResourceType::DeviceAssociation)
        );
        assert!(conditional_reference_search(FHIRRelease::R4, reference).is_err());
        assert!(conditional_reference_search(FHIRRelease::R5, reference).is_ok());
    }

    #[test]
    fn conditional_reference_search_parses_the_filter() {
        let search = conditional_reference_search(
            FHIRRelease::R4,
            "Organization?identifier=https://github.com/synthetichealth/synthea|be96eec8",
        )
        .unwrap();

        assert_eq!(search.resource_type, AnyResourceType::Organization);
        let parameters = search.parameters.parameters();
        assert_eq!(parameters.len(), 1);
        let ParsedParameter::Resource(parameter) = &parameters[0] else {
            panic!("expected a filtering parameter");
        };
        assert_eq!(parameter.name, "identifier");
        assert_eq!(
            parameter.value,
            vec!["https://github.com/synthetichealth/synthea|be96eec8".to_string()]
        );
    }

    #[test]
    fn conditional_reference_search_rejects_result_parameters_and_empty_queries() {
        assert!(
            conditional_reference_search(FHIRRelease::R4, "Practitioner?identifier=1&_count=1")
                .is_err()
        );
        assert!(conditional_reference_search(FHIRRelease::R4, "Practitioner?").is_err());
        assert!(conditional_reference_search(FHIRRelease::R4, "Practitioner/123").is_err());
    }

    #[test]
    fn conditional_references_are_collected_once_and_pointed_at_the_match() {
        let npi = "Practitioner?identifier=http://hl7.org/fhir/sid/us-npi|9999999499";
        let entries = vec![
            patient_entry(None, &[npi, "Practitioner/existing"]),
            patient_entry(None, &[npi]),
        ];

        let mut sorted = sort_entries(FHIRRelease::R4, entries).unwrap();
        assert_eq!(
            sorted.conditional_references.keys().collect::<Vec<_>>(),
            vec![&npi.to_string()]
        );
        assert_eq!(sorted.conditional_references[npi].len(), 2);

        let references = sorted.conditional_references.remove(npi).unwrap();
        sorted.point_at(references, "Practitioner/abc").unwrap();

        let mut found = sorted
            .graph
            .node_weights()
            .flatten()
            .map(general_practitioners)
            .collect::<Vec<_>>();
        found.sort();
        assert_eq!(
            found,
            vec![
                vec!["Practitioner/abc".to_string()],
                vec![
                    "Practitioner/abc".to_string(),
                    "Practitioner/existing".to_string()
                ],
            ]
        );
    }

    #[test]
    fn a_search_the_engine_cannot_build_makes_the_reference_invalid() {
        let unknown_parameter = OperationOutcomeError::error(
            IssueType::not_found(),
            "Search parameter with name 'not-a-parameter' not found.".to_string(),
        );
        let invalid = invalid_search("Practitioner?not-a-parameter=1", unknown_parameter);
        assert_eq!(invalid.http_status(), 400);
        assert!(
            invalid.to_string().contains(
                "Conditional reference 'Practitioner?not-a-parameter=1' is not a valid search: \
                 Search parameter with name 'not-a-parameter' not found."
            ),
            "{invalid}"
        );

        let unsupported_modifier = OperationOutcomeError::error(
            IssueType::not_supported(),
            "Unsupported modifier parameter: 'above'".to_string(),
        );
        assert_eq!(
            invalid_search("Practitioner?identifier:above=1", unsupported_modifier).http_status(),
            400
        );

        let server_failure =
            OperationOutcomeError::fatal(IssueType::exception(), "Database error".to_string());
        assert_eq!(
            invalid_search("Practitioner?identifier=1", server_failure).http_status(),
            500
        );

        // What the caller's policies refuse stays forbidden.
        let refused = OperationOutcomeError::error(
            IssueType::forbidden(),
            "The caller's access policies do not grant the search.".to_string(),
        );
        assert_eq!(
            invalid_search("Observation?subject:Patient.name=a", refused).http_status(),
            403
        );
    }

    #[test]
    fn too_many_conditional_references_is_refused_as_too_costly() {
        let error = too_many_conditional_references(101, 100);

        // Well formed but past the server's limits: 422, not 400.
        assert_eq!(error.http_status(), 422);
        let diagnostics = error.outcome().issue[0]
            .diagnostics
            .as_ref()
            .and_then(|d| d.value.clone())
            .expect("the refusal has diagnostics");
        // Both the actual count and the configured limit are named.
        assert!(diagnostics.contains("101"), "{diagnostics}");
        assert!(diagnostics.contains("100"), "{diagnostics}");
    }

    #[test]
    fn full_url_references_are_edges_not_conditional() {
        let entries = vec![
            patient_entry(Some("urn:uuid:1"), &[]),
            patient_entry(None, &["urn:uuid:1"]),
        ];

        let sorted = sort_entries(FHIRRelease::R4, entries).unwrap();

        assert!(sorted.conditional_references.is_empty());
        assert_eq!(sorted.graph.edge_count(), 1);
    }

    #[test]
    fn for_each_reference_finds_nothing_when_no_references_present() {
        let mut entry = BundleEntry {
            resource: Some(Box::new(r4::Resource::Patient(Patient::default()).into())),
            ..Default::default()
        };

        assert!(references_in(&mut entry).is_empty());
    }
}
