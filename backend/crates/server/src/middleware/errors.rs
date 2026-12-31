use crate::{
    extract::path_tenant::TenantIdentifier,
    services::ServerState,
    tenants::{read_tenant, tenant_name},
    ui::pages::error::error_html,
};
use axum::{
    extract::{OriginalUri, Request, State},
    http::{HeaderName, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::Cached;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_repository::Repository;
use maud::html;
use std::sync::Arc;

/// The header that carries the request id the server assigns (or the client sent).
pub const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Logs the error a response carries: at error level when the server failed
/// (5xx), at warn for a feature it does not implement (501) and at debug
/// when it rejected the request. The error's Debug output has the issues,
/// origin, context trail, source chain and backtrace. Of the request it logs
/// the method and the path: a query string holds what the caller searched
/// for, or a code from an emailed link, and error events leave the server.
pub async fn log_operationoutcome_errors(request: Request, next: Next) -> Response {
    // The request is consumed before we know whether it failed. These are
    // reference-count bumps, not copies. The original URI still has the
    // `/w/{tenant}` prefix the nested router strips.
    let method = request.method().clone();
    let uri = request
        .extensions()
        .get::<OriginalUri>()
        .map_or_else(|| request.uri().clone(), |original| original.0.clone());
    let request_id = request.headers().get(&REQUEST_ID_HEADER).cloned();

    let response = next.run(request).await;

    if let Some(error) = response.extensions().get::<Arc<OperationOutcomeError>>() {
        let request_id = request_id
            .as_ref()
            .and_then(|id| id.to_str().ok())
            .unwrap_or("");
        let status = response.status();
        let path = uri.path();
        if status == StatusCode::NOT_IMPLEMENTED {
            tracing::warn!(%method, path, request_id, origin = %error.origin(), ?error, "request unsupported");
        } else if status.is_server_error() {
            tracing::error!(%method, path, request_id, origin = %error.origin(), ?error, "request failed");
        } else {
            tracing::debug!(%method, path, request_id, origin = %error.origin(), ?error, "request rejected");
        }
    }

    response
}

/// Answers an `OperationOutcomeError` as an HTML error page when the client
/// accepts HTML, otherwise as the FHIR `OperationOutcome` JSON.
///
/// The tenant is read only to render the page, which shows its name: this
/// runs on every request under `/w/{tenant}`. Whether the tenant exists is
/// answered by what runs inside (authentication, the project's row, a page's
/// own `TenantContext`).
pub async fn operation_outcome_error_handle<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    request: Request,
    next: Next,
) -> Response {
    let accepts_html = request
        .headers()
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|accept| accept.contains("text/html"));

    let mut response = next.run(request).await;

    let error = response
        .extensions()
        .get::<Arc<OperationOutcomeError>>()
        .cloned();

    if let Some(err) = error {
        if accepts_html {
            let (parts, _) = response.into_parts();

            // None for a tenant that is not found: the page then names the
            // id from the URL under the default logo.
            let branding = read_tenant(state.as_ref(), &tenant)
                .await
                .ok()
                .map(|tenant| tenant_name(&tenant));

            let outcome = err.outcome();
            let issue = outcome.issue.first();
            let body_html = error_html(
                &tenant,
                &html! {
                    div class="text-xl font-semibold text-error" {
                       (issue.and_then(|i| i.code.as_str())
                            .unwrap_or("UNKNOWN_ERROR").to_ascii_uppercase())
                    }
                    div class="text-sm text-error" {
                        (issue.and_then(|i| i.diagnostics.as_ref())
                            .and_then(|d| d.value.as_deref())
                            .unwrap_or("An unexpected error occurred."))
                    }
                },
                branding.as_ref(),
            );
            let mut html_response = body_html.into_response();
            let status_mut = html_response.status_mut();
            *status_mut = parts.status;
            let headers_mut = html_response.headers_mut();
            *headers_mut = parts.headers;

            headers_mut.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("text/html; charset=utf-8"),
            );

            html_response
        } else {
            response.headers_mut().insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("application/fhir+json"),
            );
            response
        }
    } else {
        response
    }
}
