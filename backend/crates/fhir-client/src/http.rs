use crate::{
    FHIRClient,
    request::{
        self, CompartmentRequest, DeleteRequest, DeleteResponse, FHIRAcceptedResponse,
        FHIRBatchRequest, FHIRBatchResponse, FHIRConditionalUpdateRequest, FHIRCreateRequest,
        FHIRCreateResponse, FHIRDeleteInstanceRequest, FHIRDeleteSystemRequest,
        FHIRDeleteTypeRequest, FHIRHistoryInstanceRequest, FHIRHistorySystemRequest,
        FHIRHistoryTypeRequest, FHIRInvokeInstanceRequest, FHIRInvokeSystemRequest,
        FHIRInvokeTypeRequest, FHIRPatchRequest, FHIRPatchResponse, FHIRReadRequest,
        FHIRReadResponse, FHIRRequest, FHIRResponse, FHIRSearchSystemRequest,
        FHIRSearchTypeRequest, FHIRTransactionRequest, FHIRUpdateInstanceRequest,
        FHIRVersionReadRequest, HistoryRequest, HistoryResponse, InvocationRequest, InvokeResponse,
        Operation, SearchRequest, SearchResponse, UpdateRequest,
    },
    url::{ParsedParameter, ParsedParameters},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use derivative::Derivative;
use haste_fhir_model::Parameters;
use haste_fhir_model::{
    AnyResourceType, Bundle, FHIRRelease, Json, Resource, terminology::IssueType,
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::VersionId;
pub use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use reqwest::{Request, RequestBuilder, Url};
use std::future::Future;
use std::{fmt::Debug, marker::PhantomData, pin::Pin, sync::Arc};

type AccessToken = dyn Fn() -> Pin<Box<dyn Future<Output = Result<String, OperationOutcomeError>> + Send + Sync>>
    + Sync
    + Send;

pub struct BasicCredentials {
    pub username: String,
    pub password: String,
}

type GetBasicCredentials = dyn Fn() -> Pin<
        Box<dyn Future<Output = Result<BasicCredentials, OperationOutcomeError>> + Send + Sync>,
    > + Sync
    + Send;

#[derive(Clone)]
pub enum FHIRHttpAuthenticationMethod {
    BearerToken(Arc<AccessToken>),
    Basic(Arc<GetBasicCredentials>),
}

/// Supplies additional HTTP headers to apply to an outgoing request.
///
/// Implemented on the client's context type rather than on [`FHIRHttpState`] so
/// that headers may vary per call instead of being fixed for the lifetime of the
/// client.
pub trait HttpRequestHeaders {
    /// Headers to apply to the request, or `None` to send it unchanged.
    fn request_headers(&self) -> Option<&HeaderMap>;
}

pub trait WithRequestHeaders: HttpRequestHeaders + Sized {
    #[must_use]
    fn with_request_headers(self, headers: HeaderMap) -> Self;
}

impl HttpRequestHeaders for () {
    fn request_headers(&self) -> Option<&HeaderMap> {
        None
    }
}

#[derive(Derivative)]
#[derivative(Debug)]
pub struct FHIRHttpState {
    #[derivative(Debug = "ignore")]
    client: reqwest::Client,
    api_url: Url,
    /// The FHIR release `api_url` serves: responses are read as its resources.
    release: FHIRRelease,
    #[derivative(Debug = "ignore")]
    http_authentication_method: Option<FHIRHttpAuthenticationMethod>,
}

impl FHIRHttpState {
    /// Creates a new HTTP client of an API that serves `release`.
    ///
    /// # Errors
    ///
    /// Returns an [`OperationOutcomeError`](struct@OperationOutcomeError) if the provided `api_url` is invalid
    /// or if the client cannot be initialized.
    pub fn new(
        api_url: &str,
        release: FHIRRelease,
        http_authentication_method: Option<FHIRHttpAuthenticationMethod>,
    ) -> Result<Self, OperationOutcomeError> {
        let mut url =
            Url::parse(api_url).map_err(|_| FHIRHTTPError::UrlParseError(api_url.to_string()))?;

        if !url.path().ends_with('/') {
            url.set_path(&format!("{}/", url.path()));
        }

        Ok(FHIRHttpState {
            client: reqwest::Client::new(),
            api_url: url,
            release,
            http_authentication_method,
        })
    }
}

pub struct FHIRHttpClient<CTX: Debug> {
    state: FHIRHttpState,
    _ctx: PhantomData<CTX>,
}

#[derive(Debug, OperationOutcomeError)]
pub enum FHIRHTTPError {
    #[error(code = "exception", diagnostic = "Reqwest failed.")]
    ReqwestError(#[from] reqwest::Error),
    #[error(code = "not-supported", diagnostic = "Operation not supported.")]
    NotSupported,
    #[fatal(
        code = "exception",
        diagnostic = "The request returned a response of another kind."
    )]
    UnexpectedResponse,
    #[fatal(
        code = "exception",
        diagnostic = "Invalid url that could not be parsed {arg0}"
    )]
    UrlParseError(String),
    #[error(code = "invalid", diagnostic = "FHIR Deserialization Error '{arg0}'.")]
    DeserializeError(#[from] haste_fhir_serialization_json::errors::DeserializeError),
    #[error(code = "invalid", diagnostic = "FHIR Serialization Error.")]
    JSONSerializeError(#[from] serde_json::Error),
}

fn fhir_parameter_to_query_parameters(http_url: &mut reqwest::Url, parameters: &ParsedParameters) {
    let mut query_parameters = http_url.query_pairs_mut();
    for parameter in parameters.parameters() {
        let parameter = match parameter {
            ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter) => parameter,
        };

        query_parameters.append_pair(&parameter.key(), &parameter.value_string());
    }
}

fn build_request(builder: RequestBuilder) -> Result<Request, OperationOutcomeError> {
    builder
        .header("Accept", "application/fhir+json")
        .header("Content-Type", "application/fhir+json, application/json")
        .build()
        .map_err(FHIRHTTPError::from)
        .map_err(Into::into)
}

fn build_get(state: &FHIRHttpState, url: reqwest::Url) -> Result<Request, OperationOutcomeError> {
    build_request(state.client.get(url))
}

fn build_post(
    state: &FHIRHttpState,
    url: reqwest::Url,
    body: String,
) -> Result<Request, OperationOutcomeError> {
    build_request(state.client.post(url).body(body))
}

fn build_put(
    state: &FHIRHttpState,
    url: reqwest::Url,
    body: String,
) -> Result<Request, OperationOutcomeError> {
    build_request(state.client.put(url).body(body))
}

fn build_patch(
    state: &FHIRHttpState,
    url: reqwest::Url,
    body: String,
) -> Result<Request, OperationOutcomeError> {
    build_request(state.client.patch(url).body(body))
}

fn build_delete(
    state: &FHIRHttpState,
    url: reqwest::Url,
) -> Result<Request, OperationOutcomeError> {
    build_request(state.client.delete(url))
}

/// The JSON text of a resource, a bundle or parameters.
fn serialize_json<T: Json>(value: &T) -> Result<String, OperationOutcomeError> {
    value
        .to_json_string()
        .map_err(FHIRHTTPError::from)
        .map_err(Into::into)
}

/// Adds the configured authentication, if any, to `request`.
async fn authenticate(
    state: &FHIRHttpState,
    request: &mut Request,
) -> Result<(), OperationOutcomeError> {
    if let Some(http_authentication_method) = state.http_authentication_method.as_ref() {
        match http_authentication_method {
            FHIRHttpAuthenticationMethod::BearerToken(get_access_token) => {
                let token = get_access_token().await?;

                request.headers_mut().insert(
                    "Authorization",
                    HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
                        OperationOutcomeError::error(
                            IssueType::invalid(),
                            "Failed to create Authorization header.".to_string(),
                        )
                    })?,
                );
            }
            FHIRHttpAuthenticationMethod::Basic(get_basic_credentials) => {
                let credentials = get_basic_credentials().await?;

                let basic_credentials =
                    STANDARD.encode(format!("{}:{}", credentials.username, credentials.password));

                request.headers_mut().insert(
                    "Authorization",
                    HeaderValue::from_str(&format!("Basic {basic_credentials}")).map_err(|_| {
                        OperationOutcomeError::error(
                            IssueType::invalid(),
                            "Failed to create Authorization header.".to_string(),
                        )
                    })?,
                );
            }
        }
    }

    Ok(())
}

fn fhir_request_to_http_request<'a>(
    state: &'a FHIRHttpState,
    request: &'a FHIRRequest,
) -> Pin<Box<dyn Future<Output = Result<Request, OperationOutcomeError>> + Send + 'a>> {
    Box::pin(async move {
        let request = match request {
            FHIRRequest::Read(request) => request_from_read(state, request),
            FHIRRequest::Compartment(request) => request_from_compartment(state, request).await,
            FHIRRequest::Create(request) => request_from_create(state, request),
            FHIRRequest::Patch(request) => request_from_patch(state, request),
            FHIRRequest::Transaction(request) => request_from_transaction(state, request),
            FHIRRequest::VersionRead(request) => request_from_version_read(state, request),
            FHIRRequest::Update(request) => request_from_update(state, request),
            FHIRRequest::Search(request) => request_from_search(state, request),
            FHIRRequest::Delete(request) => request_from_delete(state, request),
            FHIRRequest::Capabilities => request_from_capabilities(state),
            FHIRRequest::History(request) => request_from_history(state, request),
            FHIRRequest::Invocation(request) => request_from_invocation(state, request),
            FHIRRequest::Batch(request) => request_from_batch(state, request),
        };

        let mut request = request?;
        authenticate(state, &mut request).await?;

        Ok(request)
    })
}

fn request_from_read(
    state: &FHIRHttpState,
    read_request: &FHIRReadRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let read_request_url = state
        .api_url
        .join(&format!(
            "{}/{}",
            read_request.resource_type.as_ref(),
            read_request.id
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("Read request".to_string()))?;

    build_get(state, read_request_url)
}

fn request_from_compartment<'a>(
    state: &'a FHIRHttpState,
    compartment_request: &'a CompartmentRequest,
) -> Pin<Box<dyn Future<Output = Result<reqwest::Request, OperationOutcomeError>> + Send + 'a>> {
    Box::pin(async move {
        let compartment_url = state
            .api_url
            .join(&format!(
                "{}/{}",
                compartment_request.resource_type.as_ref(),
                compartment_request.id
            ))
            .map_err(|_| FHIRHTTPError::UrlParseError("Compartment request".to_string()))?;

        let compartment_state = FHIRHttpState {
            api_url: compartment_url,
            client: state.client.clone(),
            release: state.release,
            http_authentication_method: state.http_authentication_method.clone(),
        };

        fhir_request_to_http_request(&compartment_state, &compartment_request.request).await
    })
}

fn request_from_create(
    state: &FHIRHttpState,
    create_request: &FHIRCreateRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let create_request_url = state
        .api_url
        .join(create_request.resource_type.as_ref())
        .map_err(|_| FHIRHTTPError::UrlParseError("Create request".to_string()))?;

    let body = serialize_json(&create_request.resource)?;

    build_post(state, create_request_url, body)
}

fn request_from_patch(
    state: &FHIRHttpState,
    patch_request: &FHIRPatchRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let patch_request_url = state
        .api_url
        .join(&format!(
            "{}/{}",
            patch_request.resource_type.as_ref(),
            patch_request.id
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("Patch request".to_string()))?;

    let body = serde_json::to_string(&patch_request.patch).map_err(FHIRHTTPError::from)?;

    build_patch(state, patch_request_url, body)
}

fn request_from_transaction(
    state: &FHIRHttpState,
    transaction_request: &FHIRTransactionRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let body = serialize_json(&transaction_request.resource)?;

    build_post(state, state.api_url.clone(), body)
}

fn request_from_version_read(
    state: &FHIRHttpState,
    version_request: &FHIRVersionReadRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let version_request_url = state
        .api_url
        .join(&format!(
            "{}/{}/_history/{}",
            version_request.resource_type.as_ref(),
            version_request.id,
            version_request.version_id.as_ref(),
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("Version read request".to_string()))?;

    build_get(state, version_request_url)
}

fn request_from_capabilities(
    state: &FHIRHttpState,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let url = state
        .api_url
        .join("metadata")
        .map_err(|_| FHIRHTTPError::UrlParseError("Capabilities request".to_string()))?;

    build_get(state, url)
}

fn request_from_batch(
    state: &FHIRHttpState,
    batch_request: &FHIRBatchRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let body = serialize_json(&batch_request.resource)?;

    build_post(state, state.api_url.clone(), body)
}

fn request_from_update(
    state: &FHIRHttpState,
    update_request: &UpdateRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    match update_request {
        UpdateRequest::Instance(request) => request_from_update_instance(state, request),
        UpdateRequest::Conditional(request) => request_from_update_conditional(state, request),
    }
}

fn request_from_update_instance(
    state: &FHIRHttpState,
    update_request: &FHIRUpdateInstanceRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let update_request_url = state
        .api_url
        .join(&format!(
            "{}/{}",
            update_request.resource_type.as_ref(),
            update_request.id
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("Update request".to_string()))?;

    let body = serialize_json(&update_request.resource)?;

    build_put(state, update_request_url, body)
}

fn request_from_update_conditional(
    state: &FHIRHttpState,
    update_request: &FHIRConditionalUpdateRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join(update_request.resource_type.as_ref())
        .map_err(|_| FHIRHTTPError::UrlParseError("ConditionalUpdate request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &update_request.parameters);

    let body = serialize_json(&update_request.resource)?;

    build_put(state, request_url, body)
}

fn request_from_search(
    state: &FHIRHttpState,
    search_request: &SearchRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    match search_request {
        SearchRequest::Type(request) => request_from_search_type(state, request),
        SearchRequest::System(request) => request_from_search_system(state, request),
    }
}

fn request_from_search_type(
    state: &FHIRHttpState,
    search_request: &FHIRSearchTypeRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join(search_request.resource_type.as_ref())
        .map_err(|_| FHIRHTTPError::UrlParseError("SearchType request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &search_request.parameters);

    build_get(state, request_url)
}

fn request_from_search_system(
    state: &FHIRHttpState,
    search_request: &FHIRSearchSystemRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state.api_url.clone();

    fhir_parameter_to_query_parameters(&mut request_url, &search_request.parameters);

    build_get(state, request_url)
}

fn request_from_delete(
    state: &FHIRHttpState,
    delete_request: &DeleteRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    match delete_request {
        DeleteRequest::Instance(request) => request_from_delete_instance(state, request),
        DeleteRequest::Type(request) => request_from_delete_type(state, request),
        DeleteRequest::System(request) => request_from_delete_system(state, request),
    }
}

fn request_from_delete_instance(
    state: &FHIRHttpState,
    delete_request: &FHIRDeleteInstanceRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let delete_request_url = state
        .api_url
        .join(&format!(
            "{}/{}",
            delete_request.resource_type.as_ref(),
            delete_request.id
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("DeleteInstance request".to_string()))?;

    build_delete(state, delete_request_url)
}

fn request_from_delete_type(
    state: &FHIRHttpState,
    delete_request: &FHIRDeleteTypeRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join(delete_request.resource_type.as_ref())
        .map_err(|_| FHIRHTTPError::UrlParseError("DeleteType request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &delete_request.parameters);

    build_delete(state, request_url)
}

fn request_from_delete_system(
    state: &FHIRHttpState,
    delete_request: &FHIRDeleteSystemRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state.api_url.clone();

    fhir_parameter_to_query_parameters(&mut request_url, &delete_request.parameters);

    build_delete(state, request_url)
}

fn request_from_history(
    state: &FHIRHttpState,
    history_request: &HistoryRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    match history_request {
        HistoryRequest::Instance(request) => request_from_history_instance(state, request),
        HistoryRequest::Type(request) => request_from_history_type(state, request),
        HistoryRequest::System(request) => request_from_history_system(state, request),
    }
}

fn request_from_history_instance(
    state: &FHIRHttpState,
    history_request: &FHIRHistoryInstanceRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join(&format!(
            "{}/{}/_history",
            history_request.resource_type.as_ref(),
            history_request.id
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("HistoryInstance request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &history_request.parameters);

    build_get(state, request_url)
}

fn request_from_history_type(
    state: &FHIRHttpState,
    history_request: &FHIRHistoryTypeRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join(&format!(
            "{}/_history",
            history_request.resource_type.as_ref(),
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("HistoryType request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &history_request.parameters);

    build_get(state, request_url)
}

fn request_from_history_system(
    state: &FHIRHttpState,
    history_request: &FHIRHistorySystemRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let mut request_url = state
        .api_url
        .join("_history")
        .map_err(|_| FHIRHTTPError::UrlParseError("HistorySystem request".to_string()))?;

    fhir_parameter_to_query_parameters(&mut request_url, &history_request.parameters);

    build_get(state, request_url)
}

fn request_from_invocation(
    state: &FHIRHttpState,
    invocation_request: &InvocationRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    match invocation_request {
        InvocationRequest::Instance(request) => request_from_invocation_instance(state, request),
        InvocationRequest::Type(request) => request_from_invocation_type(state, request),
        InvocationRequest::System(request) => request_from_invocation_system(state, request),
    }
}

fn request_from_invocation_instance(
    state: &FHIRHttpState,
    invocation_request: &FHIRInvokeInstanceRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let request_url = state
        .api_url
        .join(&format!(
            "{}/{}/${}",
            invocation_request.resource_type.as_ref(),
            invocation_request.id,
            invocation_request.operation.name(),
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("InvokeInstance request".to_string()))?;

    let body = serialize_json(&invocation_request.parameters)?;

    build_post(state, request_url, body)
}

fn request_from_invocation_type(
    state: &FHIRHttpState,
    invocation_request: &FHIRInvokeTypeRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let request_url = state
        .api_url
        .join(&format!(
            "{}/${}",
            invocation_request.resource_type.as_ref(),
            invocation_request.operation.name(),
        ))
        .map_err(|_| FHIRHTTPError::UrlParseError("InvokeType request".to_string()))?;

    let body = serialize_json(&invocation_request.parameters)?;

    build_post(state, request_url, body)
}

fn request_from_invocation_system(
    state: &FHIRHttpState,
    invocation_request: &FHIRInvokeSystemRequest,
) -> Result<reqwest::Request, OperationOutcomeError> {
    let request_url = state
        .api_url
        .join(&format!("${}", invocation_request.operation.name()))
        .map_err(|_| FHIRHTTPError::UrlParseError("InvokeSystem request".to_string()))?;

    let body = serialize_json(&invocation_request.parameters)?;

    build_post(state, request_url, body)
}

#[derive(Clone, Copy)]
enum FHIRResponseRequest<'a> {
    Read,
    Create,
    Patch,
    Transaction,
    VersionRead,
    Update(&'a UpdateRequest),
    Delete(&'a DeleteRequest),
    Capabilities,
    Search(&'a SearchRequest),
    History(&'a HistoryRequest),
    Invocation(&'a InvocationRequest),
    Batch,
}

impl<'a> FHIRResponseRequest<'a> {
    const fn response_request(request: &'a FHIRRequest) -> Self {
        match request {
            FHIRRequest::Compartment(request) => Self::response_request(&request.request),
            FHIRRequest::Read(_) => Self::Read,
            FHIRRequest::Create(_) => Self::Create,
            FHIRRequest::Patch(_) => Self::Patch,
            FHIRRequest::Transaction(_) => Self::Transaction,
            FHIRRequest::VersionRead(_) => Self::VersionRead,
            FHIRRequest::Update(request) => Self::Update(request),
            FHIRRequest::Delete(request) => Self::Delete(request),
            FHIRRequest::Capabilities => Self::Capabilities,
            FHIRRequest::Search(request) => Self::Search(request),
            FHIRRequest::History(request) => Self::History(request),
            FHIRRequest::Invocation(request) => Self::Invocation(request),
            FHIRRequest::Batch(_) => Self::Batch,
        }
    }
}

fn http_response_to_fhir_response<'a>(
    release: FHIRRelease,
    fhir_request: &'a FHIRRequest,
    response: reqwest::Response,
) -> Pin<Box<dyn Future<Output = Result<FHIRResponse, OperationOutcomeError>> + Send + 'a>> {
    Box::pin(async move {
        // Any request may be taken on asynchronously (the FHIR Asynchronous
        // Request Pattern): `202 Accepted` and the status URL to poll.
        if response.status() == StatusCode::ACCEPTED
            && let Some(content_location) = response
                .headers()
                .get(header::CONTENT_LOCATION)
                .and_then(|value| value.to_str().ok())
        {
            return Ok(FHIRResponse::Accepted(FHIRAcceptedResponse {
                content_location: content_location.to_string(),
            }));
        }

        let response_request = FHIRResponseRequest::response_request(fhir_request);
        let status = response.status();
        let body = read_response(release, response).await?;

        build_response(release, &response_request, status, &body)
    })
}

/// An error for a failed response: the issues of the `OperationOutcome`
/// of `release` it answered with, if it did.
fn check_for_errors(
    release: FHIRRelease,
    status: reqwest::StatusCode,
    body: Option<&[u8]>,
) -> Result<(), OperationOutcomeError> {
    if !status.is_success() {
        if let Some(body) = body
            && let Ok(outcome) = release.parse(AnyResourceType::OperationOutcome, body)
            && let Some(issues) = outcome.outcome_issues()
        {
            return Err(OperationOutcomeError::new(None, issues.to_vec()));
        }

        return Err(OperationOutcomeError::error(
            IssueType::exception(),
            format!("HTTP returned error '{status}'."),
        ));
    }
    Ok(())
}

async fn read_response(
    release: FHIRRelease,
    response: reqwest::Response,
) -> Result<bytes::Bytes, OperationOutcomeError> {
    let status = response.status();

    let body = response
        .bytes()
        .await
        .map_err(FHIRHTTPError::ReqwestError)?;

    check_for_errors(release, status, Some(&body))?;

    Ok(body)
}

fn build_response(
    release: FHIRRelease,
    request: &FHIRResponseRequest<'_>,
    status: StatusCode,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    match request {
        FHIRResponseRequest::Read => build_read_response(release, body),
        FHIRResponseRequest::Create => build_create_response(release, body),
        FHIRResponseRequest::Patch => build_patch_response(release, body),
        FHIRResponseRequest::Transaction => build_transaction_response(release, body),
        FHIRResponseRequest::VersionRead => build_version_read_response(release, body),
        FHIRResponseRequest::Update(request) => {
            build_update_response(release, request, status, body)
        }
        FHIRResponseRequest::Delete(request) => build_delete_response(release, request, body),
        FHIRResponseRequest::Capabilities => build_capabilities_response(release, body),
        FHIRResponseRequest::Search(request) => build_search_response(release, request, body),
        FHIRResponseRequest::History(request) => build_history_response(release, request, body),
        FHIRResponseRequest::Invocation(request) => {
            build_invocation_response(release, request, body)
        }
        FHIRResponseRequest::Batch => build_batch_response(release, body),
    }
}

/// Reads `body` as a `Bundle` of the release the API serves.
fn deserialize_bundle(release: FHIRRelease, body: &[u8]) -> Result<Bundle, OperationOutcomeError> {
    release
        .parse_as(body)
        .map_err(FHIRHTTPError::from)
        .map_err(Into::into)
}

/// Reads `body` as a resource of the release the API serves.
fn deserialize_resource(
    release: FHIRRelease,
    body: &[u8],
) -> Result<Resource, OperationOutcomeError> {
    release
        .parse_any_type(body)
        .map_err(FHIRHTTPError::from)
        .map_err(Into::into)
}

fn build_read_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::Read(FHIRReadResponse {
        resource: Some(deserialize_resource(release, body)?),
    }))
}

fn build_create_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::Create(FHIRCreateResponse {
        resource: deserialize_resource(release, body)?,
    }))
}

fn build_patch_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::Patch(FHIRPatchResponse {
        resource: deserialize_resource(release, body)?,
    }))
}

fn build_transaction_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::Transaction(
        request::FHIRTransactionResponse {
            resource: deserialize_bundle(release, body)?,
        },
    ))
}

fn build_batch_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::Batch(FHIRBatchResponse {
        resource: deserialize_bundle(release, body)?,
    }))
}

fn build_version_read_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    Ok(FHIRResponse::VersionRead(
        request::FHIRVersionReadResponse {
            resource: deserialize_resource(release, body)?,
        },
    ))
}

/// An update that created the resource (`201 Created`) answers as a create,
/// as it does inside the server.
fn build_update_response(
    release: FHIRRelease,
    _request: &UpdateRequest,
    status: StatusCode,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    let resource = deserialize_resource(release, body)?;
    Ok(if status == StatusCode::CREATED {
        FHIRResponse::Create(FHIRCreateResponse { resource })
    } else {
        FHIRResponse::Update(request::FHIRUpdateResponse { resource })
    })
}

fn build_capabilities_response(
    release: FHIRRelease,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    let capabilities = release
        .parse(AnyResourceType::CapabilityStatement, body)
        .map_err(FHIRHTTPError::from)?;
    Ok(FHIRResponse::Capabilities(
        request::FHIRCapabilitiesResponse { capabilities },
    ))
}

fn build_search_response(
    release: FHIRRelease,
    request: &SearchRequest,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    let bundle = deserialize_bundle(release, body)?;

    match request {
        SearchRequest::Type(_) => Ok(FHIRResponse::Search(SearchResponse::Type(
            request::FHIRSearchTypeResponse { bundle },
        ))),
        SearchRequest::System(_) => Ok(FHIRResponse::Search(SearchResponse::System(
            request::FHIRSearchSystemResponse { bundle },
        ))),
    }
}

fn build_delete_response(
    release: FHIRRelease,
    request: &DeleteRequest,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    match request {
        DeleteRequest::Instance(_) => Ok(FHIRResponse::Delete(DeleteResponse::Instance(Box::new(
            request::FHIRDeleteInstanceResponse {
                resource: deserialize_resource(release, body)?,
            },
        )))),

        DeleteRequest::Type(_) => Ok(FHIRResponse::Delete(DeleteResponse::Type(
            request::FHIRDeleteTypeResponse {},
        ))),

        DeleteRequest::System(_) => Ok(FHIRResponse::Delete(DeleteResponse::System(
            request::FHIRDeleteSystemResponse {},
        ))),
    }
}

fn build_history_response(
    release: FHIRRelease,
    request: &HistoryRequest,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    let bundle = deserialize_bundle(release, body)?;

    match request {
        HistoryRequest::Instance(_) => Ok(FHIRResponse::History(HistoryResponse::Instance(
            request::FHIRHistoryInstanceResponse { bundle },
        ))),
        HistoryRequest::Type(_) => Ok(FHIRResponse::History(HistoryResponse::Type(
            request::FHIRHistoryTypeResponse { bundle },
        ))),
        HistoryRequest::System(_) => Ok(FHIRResponse::History(HistoryResponse::System(
            request::FHIRHistorySystemResponse { bundle },
        ))),
    }
}

fn build_invocation_response(
    release: FHIRRelease,
    request: &InvocationRequest,
    body: &[u8],
) -> Result<FHIRResponse, OperationOutcomeError> {
    let resource = deserialize_resource(release, body)?;

    match request {
        InvocationRequest::Instance(_) => Ok(FHIRResponse::Invoke(InvokeResponse::Instance(
            request::FHIRInvokeInstanceResponse { resource },
        ))),
        InvocationRequest::Type(_) => Ok(FHIRResponse::Invoke(InvokeResponse::Type(
            request::FHIRInvokeTypeResponse { resource },
        ))),
        InvocationRequest::System(_) => Ok(FHIRResponse::Invoke(InvokeResponse::System(
            request::FHIRInvokeSystemResponse { resource },
        ))),
    }
}

impl<CTX: 'static + Send + Sync + Debug + HttpRequestHeaders> FHIRHttpClient<CTX> {
    #[must_use]
    pub fn new(state: FHIRHttpState) -> Self {
        FHIRHttpClient {
            state,
            _ctx: PhantomData,
        }
    }

    /// Builds and sends a FHIR interaction, returning the raw response.
    async fn execute(
        &self,
        ctx: &CTX,
        request: &FHIRRequest,
    ) -> Result<reqwest::Response, OperationOutcomeError> {
        let mut http_request = fhir_request_to_http_request(&self.state, request).await?;
        apply_request_headers(ctx, &mut http_request);

        Ok(self
            .state
            .client
            .execute(http_request)
            .await
            .map_err(FHIRHTTPError::ReqwestError)?)
    }
}

/// Applies the caller's headers to a built request. Applied last so a
/// caller-supplied header takes precedence over the configured authentication
/// and the default `Accept`/`Content-Type`. `insert` replaces rather than
/// appends, so a repeated name overwrites instead of stacking values.
fn apply_request_headers<CTX: HttpRequestHeaders>(ctx: &CTX, request: &mut Request) {
    if let Some(headers) = ctx.request_headers() {
        let request_headers = request.headers_mut();
        for (name, value) in headers {
            request_headers.insert(name, value.clone());
        }
    }
}

/// The status and headers of an HTTP response.
#[derive(Debug, Clone)]
pub struct HttpResponseMetadata {
    pub status: StatusCode,
    pub headers: HeaderMap,
}

impl HttpResponseMetadata {
    fn of(response: &reqwest::Response) -> Self {
        HttpResponseMetadata {
            status: response.status(),
            headers: response.headers().clone(),
        }
    }
}

/// What a FHIR client over HTTP offers beyond [`FHIRClient`]: the status and
/// headers of a response, and requests outside the FHIR interactions.
pub trait FHIRHttpExchange<CTX>: FHIRClient<CTX, OperationOutcomeError> {
    /// Sends a FHIR interaction as [`FHIRClient::request`] does, also
    /// returning the status and headers of its response, or `None` when no
    /// response arrived.
    fn request_with_metadata(
        &self,
        ctx: CTX,
        request: FHIRRequest,
    ) -> impl Future<
        Output = (
            Option<HttpResponseMetadata>,
            Result<FHIRResponse, OperationOutcomeError>,
        ),
    > + Send;

    /// Sends a request that is not a FHIR interaction, such as a poll of an
    /// asynchronous request's status URL, to `url`: absolute, or relative to
    /// the FHIR base URL. A non-success status is a response like any other,
    /// not an error. The configured authentication is sent only to the FHIR
    /// base URL's origin, so a URL taken from a response cannot carry the
    /// credentials elsewhere.
    ///
    /// # Errors
    ///
    /// Returns an [`OperationOutcomeError`](struct@OperationOutcomeError) if the URL is invalid or no
    /// response arrived.
    fn send(
        &self,
        ctx: CTX,
        method: Method,
        url: &str,
    ) -> impl Future<Output = Result<(HttpResponseMetadata, bytes::Bytes), OperationOutcomeError>> + Send;
}

impl<CTX: 'static + Send + Sync + Debug + HttpRequestHeaders> FHIRHttpExchange<CTX>
    for FHIRHttpClient<CTX>
{
    async fn request_with_metadata(
        &self,
        ctx: CTX,
        request: FHIRRequest,
    ) -> (
        Option<HttpResponseMetadata>,
        Result<FHIRResponse, OperationOutcomeError>,
    ) {
        match self.execute(&ctx, &request).await {
            Ok(response) => (
                Some(HttpResponseMetadata::of(&response)),
                http_response_to_fhir_response(self.state.release, &request, response).await,
            ),
            Err(error) => (None, Err(error)),
        }
    }

    async fn send(
        &self,
        ctx: CTX,
        method: Method,
        url: &str,
    ) -> Result<(HttpResponseMetadata, bytes::Bytes), OperationOutcomeError> {
        // `join` resolves a relative URL against the base, and returns an
        // absolute one as it is.
        let url = self
            .state
            .api_url
            .join(url)
            .map_err(|_| FHIRHTTPError::UrlParseError(url.to_string()))?;
        let same_origin = url.origin() == self.state.api_url.origin();

        let mut http_request = build_request(self.state.client.request(method, url))?;
        if same_origin {
            authenticate(&self.state, &mut http_request).await?;
        }
        apply_request_headers(&ctx, &mut http_request);

        let response = self
            .state
            .client
            .execute(http_request)
            .await
            .map_err(FHIRHTTPError::ReqwestError)?;
        let metadata = HttpResponseMetadata::of(&response);
        let body = response
            .bytes()
            .await
            .map_err(FHIRHTTPError::ReqwestError)?;

        Ok((metadata, body))
    }
}

impl<CTX: 'static + Send + Sync + Debug + HttpRequestHeaders> FHIRClient<CTX, OperationOutcomeError>
    for FHIRHttpClient<CTX>
{
    async fn request(
        &self,
        ctx: CTX,
        request: FHIRRequest,
    ) -> Result<FHIRResponse, OperationOutcomeError> {
        let response = self.execute(&ctx, &request).await?;

        http_response_to_fhir_response(self.state.release, &request, response).await
    }

    async fn capabilities(&self, ctx: CTX) -> Result<Resource, OperationOutcomeError> {
        match self.request(ctx, FHIRRequest::Capabilities).await? {
            FHIRResponse::Capabilities(response) => Ok(response.capabilities),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn search_system(
        &self,
        ctx: CTX,
        parameters: crate::ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request =
            FHIRRequest::Search(SearchRequest::System(request::FHIRSearchSystemRequest {
                parameters,
            }));
        match self.request(ctx, request).await? {
            FHIRResponse::Search(SearchResponse::System(response)) => Ok(response.bundle),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn search_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: crate::ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Search(SearchRequest::Type(request::FHIRSearchTypeRequest {
            resource_type,
            parameters,
        }));
        match self.request(ctx, request).await? {
            FHIRResponse::Search(SearchResponse::Type(response)) => Ok(response.bundle),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn create(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Create(request::FHIRCreateRequest {
            resource_type,
            resource,
        });
        match self.request(ctx, request).await? {
            FHIRResponse::Create(response) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn update(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Update(UpdateRequest::Instance(
            request::FHIRUpdateInstanceRequest {
                resource_type,
                id,
                resource,
            },
        ));
        match self.request(ctx, request).await? {
            // An update that created the resource answers as a create.
            FHIRResponse::Create(FHIRCreateResponse { resource })
            | FHIRResponse::Update(request::FHIRUpdateResponse { resource }) => Ok(resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn conditional_update(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: crate::ParsedParameters,
        resource: Resource,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Update(UpdateRequest::Conditional(
            request::FHIRConditionalUpdateRequest {
                resource_type,
                parameters,
                resource,
            },
        ));
        match self.request(ctx, request).await? {
            // An update that created the resource answers as a create.
            FHIRResponse::Create(FHIRCreateResponse { resource })
            | FHIRResponse::Update(request::FHIRUpdateResponse { resource }) => Ok(resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn patch(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        patch: json_patch::Patch,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Patch(request::FHIRPatchRequest {
            resource_type,
            id,
            patch,
        });
        match self.request(ctx, request).await? {
            FHIRResponse::Patch(response) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn read(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
    ) -> Result<Option<Resource>, OperationOutcomeError> {
        let request = FHIRRequest::Read(request::FHIRReadRequest { resource_type, id });
        match self.request(ctx, request).await? {
            FHIRResponse::Read(response) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn vread(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        version_id: String,
    ) -> Result<Option<Resource>, OperationOutcomeError> {
        let request = FHIRRequest::VersionRead(request::FHIRVersionReadRequest {
            resource_type,
            id,
            version_id: VersionId::new(version_id),
        });
        match self.request(ctx, request).await? {
            FHIRResponse::VersionRead(response) => Ok(Some(response.resource)),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn delete_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
    ) -> Result<(), OperationOutcomeError> {
        let request = FHIRRequest::Delete(DeleteRequest::Instance(
            request::FHIRDeleteInstanceRequest { resource_type, id },
        ));
        match self.request(ctx, request).await? {
            FHIRResponse::Delete(_) => Ok(()),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn delete_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: crate::ParsedParameters,
    ) -> Result<(), OperationOutcomeError> {
        let request = FHIRRequest::Delete(DeleteRequest::Type(request::FHIRDeleteTypeRequest {
            resource_type,
            parameters,
        }));
        match self.request(ctx, request).await? {
            FHIRResponse::Delete(_) => Ok(()),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn delete_system(
        &self,
        ctx: CTX,
        parameters: crate::ParsedParameters,
    ) -> Result<(), OperationOutcomeError> {
        let request =
            FHIRRequest::Delete(DeleteRequest::System(request::FHIRDeleteSystemRequest {
                parameters,
            }));
        match self.request(ctx, request).await? {
            FHIRResponse::Delete(_) => Ok(()),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn history_system(
        &self,
        ctx: CTX,
        parameters: crate::ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request =
            FHIRRequest::History(HistoryRequest::System(request::FHIRHistorySystemRequest {
                parameters,
            }));
        match self.request(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::System(response)) => Ok(response.bundle),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn history_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        parameters: crate::ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::History(HistoryRequest::Type(request::FHIRHistoryTypeRequest {
            resource_type,
            parameters,
        }));
        match self.request(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::Type(response)) => Ok(response.bundle),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn history_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        parameters: crate::ParsedParameters,
    ) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::History(HistoryRequest::Instance(
            request::FHIRHistoryInstanceRequest {
                resource_type,
                id,
                parameters,
            },
        ));
        match self.request(ctx, request).await? {
            FHIRResponse::History(HistoryResponse::Instance(response)) => Ok(response.bundle),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_instance(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        id: String,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Invocation(InvocationRequest::Instance(
            request::FHIRInvokeInstanceRequest {
                resource_type,
                id,
                operation: Operation::new(&operation),
                parameters,
            },
        ));
        match self.request(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::Instance(response)) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_type(
        &self,
        ctx: CTX,
        resource_type: AnyResourceType,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request =
            FHIRRequest::Invocation(InvocationRequest::Type(request::FHIRInvokeTypeRequest {
                resource_type,
                operation: Operation::new(&operation),
                parameters,
            }));
        match self.request(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::Type(response)) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn invoke_system(
        &self,
        ctx: CTX,
        operation: String,
        parameters: Parameters,
    ) -> Result<Resource, OperationOutcomeError> {
        let request = FHIRRequest::Invocation(InvocationRequest::System(
            request::FHIRInvokeSystemRequest {
                operation: Operation::new(&operation),
                parameters,
            },
        ));
        match self.request(ctx, request).await? {
            FHIRResponse::Invoke(InvokeResponse::System(response)) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn transaction(&self, ctx: CTX, bundle: Bundle) -> Result<Bundle, OperationOutcomeError> {
        let request =
            FHIRRequest::Transaction(request::FHIRTransactionRequest { resource: bundle });
        match self.request(ctx, request).await? {
            FHIRResponse::Transaction(response) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }

    async fn batch(&self, ctx: CTX, bundle: Bundle) -> Result<Bundle, OperationOutcomeError> {
        let request = FHIRRequest::Batch(request::FHIRBatchRequest { resource: bundle });
        match self.request(ctx, request).await? {
            FHIRResponse::Batch(response) => Ok(response.resource),
            _ => Err(FHIRHTTPError::UnexpectedResponse.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::r4::generated::resources::Patient;

    const PATIENT: &str = r#"{"resourceType":"Patient","id":"p1"}"#;

    /// A client of a server that answers every request with `status` and a
    /// Patient.
    async fn client_answered(status: StatusCode) -> FHIRHttpClient<()> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let app = axum::Router::new().fallback(move || async move { (status, PATIENT) });
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        FHIRHttpClient::new(FHIRHttpState::new(&url, FHIRRelease::R4, None).unwrap())
    }

    fn patient() -> Resource {
        FHIRRelease::R4.parse_any_type(PATIENT.as_bytes()).unwrap()
    }

    fn update_request() -> FHIRRequest {
        FHIRRequest::Update(UpdateRequest::Instance(FHIRUpdateInstanceRequest {
            resource_type: AnyResourceType::Patient,
            id: "p1".to_string(),
            resource: patient(),
        }))
    }

    fn is_patient_p1(resource: &Resource) -> bool {
        matches!(resource, Resource::R4(r4::Resource::Patient(Patient { id: Some(id), .. })) if id == "p1")
    }

    #[tokio::test]
    async fn update_answered_created_is_a_create() {
        let client = client_answered(StatusCode::CREATED).await;
        let response = client.request((), update_request()).await.unwrap();
        assert!(matches!(response, FHIRResponse::Create(_)));
    }

    #[tokio::test]
    async fn update_answered_ok_is_an_update() {
        let client = client_answered(StatusCode::OK).await;
        let response = client.request((), update_request()).await.unwrap();
        assert!(matches!(response, FHIRResponse::Update(_)));
    }

    #[tokio::test]
    async fn update_and_conditional_update_return_a_created_resource() {
        let client = client_answered(StatusCode::CREATED).await;
        let updated = client
            .update((), AnyResourceType::Patient, "p1".to_string(), patient())
            .await
            .unwrap();
        assert!(is_patient_p1(&updated));

        let updated = client
            .conditional_update(
                (),
                AnyResourceType::Patient,
                ParsedParameters::new(vec![]),
                patient(),
            )
            .await
            .unwrap();
        assert!(is_patient_p1(&updated));
    }
}
