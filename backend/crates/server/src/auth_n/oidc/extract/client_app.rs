use std::sync::Arc;

use crate::{
    auth_n::oidc::{
        error::{OIDCError, OIDCErrorCode},
        hardcoded_clients::get_hardcoded_clients,
        middleware::OIDCParameters,
    },
    extract::path_tenant::{ProjectIdentifier, TenantIdentifier},
    fhir_client::ServerCTX,
    project_version::project_fhir_version,
    services::ServerState,
};
use axum::{
    Extension, RequestPartsExt,
    extract::FromRequestParts,
    http::request::Parts,
    response::{IntoResponse, Response},
};
use axum_extra::extract::Cached;
use haste_fhir_client::FHIRClient;
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::shared::generated::resources::ClientApplication;

use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::Repository;

pub async fn find_client_app<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    state: &ServerState<Repo, Search, Terminology>,
    tenant: TenantId,
    project: ProjectId,
    client_id: String,
) -> Result<ClientApplication, OIDCError> {
    let hardcoded_clients = get_hardcoded_clients(&state.config);

    if let Some(client) = hardcoded_clients
        .into_iter()
        .find(|client| client.id.as_ref() == Some(&client_id))
    {
        Ok(client)
    } else {
        // An unknown client, or project, is a failed client authentication,
        // not a server fault.
        let not_retrieved = |e: haste_fhir_operation_error::OperationOutcomeError| {
            let unknown =
                e.outcome().issue.first().is_some_and(|issue| {
                    matches!(issue.code.as_str(), Some("not-found" | "deleted"))
                });

            if unknown {
                OIDCError::new(
                    OIDCErrorCode::InvalidClient,
                    Some("Client application not found".to_string()),
                    None,
                )
            } else {
                OIDCError::new(
                    OIDCErrorCode::ServerError,
                    Some("Failed to retrieve client application.".to_string()),
                    None,
                )
            }
        };

        let fhir_version = project_fhir_version(state.repo.as_ref(), &tenant, &project)
            .await
            .map_err(not_retrieved)?;
        // Nothing of a project the server does not serve is read, so it has
        // no client either.
        if state.config.fhir.check_served(&fhir_version).is_err() {
            return Err(OIDCError::new(
                OIDCErrorCode::InvalidRequest,
                Some(format!(
                    "Project '{project}' is FHIR {fhir_version}, which this server does not serve."
                )),
                None,
            ));
        }
        let client_app = state
            .fhir_client
            .read(
                Arc::new(ServerCTX::system(
                    tenant,
                    project,
                    fhir_version,
                    state.fhir_client.clone(),
                    state.rate_limit.clone(),
                )),
                AnyResourceType::ClientApplication,
                client_id,
            )
            .await
            .map_err(not_retrieved)?;

        if let Some(client_app) =
            client_app.and_then(|resource| ClientApplication::try_from(resource).ok())
        {
            Ok(client_app)
        } else {
            Err(OIDCError::new(
                OIDCErrorCode::InvalidClient,
                Some("Client application not found".to_string()),
                None,
            ))
        }
    }
}

#[allow(unused)]
pub struct OIDCClientApplication(pub ClientApplication);

impl<Repo, Search, Terminology> FromRequestParts<Arc<ServerState<Repo, Search, Terminology>>>
    for OIDCClientApplication
where
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<ServerState<Repo, Search, Terminology>>,
    ) -> Result<Self, Self::Rejection> {
        let Extension(oidc_params) = parts
            .extract::<Extension<OIDCParameters>>()
            .await
            .map_err(|err| err.into_response())?;

        let Cached(TenantIdentifier { tenant }) =
            Cached::<TenantIdentifier>::from_request_parts(parts, state)
                .await
                .map_err(|err| err.into_response())?;

        let Cached(ProjectIdentifier { project }) =
            Cached::<ProjectIdentifier>::from_request_parts(parts, state)
                .await
                .map_err(|err| err.into_response())?;

        let client_app = find_client_app(
            state,
            tenant,
            project,
            oidc_params
                .parameters
                .get("client_id")
                .cloned()
                .unwrap_or_default(),
        )
        .await
        .map_err(|err| err.into_response())?;

        Ok(OIDCClientApplication(client_app))
    }
}
