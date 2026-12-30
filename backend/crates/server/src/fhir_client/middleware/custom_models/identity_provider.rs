//! Checks the endpoints of an `IdentityProvider` the server itself requests
//! as it is written, so a URL it will not request shows up on the write
//! rather than as a failed login later.

use crate::{
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{Backend, Middleware, Next, Output},
    },
    safe_fetch::{Reach, url_within},
};
use haste_fhir_client::request::{FHIRRequest, UpdateRequest};
use haste_fhir_model::{
    Resource, shared::generated::resources::IdentityProvider, terminology::IssueType,
};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;

/// The token endpoint and the JWKS URI must be URLs within `reach`. Whether
/// a host is public is checked when it is requested, since what a name
/// resolves to can change. The authorization endpoint is the browser's to
/// visit, and the server requests no other.
fn validate(provider: &IdentityProvider, reach: Reach) -> Result<(), OperationOutcomeError> {
    let Some(oidc) = &provider.oidc else {
        return Ok(());
    };
    let endpoints = [
        ("token_endpoint", oidc.token_endpoint.value.as_deref()),
        (
            "jwks_uri",
            oidc.jwks_uri.as_ref().and_then(|uri| uri.value.as_deref()),
        ),
    ];

    for (name, url) in endpoints {
        let Some(url) = url else {
            continue;
        };
        url_within(url, reach).map_err(|error| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                format!("IdentityProvider.oidc.{name} cannot be used: {error}."),
            )
        })?;
    }

    Ok(())
}

/// Refuses an `IdentityProvider` with an endpoint the server would not
/// request. Every write reaches it as a create or an update: its lane runs a
/// PATCH as an update first (`PatchAsUpdate`), and a bundle's entries arrive
/// one by one.
pub struct IdentityProviderValidation;

impl<B: Backend> Middleware<B> for IdentityProviderValidation {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        let written = match &request {
            FHIRRequest::Create(create) => Some(&create.resource),
            FHIRRequest::Update(UpdateRequest::Instance(update)) => Some(&update.resource),
            FHIRRequest::Update(UpdateRequest::Conditional(update)) => Some(&update.resource),
            _ => None,
        };

        if let Some(provider) = written.and_then(Resource::as_version_agnostic::<IdentityProvider>)
            && let Err(error) = validate(provider, state.config.security.identity_provider_urls)
        {
            return Box::pin(std::future::ready(Err(error)));
        }

        next.run(state, ctx, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::FHIRRelease;

    fn provider(token_endpoint: &str, jwks_uri: &str) -> Resource {
        FHIRRelease::R4
            .parse_any_type(
                format!(
                    r#"{{"resourceType":"IdentityProvider","name":"p","status":"active","accessType":"oidc","oidc":{{"authorization_endpoint":"http://localhost/authorize","token_endpoint":"{token_endpoint}","jwks_uri":"{jwks_uri}","client":{{"clientId":"c"}}}}}}"#
                )
                .as_bytes(),
            )
            .expect("an IdentityProvider")
    }

    fn refused(token_endpoint: &str, jwks_uri: &str, reach: Reach) -> Option<String> {
        let provider = provider(token_endpoint, jwks_uri);
        let provider = provider
            .as_version_agnostic::<IdentityProvider>()
            .expect("it is one");
        validate(provider, reach).err().map(|error| {
            error.outcome().issue[0]
                .diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.value.clone())
                .unwrap_or_default()
        })
    }

    const PUBLIC: (&str, &str) = (
        "https://idp.example.com/token",
        "https://idp.example.com/jwks",
    );

    #[test]
    fn public_https_endpoints_are_accepted() {
        assert_eq!(refused(PUBLIC.0, PUBLIC.1, Reach::PublicHttps), None);
        assert_eq!(refused(PUBLIC.0, PUBLIC.1, Reach::Any), None);
    }

    #[test]
    fn an_endpoint_that_is_not_https_is_refused_by_name() {
        for url in [
            "http://idp.example.com/x",
            "https://user:pw@idp.example.com/x",
            "file:///etc/passwd",
            "x",
        ] {
            assert!(
                refused(url, PUBLIC.1, Reach::PublicHttps)
                    .is_some_and(|message| message.starts_with(
                        "IdentityProvider.oidc.token_endpoint cannot be used: not an https URL"
                    )),
                "{url}"
            );
            assert!(
                refused(PUBLIC.0, url, Reach::PublicHttps)
                    .is_some_and(|message| message.starts_with(
                        "IdentityProvider.oidc.jwks_uri cannot be used: not an https URL"
                    )),
                "{url}"
            );
        }
    }

    #[test]
    fn an_address_inside_a_network_is_refused() {
        assert_eq!(
            refused(
                "https://169.254.169.254/token",
                PUBLIC.1,
                Reach::PublicHttps
            )
            .as_deref(),
            Some(
                "IdentityProvider.oidc.token_endpoint cannot be used: the host resolves to an \
                 address that is not public."
            )
        );
        assert_eq!(
            refused("https://169.254.169.254/token", PUBLIC.1, Reach::Any),
            None
        );
    }

    #[test]
    fn a_deployment_that_takes_any_url_takes_http() {
        assert_eq!(
            refused(
                "http://keycloak:8080/token",
                "http://127.0.0.1:8080/jwks",
                Reach::Any
            ),
            None
        );
        assert!(refused("file:///etc/passwd", PUBLIC.1, Reach::Any).is_some());
    }

    #[test]
    fn a_provider_without_endpoints_is_accepted() {
        let provider = FHIRRelease::R4
            .parse_any_type(
                br#"{"resourceType":"IdentityProvider","name":"p","status":"active","accessType":"oidc"}"#,
            )
            .expect("an IdentityProvider");
        let provider = provider
            .as_version_agnostic::<IdentityProvider>()
            .expect("it is one");
        assert!(validate(provider, Reach::PublicHttps).is_ok());
    }
}
