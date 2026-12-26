use crate::{
    AnyOf, IndexFailure, IndexOutcome, IndexResource, ParameterLevel, ResolvedParameter,
    SearchEngine, SearchOptions, SearchParameterResolve, SearchReturn, expression_branches,
    extraction,
    indexing_conversion::{self, DynamicParameterEntry, InsertableIndex},
    memory::SearchParametersIndex,
    project_parameters::{indexed_with, is_parameter},
};
use bytes::{Bytes, BytesMut};
use elasticsearch::{
    BulkOperation, BulkParts, Elasticsearch,
    auth::Credentials,
    cert::{Certificate, CertificateValidation},
    http::{
        Url,
        request::Body,
        transport::{BuildError, SingleNodeConnectionPool, TransportBuilder},
    },
    params::{Refresh, VersionType},
};
use haste_fhir_client::request::SearchRequest;
use haste_fhir_model::terminology::{BoundCode, SearchParamType};
use haste_fhir_model::{
    AnyResourceType, FHIRRelease, PerRelease, Resource, terminology::IssueType,
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path, sync::Arc};

mod migration;
mod search;
pub mod search_parameter_resolver;

#[derive(Deserialize, Debug)]
struct SearchEntryPrivate {
    pub id: Vec<ResourceId>,
    pub resource_type: Vec<AnyResourceType>,
    pub version_id: Vec<VersionId>,
    pub project: Vec<ProjectId>,
}

static DYNAMIC_PARAMETER_INDEX_FIELD: &str = "dynamic_parameters";

/// Elasticsearch treats a literal `.` in a mapped field name as an object
/// path separator: e.g. mapping the field
/// `http://hl7.org/fhir/SearchParameter/Patient-name` silently produces
/// nested objects (`http://hl7` -> `org/fhir/SearchParameter/Patient-name`),
/// even though `/` is left alone. Search parameter canonical URLs almost
/// always contain a dotted domain, so every active (top-level) search
/// parameter needs its dots stripped to stay a genuinely flat field
/// consistently in the index mapping, in the documents written to it, and in
/// queries built against it.
fn flatten_parameter_field_name(url: &str) -> String {
    url.replace('.', "_")
}

#[derive(OperationOutcomeError, Debug)]
pub enum SearchError {
    #[fatal(
        code = "exception",
        diagnostic = "Failed to evaluate fhirpath expression."
    )]
    FHIRPathError(#[from] haste_fhirpath::FHIRPathError),
    #[fatal(
        code = "exception",
        diagnostic = "Search does not support the fhir method: '{arg0:?}'"
    )]
    UnsupportedFHIRMethod(FHIRMethod),
    #[fatal(
        code = "exception",
        diagnostic = "Failed to index resources server responded with status code: '{arg0}'"
    )]
    Fatal(u16),
    #[fatal(
        code = "exception",
        diagnostic = "Elasticsearch server failed to index: '{arg0}'"
    )]
    ElasticsearchError(#[from] elasticsearch::Error),
    #[fatal(
        code = "exception",
        diagnostic = "Elasticsearch server responded with an error: '{arg0}'"
    )]
    ElasticSearchResponseError(u16),
    #[fatal(code = "transient", diagnostic = "Elasticsearch is not reachable.")]
    NotConnected,
}

#[derive(OperationOutcomeError, Debug)]
pub enum SearchConfigError {
    #[fatal(code = "exception", diagnostic = "Failed to parse URL: '{arg0}'.")]
    UrlParseError(String),
    #[fatal(
        code = "exception",
        diagnostic = "Elasticsearch client creation failed."
    )]
    ElasticSearchConfigError(#[from] BuildError),
    #[fatal(
        code = "exception",
        diagnostic = "No CA certificate could be read from the PEM file '{arg0}'."
    )]
    CaCertificate(String),
    #[fatal(
        code = "exception",
        diagnostic = "Unsupported FHIR version for index: '{arg0}'"
    )]
    UnsupportedIndex(SupportedFHIRVersions),
}

/// When a bulk request that indexes resources answers, under the names
/// Elasticsearch's own clients give the values of its `refresh` parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefreshPolicy {
    /// As soon as the documents are written (`refresh=false`). A search
    /// finds them after the index's next refresh, which comes once every
    /// `refresh_interval`.
    #[default]
    None,
    /// Once that refresh has made them searchable (`refresh=wait_for`). The
    /// request waits for the refresh and does not bring it forward, so a
    /// lane writes once an interval.
    WaitUntil,
    /// After a refresh made for the request (`refresh=true`): searchable at
    /// once, and a new segment for every request.
    Immediate,
}

/// How an engine keeps its index and writes to it.
#[derive(Debug, Clone, Default)]
pub struct IndexSettings {
    /// Whether `migrate` is allowed to rebuild the index (briefly making it
    /// unavailable) to drop columns for search parameters that no longer
    /// exist. When `false`, `migrate` only logs which parameters would be
    /// dropped.
    pub prune_removed_search_parameters: bool,
    /// When a bulk request that indexes resources answers.
    pub refresh_policy: RefreshPolicy,
    /// The index's `refresh_interval`, as Elasticsearch writes a time
    /// (`200ms`, `1s`), which `migrate` sets. `None`: the index keeps the
    /// one it has.
    pub refresh_interval: Option<String>,
}

#[derive(Clone)]
pub struct ElasticSearchEngine<SearchParameterResolver: SearchParameterResolve + 'static> {
    parameter_resolver: Arc<SearchParameterResolver>,
    fp_engine: Arc<FPEngine>,
    client: Arc<Elasticsearch>,
    settings: IndexSettings,
}

/// How [`create_es_client`] checks a cluster's certificate. It goes unchecked
/// only when `insecure_skip_tls_verify` says so, which is for local development
/// and is logged.
fn certificate_validation(
    ca_certificate: Option<&Path>,
    insecure_skip_tls_verify: bool,
) -> Result<CertificateValidation, SearchConfigError> {
    if insecure_skip_tls_verify {
        tracing::warn!(
            "`search.insecure_skip_tls_verify` is set: the Elasticsearch cluster's certificate is not checked. Use it for local development only."
        );
        return Ok(CertificateValidation::None);
    }
    let Some(path) = ca_certificate else {
        return Ok(CertificateValidation::Default);
    };
    let unreadable = || SearchConfigError::CaCertificate(path.display().to_string());
    let pem = std::fs::read(path).map_err(|_| unreadable())?;
    Certificate::from_pem(&pem)
        .map(CertificateValidation::Full)
        .map_err(|_| unreadable())
}

/// Creates an Elasticsearch client using the provided URL and credentials.
///
/// The certificate of an `https` cluster is checked against the system's roots
/// and the host name in `url`, with the CA certificates in the PEM file
/// `ca_certificate` trusted as well. `insecure_skip_tls_verify` leaves it
/// unchecked.
///
/// # Errors
///
/// Returns [`SearchConfigError::UrlParseError`] if url is not a valid URL.
///
/// Returns [`SearchConfigError::CaCertificate`] if `ca_certificate` is not a
/// PEM file holding a certificate.
///
/// Returns a [`SearchConfigError`] if the Elasticsearch transport cannot be
/// constructed.
pub fn create_es_client(
    url: &str,
    username: String,
    password: String,
    ca_certificate: Option<&Path>,
    insecure_skip_tls_verify: bool,
) -> Result<Arc<Elasticsearch>, SearchConfigError> {
    let url = Url::parse(url).map_err(|_e| SearchConfigError::UrlParseError(url.to_string()))?;
    let conn_pool = SingleNodeConnectionPool::new(url);
    let transport = TransportBuilder::new(conn_pool)
        .cert_validation(certificate_validation(
            ca_certificate,
            insecure_skip_tls_verify,
        )?)
        .auth(Credentials::Basic(username, password))
        .build()?;

    let elasticsearch_client = Elasticsearch::new(transport);

    Ok(Arc::new(elasticsearch_client))
}

/// How a document's version, its row's `sequence` in the repository, is
/// compared with the one the index holds for the document: a write or a
/// delete at an older version is refused, so one that comes late or out of
/// order cannot put a resource back to an earlier state. The same version is
/// written again, as a batch indexed a second time and a reindex need.
///
/// Elasticsearch remembers the version a document was deleted at for the
/// index's `gc_deletes` ([`migration::GC_DELETES`]) and no longer: an older
/// version written after that is taken as a new document.
const WRITE_VERSION_TYPE: VersionType = VersionType::ExternalGte;

/// What a batch's resources are indexed with, resolved once for each type it
/// holds: the release's parameters for the type and the project's own.
struct ParametersByType<'a> {
    release: FHIRRelease,
    own: Option<&'a SearchParametersIndex>,
    resolved: HashMap<AnyResourceType, Arc<[ResolvedParameter]>>,
}

impl<'a> ParametersByType<'a> {
    fn new(release: FHIRRelease, own: Option<&'a SearchParametersIndex>) -> Self {
        ParametersByType {
            release,
            own,
            resolved: HashMap::new(),
        }
    }

    fn of(&mut self, resource_type: AnyResourceType) -> Arc<[ResolvedParameter]> {
        self.resolved
            .entry(resource_type)
            .or_insert_with(|| indexed_with(self.release, self.own, resource_type).into())
            .clone()
    }
}

/// Target size, in bytes, for a single Elasticsearch `_bulk` request body.
/// Kept mid-range of the recommended 5-15MB window.
const TARGET_BULK_BATCH_BYTES: usize = 10 * 1024 * 1024;

/// Serializes a bulk operation into the exact NDJSON bytes (`{"index":{...}}\n{...}\n`,
/// or the `delete` equivalent with no second line) that would be sent to
/// Elasticsearch. Doing this once, here, rather than letting the client
/// serialize it later, means: (1) a document's exact size is known for
/// byte-based batching instead of estimated, and (2) it's only JSON-encoded
/// once -- the resulting `Bytes` is what actually gets sent, since `Bytes`
/// implements [`Body`] as a raw passthrough (see `send_bulk_operations`).
fn serialize_bulk_operation(
    op: &BulkOperation<HashMap<String, InsertableIndex>>,
) -> Result<Bytes, OperationOutcomeError> {
    let mut buf = BytesMut::new();
    op.write(&mut buf).map_err(SearchError::from)?;
    Ok(buf.freeze())
}

struct CollectedOperations {
    /// Each resource's operation, pre-serialized to the exact bytes that will
    /// be sent to Elasticsearch. `Bytes::len()` is this batch's byte-size
    /// accounting; the same bytes are the `_bulk` request body, so a
    /// document is JSON-encoded exactly once.
    bulk_lines: Vec<Bytes>,
    /// Parallel to `bulk_lines` (same order) - the resource each line was
    /// built from, kept so a failed Elasticsearch bulk item can be attributed
    /// back to the resource that produced it.
    sent_resources: Vec<IndexResource>,
    failed: Vec<IndexFailure>,
}

/// Groups indices `0..sizes.len()` into batches whose cumulative `sizes` stay
/// within `target_bytes`, returning each batch's length
fn batch_lengths_by_size(sizes: &[usize], target_bytes: usize) -> Vec<usize> {
    let mut batch_lengths = Vec::new();
    let mut current_len = 0usize;
    let mut current_size = 0usize;

    for &size in sizes {
        if current_len > 0 && current_size + size > target_bytes {
            batch_lengths.push(current_len);
            current_len = 0;
            current_size = 0;
        }

        current_len += 1;
        current_size += size;
    }

    if current_len > 0 {
        batch_lengths.push(current_len);
    }

    batch_lengths
}

/// Splits collected bulk operation lines (and their matching resources) into
/// batches sized by `batch_lengths_by_size`, so a `_bulk` request's actual
/// document count varies with how large those documents are.
fn batch_by_byte_size(
    bulk_lines: Vec<Bytes>,
    sent_resources: Vec<IndexResource>,
    target_bytes: usize,
) -> Vec<(Vec<Bytes>, Vec<IndexResource>)> {
    let sizes: Vec<usize> = bulk_lines.iter().map(Bytes::len).collect();

    let mut lines_iter = bulk_lines.into_iter();
    let mut resources_iter = sent_resources.into_iter();

    batch_lengths_by_size(&sizes, target_bytes)
        .into_iter()
        .map(|len| {
            (
                (&mut lines_iter).take(len).collect(),
                (&mut resources_iter).take(len).collect(),
            )
        })
        .collect()
}

/// See <https://www.elastic.co/docs/api/doc/elasticsearch/operation/operation-bulk>
#[derive(Deserialize, Debug)]
struct BulkResponse {
    /// The length of time, in milliseconds, it took to process the bulk request.
    #[allow(dead_code)]
    took: u64,
    /// The result of each operation in the bulk request, in the order they were submitted.
    items: Vec<serde_json::Value>,
    /// If true, one or more of the operations in the bulk request did not complete successfully.
    #[allow(dead_code)]
    errors: bool,
}

/// The `refresh` a bulk request is sent with under `policy`, if any. A
/// request that writes a `SearchParameter` refreshes at once whatever the
/// policy: a search by a new parameter finds it in the index as soon as its
/// batch is indexed.
const fn refresh(policy: RefreshPolicy, writes_a_parameter: bool) -> Option<Refresh> {
    match (writes_a_parameter, policy) {
        (true, _) | (false, RefreshPolicy::Immediate) => Some(Refresh::True),
        (false, RefreshPolicy::WaitUntil) => Some(Refresh::WaitFor),
        (false, RefreshPolicy::None) => None,
    }
}

/// The `error.type` of a bulk item that Elasticsearch refused for its version.
const VERSION_CONFLICT: &str = "version_conflict_engine_exception";

/// Why the operation of a bulk item did not take effect, if it did not. An
/// item is a single-key object named for its action, e.g. `{"index": {...}}`
/// or `{"delete": {...}}`.
///
/// A delete of a document the index does not hold answers 404 with the
/// result `not_found` and no error. The document is gone, as the delete
/// asks, so it is done: a delete sent again after its batch failed part-way,
/// or of a resource whose create never reached the index, answers so. A
/// delete that failed (no such index, say) carries an error and no result.
///
/// An item whose version is older than the one the index holds for its
/// document, or remembers deleting it at, answers 409 with a version
/// conflict. The index is past that version, so the item is done too: it
/// came late, or from a worker that has lost its lease.
fn item_failure(item: &serde_json::Value) -> Option<String> {
    let Some((action, result)) = item.as_object().and_then(|item| item.iter().next()) else {
        return Some(format!(
            "Unexpected Elasticsearch bulk item shape: '{item}'"
        ));
    };
    match result["status"].as_u64() {
        Some(status) if (200..300).contains(&status) => None,
        Some(404) if action == "delete" && result["result"] == "not_found" => None,
        Some(409) if result["error"]["type"] == VERSION_CONFLICT => None,
        status => {
            let reason = result["error"]["reason"]
                .as_str()
                .unwrap_or("unknown error");
            Some(format!(
                "Elasticsearch indexing failed (status {status:?}): {reason}"
            ))
        }
    }
}

/// Processes the Elasticsearch bulk response, attributing each per-item result
/// back to the resource that produced it. Elasticsearch indexes bulk items
/// independently, so one bad document does not prevent the rest of the batch
/// from succeeding - only a request-level failure (unreachable cluster, malformed response) surfaces as `Err` here.
fn process_bulk_response(
    bulk_response: &BulkResponse,
    sent_resources: Vec<IndexResource>,
) -> Result<IndexOutcome, OperationOutcomeError> {
    if bulk_response.items.len() != sent_resources.len() {
        return Err(OperationOutcomeError::fatal(
            IssueType::exception(),
            format!(
                "Elasticsearch bulk response item count '{}' did not match request count '{}'.",
                bulk_response.items.len(),
                sent_resources.len()
            ),
        ));
    }

    let mut succeeded = 0;
    let mut failed = Vec::new();

    // Per documentation: The result of each operation in the bulk request, in the order they were submitted.
    // See https://www.elastic.co/docs/api/doc/elasticsearch/operation/operation-bulk.

    for (item, resource) in bulk_response.items.iter().zip(sent_resources) {
        match item_failure(item) {
            None => succeeded += 1,
            Some(message) => failed.push(IndexFailure {
                error: OperationOutcomeError::fatal(IssueType::exception(), message),
                resource,
            }),
        }
    }

    if !failed.is_empty() {
        tracing::error!(
            "Elasticsearch bulk index reported {} failed item(s) out of {}.",
            failed.len(),
            bulk_response.items.len()
        );
    }

    Ok(IndexOutcome { succeeded, failed })
}

impl<SearchParameterResolver: SearchParameterResolve + 'static>
    ElasticSearchEngine<SearchParameterResolver>
{
    pub fn new(
        parameter_resolver: Arc<SearchParameterResolver>,
        fp_engine: Arc<FPEngine>,
        es_client: Arc<Elasticsearch>,
        settings: IndexSettings,
    ) -> Self {
        ElasticSearchEngine {
            parameter_resolver,
            fp_engine,
            client: es_client,
            settings,
        }
    }

    /// Checks whether the Elasticsearch client is connected.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::NotConnected`] if Elasticsearch responds with a
    /// non-success status code.
    ///
    /// Returns a [`SearchError`] if the ping request fails.
    pub async fn is_connected(&self) -> Result<(), SearchError> {
        let res = self.client.ping().send().await.map_err(SearchError::from)?;

        if res.status_code().is_success() {
            Ok(())
        } else {
            Err(SearchError::NotConnected)
        }
    }

    /// Sends one Elasticsearch `_bulk` request and attributes each per-item
    /// result back to the resource that produced it. Elasticsearch indexes
    /// bulk items independently, so one bad document does not prevent the
    /// rest of the batch from succeeding - only a request-level failure
    /// (unreachable cluster, malformed response) surfaces as `Err` here.
    ///
    /// `refresh` is when the request answers (see [`refresh`]).
    async fn send_bulk_operations(
        &self,
        search_index_name: &'static str,
        bulk_lines: Vec<Bytes>,
        sent_resources: Vec<IndexResource>,
        refresh: Option<Refresh>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        if bulk_lines.is_empty() {
            return Ok(IndexOutcome {
                succeeded: 0,
                failed: Vec::new(),
            });
        }

        let request = self
            .client
            .bulk(BulkParts::Index(search_index_name))
            .body(bulk_lines);
        let request = match refresh {
            Some(refresh) => request.refresh(refresh),
            None => request,
        };
        let res = request.send().await.map_err(SearchError::from)?;

        let response_body = res.json::<BulkResponse>().await.map_err(|_e| {
            OperationOutcomeError::fatal(
                IssueType::exception(),
                "Failed to parse response body.".to_string(),
            )
        })?;

        process_bulk_response(&response_body, sent_resources)
    }

    /// Indexes `resources`, with the release's parameters and the project's
    /// `own`, in `_bulk` requests of about `TARGET_BULK_BATCH_BYTES` each.
    /// `refresh` as in [`Self::send_bulk_operations`].
    async fn index_batch(
        &self,
        release: FHIRRelease,
        resources: Vec<IndexResource>,
        own: Option<&SearchParametersIndex>,
        refresh: Option<Refresh>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        let resources_total = resources.len();
        let search_index_name = index_name(release);

        tracing::trace!(
            "Indexing {} resources into index: '{}'",
            resources_total,
            search_index_name
        );

        let CollectedOperations {
            bulk_lines,
            sent_resources,
            mut failed,
        } = self
            .build_bulk_operations(release, resources, own, search_index_name)
            .await?;

        let built_count = bulk_lines.len();
        let batches = batch_by_byte_size(bulk_lines, sent_resources, TARGET_BULK_BATCH_BYTES);

        tracing::trace!(
            "Bulk indexing {} resources into index '{}' across {} byte-sized batch(es)",
            built_count,
            search_index_name,
            batches.len()
        );

        let mut outcome = IndexOutcome {
            succeeded: 0,
            failed: Vec::new(),
        };

        for (batch_lines, batch_resources) in batches {
            let batch_outcome = self
                .send_bulk_operations(search_index_name, batch_lines, batch_resources, refresh)
                .await?;
            outcome.succeeded += batch_outcome.succeeded;
            outcome.failed.extend(batch_outcome.failed);
        }

        outcome.failed.append(&mut failed);

        Ok(outcome)
    }

    /// Builds every resource's bulk operation on the extraction threads, and
    /// separates the resources it was built for from those it failed for. A
    /// single resource's failure (bad `FHIRPath` expression, unsupported
    /// method, etc.) is captured with its identity rather than aborting the
    /// rest of the batch. A chunk that panicked has no resource to attribute
    /// the failure to, so it aborts the whole call.
    async fn build_bulk_operations(
        &self,
        release: FHIRRelease,
        resources: Vec<IndexResource>,
        own: Option<&SearchParametersIndex>,
        search_index_name: &'static str,
    ) -> Result<CollectedOperations, OperationOutcomeError> {
        tracing::trace!("Building {} bulk operations.", resources.len());

        let mut parameters = ParametersByType::new(release, own);
        let resources: Vec<(IndexResource, Arc<[ResolvedParameter]>)> = resources
            .into_iter()
            .map(|resource| {
                let parameters = parameters.of(resource.resource_type);
                (resource, parameters)
            })
            .collect();

        let built = extraction::in_chunks(resources, |chunk| {
            let engine = self.fp_engine.clone();

            async move {
                let mut built = Vec::with_capacity(chunk.len());
                for (resource, parameters) in chunk {
                    built.push(
                        Self::build_bulk_operation(
                            engine.clone(),
                            &parameters,
                            release,
                            resource,
                            search_index_name,
                        )
                        .await,
                    );
                }
                built
            }
        })
        .await?;

        let mut bulk_lines = Vec::with_capacity(built.len());
        let mut sent_resources = Vec::with_capacity(built.len());
        let mut failed = Vec::new();

        for (resource, result) in built {
            match result {
                Ok(bytes) => {
                    sent_resources.push(resource);
                    bulk_lines.push(bytes);
                }
                Err(error) => failed.push(IndexFailure { resource, error }),
            }
        }

        Ok(CollectedOperations {
            bulk_lines,
            sent_resources,
            failed,
        })
    }

    async fn build_bulk_operation(
        engine: Arc<FPEngine>,
        parameters: &[ResolvedParameter],
        release: FHIRRelease,
        resource: IndexResource,
        search_index_name: &'static str,
    ) -> (IndexResource, Result<Bytes, OperationOutcomeError>) {
        let result = match &resource.fhir_method {
            FHIRMethod::Create | FHIRMethod::Update => {
                Self::build_index_operation(
                    engine,
                    parameters,
                    release,
                    &resource,
                    search_index_name,
                )
                .await
            }

            FHIRMethod::Delete => {
                let index_id = unique_index_id(
                    &resource.tenant,
                    &resource.project,
                    resource.resource_type,
                    &resource.id,
                );
                let op: BulkOperation<HashMap<String, InsertableIndex>> =
                    BulkOperation::delete(index_id)
                        .index(search_index_name)
                        .version(resource.sequence)
                        .version_type(WRITE_VERSION_TYPE)
                        .into();

                serialize_bulk_operation(&op)
            }

            method @ FHIRMethod::Read => Err(OperationOutcomeError::from(
                SearchError::UnsupportedFHIRMethod((*method).clone()),
            )),
        };

        (resource, result)
    }

    async fn build_index_operation(
        engine: Arc<FPEngine>,
        parameters: &[ResolvedParameter],
        release: FHIRRelease,
        resource: &IndexResource,
        search_index_name: &'static str,
    ) -> Result<Bytes, OperationOutcomeError> {
        // Id is not sufficient because different Resourcetypes may have the same id.
        // Additionally should be namespaced by tenant and project to avoid conflicts across tenants and projects.
        let index_id = unique_index_id(
            &resource.tenant,
            &resource.project,
            resource.resource_type,
            &resource.id,
        );

        let mut elastic_index =
            resource_to_elastic_index(engine, release, parameters, &resource.resource).await?;

        Self::add_index_metadata(&mut elastic_index, resource);

        let op = BulkOperation::index(elastic_index)
            .id(index_id)
            .index(search_index_name)
            .version(resource.sequence)
            .version_type(WRITE_VERSION_TYPE)
            .into();

        serialize_bulk_operation(&op)
    }

    fn add_index_metadata(
        elastic_index: &mut HashMap<String, InsertableIndex>,
        resource: &IndexResource,
    ) {
        elastic_index.insert(
            "resource_type".to_string(),
            InsertableIndex::Meta(resource.resource_type.as_ref().to_string()),
        );

        elastic_index.insert(
            "id".to_string(),
            InsertableIndex::Meta(resource.id.as_ref().to_string()),
        );

        elastic_index.insert(
            "version_id".to_string(),
            InsertableIndex::Meta(resource.version_id.as_ref().to_string()),
        );

        elastic_index.insert(
            "project".to_string(),
            InsertableIndex::Meta(resource.project.as_ref().to_string()),
        );

        elastic_index.insert(
            "tenant".to_string(),
            InsertableIndex::Meta(resource.tenant.as_ref().to_string()),
        );
    }
}

/// Whether `type_` gets a dedicated field in [`migration::create_elasticsearch_searchparameter_mappings`]
/// (used for every `System`-level parameter's mapping). `composite`/`special`/anything
/// else has no mapping entry there, so a `System`-level parameter of one of
/// those types must never be written -- under `dynamic: "strict"`, writing an
/// unmapped field name fails the whole bulk item.
pub(crate) fn is_mapped_search_parameter_type(type_: &BoundCode<SearchParamType>) -> bool {
    type_ == &SearchParamType::number()
        || type_ == &SearchParamType::string()
        || type_ == &SearchParamType::uri()
        || type_ == &SearchParamType::token()
        || type_ == &SearchParamType::date()
        || type_ == &SearchParamType::reference()
        || type_ == &SearchParamType::quantity()
}

async fn resource_to_elastic_index(
    fp_engine: Arc<FPEngine>,
    release: FHIRRelease,
    parameters: &[ResolvedParameter],
    resource: &Resource,
) -> Result<HashMap<String, InsertableIndex>, OperationOutcomeError> {
    let mut map = HashMap::new();
    let mut dynamic_parameters = Vec::new();
    let resource_type = resource.resource_type();
    for param in parameters {
        if let Some(expression) = param
            .search_parameter
            .expression
            .as_ref()
            .and_then(|e| e.value.as_ref())
            && let Some(url) = param.search_parameter.url.value.as_ref()
        {
            // A `System`-level parameter of an unmapped type (composite,
            // special, ...) has nowhere to be written -- skip it rather than
            // evaluating FHIRPath for a value that would just get dropped
            // (or, under strict mapping, reject the whole document).
            if matches!(param.level, ParameterLevel::System)
                && !is_mapped_search_parameter_type(&param.search_parameter.type_)
            {
                continue;
            }

            // A shared system parameter is a union with a branch per type: only
            // the branches that can select from this type are evaluated, and a
            // parameter with none has no value. A project's is evaluated as written.
            let pruned = match param.level {
                ParameterLevel::System => {
                    let Some(pruned) = expression_branches::for_system_parameter(
                        release,
                        expression,
                        resource_type.as_ref(),
                    ) else {
                        continue;
                    };
                    Some(pruned)
                }
                ParameterLevel::Project => None,
            };
            let expression = pruned.as_deref().unwrap_or(expression);

            let result = fp_engine
                .evaluate(expression, vec![resource])
                .await
                .map_err(SearchError::from);

            if let Err(err) = result {
                tracing::error!(
                    "Failed to evaluate FHIRPath expression: '{}' for resource.",
                    expression,
                );

                return Err(err.into());
            }

            let result_vec = indexing_conversion::to_insertable_index(
                release,
                param,
                &result?.iter().collect::<Vec<_>>(),
            )?;

            // A parameter without a value is left out of the document.
            // Elasticsearch treats an empty array as an absent field
            // (`exists`, `nested` and sorting all see no value), and most
            // parameters of a resource have none: written as `[]` under their
            // URLs they are about half of the document.
            if result_vec.is_empty() {
                continue;
            }

            match param.level {
                ParameterLevel::System => {
                    map.insert(flatten_parameter_field_name(url), result_vec);
                }
                // Project (user-submitted) parameters are indexed under a single
                // nested field with the URL stored as a plain value, since an
                // arbitrary user-supplied URL can't safely become an
                // Elasticsearch field name.
                ParameterLevel::Project => {
                    let type_ = param.search_parameter.type_.as_str().unwrap_or("string");
                    if let Some(entry) =
                        DynamicParameterEntry::from_leaf(url.clone(), type_, result_vec)
                    {
                        dynamic_parameters.push(entry);
                    }
                }
            }
        }
    }

    // Various project level parameters. These are indexed under a single field in elasticsearch as a nested type with url and indexed value..
    if !dynamic_parameters.is_empty() {
        map.insert(
            DYNAMIC_PARAMETER_INDEX_FIELD.to_string(),
            InsertableIndex::DynamicParameters(dynamic_parameters),
        );
    }

    Ok(map)
}

/// Entry points for the crate's benches; not part of the public API.
#[doc(hidden)]
pub mod bench_support {
    use super::{ElasticSearchEngine, IndexResource, ParametersByType, index_name};
    use crate::memory::SystemParameters;
    use bytes::Bytes;
    use haste_fhir_model::FHIRRelease;
    use haste_fhir_operation_error::OperationOutcomeError;
    use haste_fhirpath::FPEngine;
    use std::sync::Arc;

    /// The `_bulk` lines `batch` is indexed with by a project that has only
    /// the system parameters: what `index` builds for it before sending,
    /// one resource after another.
    ///
    /// # Errors
    ///
    /// A parameter's expression fails on a resource, or its value cannot be
    /// indexed.
    pub async fn bulk_lines(
        engine: &Arc<FPEngine>,
        release: FHIRRelease,
        batch: &[IndexResource],
    ) -> Result<Vec<Bytes>, OperationOutcomeError> {
        let mut parameters = ParametersByType::new(release, None);
        let mut lines = Vec::with_capacity(batch.len());
        for resource in batch {
            lines.push(
                ElasticSearchEngine::<SystemParameters>::build_index_operation(
                    engine.clone(),
                    &parameters.of(resource.resource_type),
                    release,
                    resource,
                    index_name(release),
                )
                .await?,
            );
        }
        Ok(lines)
    }
}

/// The index that holds `release`'s resources. Each release has its own,
/// named for it (`r4_search_index_v2`): its parameters decide the index's
/// fields. `v2` is the layout's generation; the first was `r4_search_index`.
#[must_use]
pub fn index_name(release: FHIRRelease) -> &'static str {
    static NAMES: PerRelease<String> = PerRelease::new();

    NAMES.get_or_init(release, || format!("{}_search_index_v2", release.name()))
}

#[derive(serde::Deserialize, Debug)]
struct ElasticSearchHitResult {
    /// The doc values the query asks for. A hit carries no `_id`: the query
    /// reads no stored fields.
    fields: SearchEntryPrivate,
}

#[derive(serde::Deserialize, Debug)]
struct ElasticSearchHitTotalMeta {
    value: i64,
    // relation: String,
}

#[derive(serde::Deserialize, Debug)]
struct ElasticSearchHit {
    total: Option<ElasticSearchHitTotalMeta>,
    hits: Vec<ElasticSearchHitResult>,
}

#[derive(serde::Deserialize, Debug)]
struct ElasticSearchResponse {
    hits: ElasticSearchHit,
}

fn unique_index_id(
    tenant: &TenantId,
    project: &ProjectId,
    resource_type: AnyResourceType,
    id: &ResourceId,
) -> String {
    let unique_index_id = format!(
        "{}/{}/{}/{}",
        tenant.as_ref(),
        project.as_ref(),
        resource_type.as_ref(),
        id.as_ref()
    );

    unique_index_id
}

impl<SearchParameterResolver: SearchParameterResolve> SearchEngine
    for ElasticSearchEngine<SearchParameterResolver>
{
    async fn search(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        search_request: &SearchRequest,
        options: Option<SearchOptions>,
    ) -> Result<SearchReturn, haste_fhir_operation_error::OperationOutcomeError> {
        search::execute_search(
            self.client.clone(),
            self.parameter_resolver.clone(),
            tenant,
            project,
            fhir_version.release(),
            search_request,
            options.as_ref(),
        )
        .await
    }

    async fn check_filter(
        &self,
        fhir_version: &SupportedFHIRVersions,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: &AnyResourceType,
        filter: &AnyOf,
    ) -> Result<(), OperationOutcomeError> {
        search::check_filter(
            &self.parameter_resolver,
            tenant,
            project,
            fhir_version.release(),
            resource_type,
            filter,
        )
        .await
    }

    async fn index(
        &self,
        fhir_version: SupportedFHIRVersions,
        resources: Vec<IndexResource>,
        own_parameters: Option<&SearchParametersIndex>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        let refresh = refresh(
            self.settings.refresh_policy,
            resources.iter().any(is_parameter),
        );
        self.index_batch(fhir_version.release(), resources, own_parameters, refresh)
            .await
    }

    /// Nothing to do: Elasticsearch forgets a delete by itself once it is
    /// older than the index's `index.gc_deletes`, whatever `remembered_for`
    /// is.
    fn forget_deletes(
        &self,
        _remembered_for: std::time::Duration,
    ) -> impl Future<Output = Result<u64, OperationOutcomeError>> + Send {
        std::future::ready(Ok(0))
    }

    async fn migrate(
        &self,
        fhir_version: &SupportedFHIRVersions,
    ) -> Result<(), haste_fhir_operation_error::OperationOutcomeError> {
        migration::create_mapping(
            self.parameter_resolver.clone(),
            &self.client,
            fhir_version.release(),
            &self.settings,
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A bulk request waits for a refresh as the policy says, and one that
    /// writes a `SearchParameter` refreshes whatever it says.
    #[test]
    fn a_bulk_request_refreshes_as_the_policy_says() {
        assert_eq!(refresh(RefreshPolicy::None, false), None);
        assert_eq!(
            refresh(RefreshPolicy::WaitUntil, false),
            Some(Refresh::WaitFor)
        );
        assert_eq!(
            refresh(RefreshPolicy::Immediate, false),
            Some(Refresh::True)
        );
        for policy in [
            RefreshPolicy::None,
            RefreshPolicy::WaitUntil,
            RefreshPolicy::Immediate,
        ] {
            assert_eq!(refresh(policy, true), Some(Refresh::True));
        }
    }

    /// R4's index keeps the name it has in every deployment, and each
    /// release has an index of its own.
    #[test]
    fn each_release_has_its_own_index() {
        assert_eq!(index_name(FHIRRelease::R4), "r4_search_index_v2");
        assert_eq!(index_name(FHIRRelease::R5), "r5_search_index_v2");
    }

    /// A parameter the resource has no value for is not written as `[]`.
    #[tokio::test]
    async fn a_document_holds_only_the_parameters_that_have_a_value() {
        let resource = FHIRRelease::R4
            .parse_any_type(include_bytes!(
                "../../../../../artifacts/r4/test-data/examples-json/observation-example.json"
            ))
            .expect("the example parses");
        let parameters: Vec<_> = crate::memory::system_parameters(FHIRRelease::R4)
            .of_resource_type(&AnyResourceType::Observation)
            .cloned()
            .collect();

        let document = resource_to_elastic_index(
            Arc::new(FPEngine::new()),
            FHIRRelease::R4,
            &parameters,
            &resource,
        )
        .await
        .expect("the document builds");

        assert!(
            document.contains_key(&flatten_parameter_field_name(
                "http://hl7.org/fhir/SearchParameter/clinical-code"
            )),
            "{:?}",
            document.keys()
        );
        let empty: Vec<_> = document
            .iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(field, _)| field)
            .collect();
        assert!(empty.is_empty(), "{empty:?}");
        // The example's project has no parameters of its own.
        assert!(!document.contains_key(DYNAMIC_PARAMETER_INDEX_FIELD));
        assert!(document.len() < parameters.len() / 2, "{}", document.len());
    }

    /// Pruning a shared parameter's union to the resource's type changes
    /// nothing in the document: it is what the full expressions index.
    #[tokio::test]
    async fn a_document_is_what_the_full_expressions_index() {
        let engine = Arc::new(FPEngine::new());
        let bundle: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fhir-model/benches/fixtures/synthea_transaction_bundle.json"
        ))
        .unwrap();
        let entries = bundle["entry"].as_array().unwrap();
        assert_eq!(entries.len(), 744);

        for entry in entries {
            let resource = FHIRRelease::R4
                .parse_any_type_value(entry["resource"].clone())
                .unwrap();
            let parameters: Vec<_> = crate::memory::system_parameters(FHIRRelease::R4)
                .of_resource_type(&resource.resource_type())
                .cloned()
                .collect();

            let mut expected = HashMap::new();
            for param in &parameters {
                let search_parameter = &param.search_parameter;
                let (Some(expression), Some(url)) = (
                    search_parameter
                        .expression
                        .as_ref()
                        .and_then(|e| e.value.as_ref()),
                    search_parameter.url.value.as_ref(),
                ) else {
                    continue;
                };
                if !is_mapped_search_parameter_type(&search_parameter.type_) {
                    continue;
                }
                let values = engine.evaluate(expression, vec![&resource]).await.unwrap();
                let index = indexing_conversion::to_insertable_index(
                    FHIRRelease::R4,
                    param,
                    &values.iter().collect::<Vec<_>>(),
                )
                .unwrap();
                if !index.is_empty() {
                    expected.insert(flatten_parameter_field_name(url), index);
                }
            }

            let document =
                resource_to_elastic_index(engine.clone(), FHIRRelease::R4, &parameters, &resource)
                    .await
                    .unwrap();
            assert_eq!(
                serde_json::to_value(&document).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
        }
    }

    /// A CA certificate made for these tests. It signs nothing in use.
    const TEST_CA: &str = "-----BEGIN CERTIFICATE-----\n\
MIIBeDCCAR6gAwIBAgIUI8dJw7lUAdS0xDjb8d8j9c/cfXswCgYIKoZIzj0EAwIw\n\
GjEYMBYGA1UEAwwPU2NyYXRjaCB0ZXN0IENBMB4XDTI2MTIwOTIyMjUyM1oXDTI3\n\
MTIwOTIyMjUyM1owGjEYMBYGA1UEAwwPU2NyYXRjaCB0ZXN0IENBMFkwEwYHKoZI\n\
zj0CAQYIKoZIzj0DAQcDQgAEgmN9lGo0GMosIFnSDKeANPHmmdj6l+AymiHhojIP\n\
BiHlNaalcvSBPsH7M0zqTc/ZbiLJ/tBzQ6RdxS9I6aBU5KNCMEAwHQYDVR0OBBYE\n\
FPhqXWOJqTaBlx5lkjKIqGQ+zJkeMA8GA1UdEwEB/wQFMAMBAf8wDgYDVR0PAQH/\n\
BAQDAgEGMAoGCCqGSM49BAMCA0gAMEUCIQCZJANSsFCK7Pn5Hjn4NlayCehS/mDZ\n\
WiqMJDeiOPDQ1AIgIz42qTedyb4B+Hl7coBkQWEy7YXIQ71RNWfWkJGp6vQ=\n\
-----END CERTIFICATE-----\n";

    fn pem_file(name: &str, contents: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("{}-{name}", std::process::id()));
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn a_cluster_certificate_is_checked_unless_told_otherwise() {
        assert!(matches!(
            certificate_validation(None, false),
            Ok(CertificateValidation::Default)
        ));
        assert!(matches!(
            certificate_validation(None, true),
            Ok(CertificateValidation::None)
        ));

        let ca = pem_file("ca.pem", TEST_CA);
        assert!(matches!(
            certificate_validation(Some(&ca), false),
            Ok(CertificateValidation::Full(_))
        ));
    }

    #[test]
    fn a_ca_certificate_that_cannot_be_read_stops_the_client() {
        let not_pem = pem_file("not-a-certificate.pem", "not a certificate");
        let missing = std::env::temp_dir().join("there-is-no-such-ca.pem");
        for path in [&not_pem, &missing] {
            assert!(matches!(
                certificate_validation(Some(path), false),
                Err(SearchConfigError::CaCertificate(_))
            ));
            // Not a client that falls back to the system's roots.
            let client = create_es_client(
                "https://localhost:9200",
                "elastic".to_string(),
                "elastic".to_string(),
                Some(path),
                false,
            );
            assert!(matches!(client, Err(SearchConfigError::CaCertificate(_))));
        }
    }

    #[test]
    fn flatten_parameter_field_name_strips_dots_only() {
        assert_eq!(
            flatten_parameter_field_name("http://hl7.org/fhir/SearchParameter/Patient-name"),
            "http://hl7_org/fhir/SearchParameter/Patient-name"
        );
    }

    #[test]
    fn flatten_parameter_field_name_handles_multiple_dots() {
        assert_eq!(
            flatten_parameter_field_name("https://sub.acme.io/v1.2/x"),
            "https://sub_acme_io/v1_2/x"
        );
    }

    #[test]
    fn a_bulk_item_that_took_effect_has_no_failure() {
        for item in [
            json!({"index": {"_id": "1", "result": "created", "status": 201}}),
            json!({"index": {"_id": "1", "result": "updated", "status": 200}}),
            json!({"delete": {"_id": "1", "result": "deleted", "status": 200}}),
        ] {
            assert_eq!(item_failure(&item), None, "{item}");
        }
    }

    /// As Elasticsearch answers a delete of a document it does not hold.
    #[test]
    fn a_delete_of_a_document_already_gone_has_no_failure() {
        let item = json!({"delete": {
            "_index": "test", "_id": "2", "_version": 1, "result": "not_found",
            "_shards": {"total": 2, "successful": 1, "failed": 0},
            "status": 404, "_seq_no": 1, "_primary_term": 2
        }});
        assert_eq!(item_failure(&item), None);
    }

    /// A 404 is a failure of anything but a delete that found no document:
    /// a delete from an index that is not there, and a write that found none.
    #[test]
    fn any_other_404_is_a_failure() {
        for (item, reason) in [
            (
                json!({"delete": {"_id": "2", "status": 404, "error": {
                    "type": "index_not_found_exception", "reason": "no such index [test]"}}}),
                "no such index [test]",
            ),
            (
                json!({"index": {"_id": "2", "status": 404, "error": {
                    "type": "index_not_found_exception", "reason": "no such index [test]"}}}),
                "no such index [test]",
            ),
            (
                json!({"index": {"_id": "2", "result": "not_found", "status": 404}}),
                "unknown error",
            ),
        ] {
            assert_eq!(
                item_failure(&item),
                Some(format!(
                    "Elasticsearch indexing failed (status Some(404)): {reason}"
                )),
                "{item}"
            );
        }
    }

    /// As Elasticsearch answers a write or a delete at a version older than
    /// the one it holds, or remembers deleting, for the document.
    #[test]
    fn an_item_older_than_the_indexed_version_has_no_failure() {
        for action in ["index", "delete"] {
            let item = json!({action: {
                "_index": "test", "_id": "2", "status": 409,
                "error": {
                    "type": "version_conflict_engine_exception",
                    "reason": "[2]: version conflict, current version [7] is higher than the one provided [5]",
                    "index_uuid": "aAsFqTI0Tc2W0LCWgPNrOA", "shard": "0", "index": "test"
                }
            }});
            assert_eq!(item_failure(&item), None, "{action}");
        }
    }

    /// A 409 that is not a version conflict is still a failure.
    #[test]
    fn any_other_409_is_a_failure() {
        let item = json!({"index": {"_id": "2", "status": 409, "error": {
            "type": "cluster_block_exception", "reason": "blocked"}}});
        assert_eq!(
            item_failure(&item).as_deref(),
            Some("Elasticsearch indexing failed (status Some(409)): blocked")
        );
        assert!(item_failure(&json!({"index": {"_id": "2", "status": 409}})).is_some());
    }

    #[test]
    fn a_bulk_item_that_failed_or_has_no_action_is_a_failure() {
        let rejected = json!({"index": {"_id": "1", "status": 400, "error": {
            "type": "mapper_parsing_exception", "reason": "failed to parse"}}});
        assert_eq!(
            item_failure(&rejected).as_deref(),
            Some("Elasticsearch indexing failed (status Some(400)): failed to parse")
        );
        assert!(item_failure(&json!({})).is_some());
        assert!(item_failure(&json!("index")).is_some());
        assert!(item_failure(&json!({"delete": {"result": "not_found"}})).is_some());
    }

    #[test]
    fn batch_lengths_by_size_empty() {
        assert_eq!(batch_lengths_by_size(&[], 100), Vec::<usize>::new());
    }

    #[test]
    fn batch_lengths_by_size_all_fit_in_one_batch() {
        assert_eq!(batch_lengths_by_size(&[10, 20, 30], 100), vec![3]);
    }

    #[test]
    fn batch_lengths_by_size_splits_when_target_exceeded() {
        // 40 + 40 = 80 fits; +40 would be 120 > 100, so it starts a new batch.
        assert_eq!(batch_lengths_by_size(&[40, 40, 40], 100), vec![2, 1]);
    }

    #[test]
    fn batch_lengths_by_size_oversized_single_item_gets_its_own_batch() {
        // A single item larger than the target must still be sent, alone,
        // rather than blocking forever waiting to "fit".
        assert_eq!(batch_lengths_by_size(&[5, 500, 5], 100), vec![1, 1, 1]);
    }

    #[test]
    fn batch_lengths_by_size_exact_fit_does_not_split_early() {
        assert_eq!(batch_lengths_by_size(&[50, 50], 100), vec![2]);
    }

    #[test]
    fn serialize_bulk_operation_index_produces_header_and_source_lines() {
        let mut doc = HashMap::new();
        doc.insert(
            "resource_type".to_string(),
            InsertableIndex::Meta("Patient".to_string()),
        );

        let op: BulkOperation<HashMap<String, InsertableIndex>> = BulkOperation::index(doc)
            .id("t/p/Patient/1")
            .index("r4_search_index_v2")
            .version(42)
            .version_type(WRITE_VERSION_TYPE)
            .into();

        let bytes = serialize_bulk_operation(&op).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();

        // Header line + source line, each newline-terminated -- this is what
        // `batch_by_byte_size`/`send_bulk_operations` measure and send
        // directly, with no re-serialization.
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains(r#""index""#));
        assert!(lines[0].contains(r#""_id":"t/p/Patient/1""#));
        assert!(lines[0].contains(r#""version":42,"version_type":"external_gte""#));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn serialize_bulk_operation_delete_produces_only_a_header_line() {
        let op: BulkOperation<HashMap<String, InsertableIndex>> =
            BulkOperation::delete("t/p/Patient/1")
                .index("r4_search_index_v2")
                .version(43)
                .version_type(WRITE_VERSION_TYPE)
                .into();

        let bytes = serialize_bulk_operation(&op).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();

        // No document body for a delete -- just the action line.
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(r#""delete""#));
        assert!(lines[0].contains(r#""version":43,"version_type":"external_gte""#));
        assert!(text.ends_with('\n'));
    }

    /// What Elasticsearch answers for `docvalue_fields` with no stored
    /// fields: each value in an array under `fields`, and no `_id`.
    #[test]
    fn a_hit_is_read_from_its_doc_values() {
        let response: ElasticSearchResponse = serde_json::from_value(serde_json::json!({
            "hits": {
                "total": { "value": 1, "relation": "eq" },
                "max_score": null,
                "hits": [{
                    "_index": "r4_search_index",
                    "_score": null,
                    "fields": {
                        "version_id": ["7"],
                        "id": ["123"],
                        "resource_type": ["Patient"],
                        "project": ["p"]
                    },
                    "sort": [1]
                }]
            }
        }))
        .expect("the hit decodes");

        let fields = &response.hits.hits[0].fields;
        assert_eq!(fields.id[0].as_ref(), "123");
        assert_eq!(fields.version_id[0].as_ref(), "7");
        assert_eq!(fields.resource_type[0], AnyResourceType::Patient);
        assert_eq!(fields.project[0].as_ref(), "p");
    }
}
