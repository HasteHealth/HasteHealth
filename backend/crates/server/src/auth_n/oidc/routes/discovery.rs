use crate::{
    auth_n::oidc::{
        client_assertion,
        error::{OIDCError, OIDCErrorCode},
        routes::{authorize, introspect, jwks, token},
    },
    extract::path_tenant::{ProjectIdentifier, TenantIdentifier},
    project_version::{project_fhir_version, refused_version},
    route_path::{api_v1_oidc_auth_path, api_v1_oidc_path, issuer_url, project_path},
    services::ServerState,
};
use axum::{
    extract::{FromRequestParts, Json, Path, State},
    http::request::Parts,
    response::{IntoResponse, Response},
};
use axum_extra::extract::Cached;
use haste_fhir_search::SearchEngine;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, SupportedFHIRVersions, TenantId, scopes::Scopes};
use haste_repository::Repository;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use url::Url;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WellKnownDiscoveryDocument {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub jwks_uri: String,
    pub token_endpoint: String,
    pub scopes_supported: Vec<String>,
    pub response_types_supported: Vec<String>,
    pub token_endpoint_auth_methods_supported: Vec<String>,
    /// The JWS algorithms a `private_key_jwt` client assertion may be signed
    /// with (RFC 8414 section 2).
    pub token_endpoint_auth_signing_alg_values_supported: Vec<String>,
    pub id_token_signing_alg_values_supported: Vec<String>,
    pub subject_types_supported: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SmartConfigurationAssociatedEndpoint {
    pub url: String,
    pub capabilities: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SmartConfigurationDocument {
    /**
     * CONDITIONAL.  String conveying this system's OpenID Connect Issuer
     * URL.  Required if the server's capabilities include
     * sso-openid-connect; otherwise, omitted.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub issuer: Option<String>,

    /**
     * CONDITIONAL.  String conveying this system's JSON Web Key Set URL.
     * Required if the server's capabilities include sso-openid-connect;
     * otherwise, optional.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub jwks_uri: Option<String>,

    /**
     * CONDITIONAL.  URL to the OAuth2 authorization endpoint.  Required if
     * server supports the launch-ehr or launch-standalone capability;
     * otherwise, optional.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub authorization_endpoint: Option<String>,

    /**
     * REQUIRED.  Array of grant types supported at the token endpoint.
     * The options are "authorization_code" (when SMART App Launch is
     * supported) and "client_credentials" (when SMART Backend Services is
     * supported).
     */
    pub grant_types_supported: Vec<String>,

    /**
     * REQUIRED.  URL to the OAuth2 token endpoint.
     */
    pub token_endpoint: String,

    /**
     * OPTIONAL.  Array of client authentication methods supported by the
     * token endpoint.  The options are "client_secret_post",
     * "client_secret_basic", and "private_key_jwt".
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,

    /**
     * CONDITIONAL.  Array of JWS signing algorithms the token endpoint
     * accepts for a private_key_jwt client assertion.  Required if the
     * server's capabilities include client-confidential-asymmetric.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub token_endpoint_auth_signing_alg_values_supported: Option<Vec<String>>,

    /**
     * OPTIONAL.  If available, URL to the OAuth2 dynamic registration
     * endpoint for this FHIR server.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub registration_endpoint: Option<String>,

    /**
     * OPTIONAL, DEPRECATED.  URL to the EHR's app state endpoint.
     * Deprecated; use associated_endpoints with the smart-app-state
     * capability instead.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub smart_app_state_endpoint: Option<String>,

    /**
     * OPTIONAL.  Array of objects for endpoints that share the same
     * authorization mechanism as this FHIR endpoint, each with a "url"
     * and "capabilities" array.  This property is deemed experimental.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub associated_endpoints: Option<Vec<SmartConfigurationAssociatedEndpoint>>,

    /**
     * RECOMMENDED.  URL for a Brand Bundle.  See User Access Brands.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub user_access_brand_bundle: Option<String>,

    /**
     * RECOMMENDED.  Identifier for the primary entry in a Brand Bundle.
     * See User Access Brands.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub user_access_brand_identifier: Option<String>,

    /**
     * RECOMMENDED.  Array of scopes a client may request.  See scopes and
     * launch context.  The server SHALL support all scopes listed here;
     * additional scopes MAY be supported (so clients should not consider
     * this an exhaustive list).
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub scopes_supported: Option<Vec<String>>,

    /**
     * RECOMMENDED.  Array of OAuth2 response_type values that are
     * supported.  Implementers can refer to response_types defined in
     * OAuth 2.0 (RFC 6749) and in OIDC Core.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub response_types_supported: Option<Vec<String>>,

    /**
     * RECOMMENDED.  URL where an end-user can view which applications
     * currently have access to data and can make adjustments to these
     * access rights.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub management_endpoint: Option<String>,

    /**
     * RECOMMENDED.  URL to a server's introspection endpoint that can be
     * used to validate a token.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub introspection_endpoint: Option<String>,

    /**
     * RECOMMENDED.  URL to a server's revoke endpoint that can be used to
     * revoke a token.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub revocation_endpoint: Option<String>,

    /**
     * REQUIRED.  Array of strings representing SMART capabilities (e.g.,
     * sso-openid-connect or launch-standalone) that the server supports.
     */
    pub capabilities: Vec<String>,

    /**
     * REQUIRED.  Array of PKCE code challenge methods supported.  The
     * S256 method SHALL be included in this list, and the plain method
     * SHALL NOT be included in this list.
     */
    pub code_challenge_methods_supported: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OAuthProtectedResourceDocument {
    /**
     * REQUIRED.  The protected resource's resource identifier, as
     * defined in Section 1.2.
     */
    resource: String,

    /**
     * OPTIONAL.  JSON array containing a list of OAuth authorization
     * server issuer identifiers, as defined in [RFC8414], for
     * authorization servers that can be used with this protected
     * resource.  Protected resources MAY choose not to advertise some
     * supported authorization servers even when this parameter is used.
     * In some use cases, the set of authorization servers will not be
     * enumerable, in which case this metadata parameter would not be
     * used.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    authorization_servers: Option<Vec<String>>,

    /**
     * OPTIONAL.  URL of the protected resource's JSON Web Key (JWK) Set
     * [JWK] document.  This contains public keys belonging to the
     * protected resource, such as signing key(s) that the resource
     * server uses to sign resource responses.  This URL MUST use the
     * https scheme.  When both signing and encryption keys are made
     * available, a use (public key use) parameter value is REQUIRED for
     * all keys in the referenced JWK Set to indicate each key's intended
     * usage.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    jwks_uri: Option<String>,

    /**
     * RECOMMENDED.  JSON array containing a list of scope values, as
     * defined in OAuth 2.0 [RFC6749], that are used in authorization
     * requests to request access to this protected resource.  Protected
     * resources MAY choose not to advertise some scope values supported
     * even when this parameter is used.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    scopes_supported: Option<Vec<String>>,

    /**
     * OPTIONAL.  JSON array containing a list of the supported methods
     * of sending an OAuth 2.0 bearer token [RFC6750] to the protected
     * resource.  Defined values are ["header", "body", "query"],
     * corresponding to Sections 2.1, 2.2, and 2.3 of [RFC6750].  The
     * empty array [] can be used to indicate that no bearer methods are
     * supported.  If this entry is omitted, no default bearer methods
     * supported are implied, nor does its absence indicate that they are
     * not supported.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    bearer_methods_supported: Option<Vec<String>>,

    /**
     * OPTIONAL.  JSON array containing a list of the JWS [JWS] signing
     * algorithms (alg values) [JWA] supported by the protected resource
     * for signing resource responses, for instance, as described in
     * [FAPI.MessageSigning].  No default algorithms are implied if this
     * entry is omitted.  The value none MUST NOT be used.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    resource_signing_alg_values_supported: Option<Vec<String>>,

    /**
     * Human-readable name of the protected resource intended for display
     * to the end user.  It is RECOMMENDED that protected resource
     * metadata include this field.  The value of this field MAY be
     * internationalized, as described in Section 2.1.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    resource_name: Option<String>,

    /**
     * OPTIONAL.  URL of a page containing human-readable information
     * that developers might want or need to know when using the
     * protected resource.  The value of this field MAY be
     * internationalized, as described in Section 2.1.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    resource_documentation: Option<String>,

    /**
     * OPTIONAL.  URL of a page containing human-readable information
     * about the protected resource's requirements on how the client can
     * use the data provided by the protected resource.  The value of
     * this field MAY be internationalized, as described in Section 2.1.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    resource_policy_uri: Option<String>,

    /**
     * OPTIONAL.  URL of a page containing human-readable information
     * about the protected resource's terms of service.  The value of
     * this field MAY be internationalized, as described in Section 2.1.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    resource_tos_uri: Option<String>,

    /**
     * OPTIONAL.  Boolean value indicating protected resource support for
     * mutual-TLS client certificate-bound access tokens [RFC8705].  If
     * omitted, the default value is false.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    tls_client_certificate_bound_access_tokens: Option<bool>,

    /**
     * OPTIONAL.  JSON array containing a list of the authorization
     * details type values supported by the resource server when the
     * authorization_details request parameter [RFC9396] is used.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    authorization_details_types_supported: Option<Vec<String>>,

    /**
     * OPTIONAL.  JSON array containing a list of the JWS alg values
     * (from the "JSON Web Signature and Encryption Algorithms" registry
     * [IANA.JOSE]) supported by the resource server for validating
     * Demonstrating Proof of Possession (DPoP) proof JWTs [RFC9449].
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    dpop_signing_alg_values_supported: Option<Vec<String>>,

    /**
     * OPTIONAL.  Boolean value specifying whether the protected resource
     * always requires the use of DPoP-bound access tokens [RFC9449].  If
     * omitted, the default value is false.
     */
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    dpop_bound_access_tokens_required: Option<bool>,
}

#[derive(Deserialize, Clone)]
pub struct ResourcePath {
    pub resource: String,
}

impl<S: Send + Sync> FromRequestParts<S> for ResourcePath {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(resource) = Path::<ResourcePath>::from_request_parts(parts, state)
            .await
            .map_err(|err| err.into_response())?;

        Ok(resource)
    }
}

/// Whether `resource`, a path below the project, names something the project
/// serves: under `api/v1`, in plain segments, so the URL built from it stays
/// in the project.
fn is_project_resource(resource: &str) -> bool {
    resource.strip_prefix("api/v1/").is_some_and(|rest| {
        rest.strip_suffix('/')
            .unwrap_or(rest)
            .split('/')
            .all(|segment| {
                !matches!(segment, "" | "." | "..")
                    && segment
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-._$".contains(&byte))
            })
    })
}

pub async fn oauth_protected_resource<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    Cached(ResourcePath { resource }): Cached<ResourcePath>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Json<OAuthProtectedResourceDocument>, OIDCError> {
    if !is_project_resource(&resource) {
        return Err(OIDCError::new(
            OIDCErrorCode::InvalidRequest,
            Some("Not a resource of this project.".to_string()),
            None,
        ));
    }

    let api_url_string = &state.config.api_uri;

    if api_url_string.is_empty() {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("API_URL is not set in the configuration".to_string()),
            None,
        ));
    }

    let Ok(api_url) = Url::parse(api_url_string) else {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Invalid API_URL format".to_string()),
            None,
        ));
    };

    // Default to openid profile user/*.cruds scopes for FHIR access.
    let default_scopes =
        Scopes::try_from("openid profile user/*.cruds offline_access fhirUser").unwrap_or_default();

    let oauth_protected_resource = OAuthProtectedResourceDocument {
        resource: api_url
            .join(
                project_path(&tenant, &project)
                    .join(&resource)
                    .to_str()
                    .unwrap_or_default(),
            )
            .unwrap()
            .to_string(),
        authorization_servers: Some(vec![
            api_url
                .join(project_path(&tenant, &project).to_str().unwrap())
                .unwrap()
                .to_string(),
        ]),
        jwks_uri: None,

        scopes_supported: Some(
            default_scopes
                .0
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
        ),
        bearer_methods_supported: None,
        resource_signing_alg_values_supported: None,
        resource_name: None,
        resource_documentation: None,
        resource_policy_uri: None,
        resource_tos_uri: None,
        tls_client_certificate_bound_access_tokens: None,
        authorization_details_types_supported: None,
        dpop_signing_alg_values_supported: None,
        dpop_bound_access_tokens_required: None,
    };

    Ok(Json(oauth_protected_resource))
}

/// The configured API URL, which every endpoint URL is built on.
fn api_url(api_url_string: &str) -> Result<Url, OIDCError> {
    if api_url_string.is_empty() {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("api_uri is not set in the configuration".to_string()),
            None,
        ));
    }

    Url::parse(api_url_string).map_err(|_| {
        OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Invalid api_uri format".to_string()),
            None,
        )
    })
}

/// The project's token endpoint URL, as the discovery documents advertise it
/// and as a client assertion's `aud` must name it.
pub fn token_endpoint_url(
    tenant: &TenantId,
    project: &ProjectId,
    api_url_string: &str,
) -> Result<String, OIDCError> {
    let token_path = api_v1_oidc_auth_path(tenant, project).join(
        token::TokenPath
            .to_string()
            .strip_prefix('/')
            .unwrap_or_default(),
    );

    api_url(api_url_string)?
        .join(token_path.to_str().unwrap_or_default())
        .map(|url| url.to_string())
        .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))
}

pub fn create_oidc_discovery_document(
    tenant: &TenantId,
    project: &ProjectId,
    api_url_string: &str,
) -> Result<WellKnownDiscoveryDocument, OIDCError> {
    if api_url_string.is_empty() {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("API_URL is not set in the configuration".to_string()),
            None,
        ));
    }

    let Ok(api_url) = Url::parse(api_url_string) else {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Invalid API_URL format".to_string()),
            None,
        ));
    };

    let authorize_path = api_v1_oidc_auth_path(tenant, project).join(
        authorize::AuthorizePath
            .to_string()
            .strip_prefix("/")
            .unwrap(),
    );

    let jwks_path = api_v1_oidc_path(tenant, project)
        .join(jwks::JWKSPath.to_string().strip_prefix("/").unwrap());

    let oidc_response = WellKnownDiscoveryDocument {
        // Must exactly match the authorization server identifier the client
        // used to look this document up (RFC 8414 §3.3) - the same
        // tenant/project-scoped URL `oauth_protected_resource` advertises
        // via `authorization_servers`, not the bare root API URL.
        issuer: issuer_url(api_url_string, tenant, project)
            .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))?
            .to_string(),
        authorization_endpoint: api_url
            .join(authorize_path.to_str().unwrap_or_default())
            .unwrap()
            .to_string(),
        token_endpoint: token_endpoint_url(tenant, project, api_url_string)?,
        jwks_uri: api_url
            .join(jwks_path.to_str().unwrap_or_default())
            .unwrap()
            .to_string(),
        scopes_supported: vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
            "offline_access".to_string(),
            "fhirUser".to_string(),
        ],
        // Only the authorization code flow is implemented.
        response_types_supported: vec!["code".to_string()],
        token_endpoint_auth_methods_supported: vec![
            "client_secret_basic".to_string(),
            "client_secret_post".to_string(),
            "private_key_jwt".to_string(),
            "none".to_string(),
        ],
        token_endpoint_auth_signing_alg_values_supported: client_assertion::SIGNING_ALGORITHMS
            .iter()
            .map(ToString::to_string)
            .collect(),
        id_token_signing_alg_values_supported: vec!["RS256".to_string()],
        subject_types_supported: vec!["public".to_string()],
    };

    Ok(oidc_response)
}

pub fn create_smart_configuration(
    tenant: &TenantId,
    project: &ProjectId,
    api_url_string: &str,
) -> Result<SmartConfigurationDocument, OIDCError> {
    if api_url_string.is_empty() {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("api_uri is not set in the configuration".to_string()),
            None,
        ));
    }

    let Ok(api_url) = Url::parse(api_url_string) else {
        return Err(OIDCError::new(
            OIDCErrorCode::ServerError,
            Some("Invalid api_uri format".to_string()),
            None,
        ));
    };

    let authorize_path = api_v1_oidc_auth_path(tenant, project).join(
        authorize::AuthorizePath
            .to_string()
            .strip_prefix("/")
            .unwrap(),
    );

    let jwks_path = api_v1_oidc_path(tenant, project)
        .join(jwks::JWKSPath.to_string().strip_prefix("/").unwrap());

    let introspect_path = api_v1_oidc_auth_path(tenant, project).join(
        introspect::IntrospectPath
            .to_string()
            .strip_prefix("/")
            .unwrap(),
    );

    let smart_document = SmartConfigurationDocument {
        issuer: Some(
            issuer_url(api_url_string, tenant, project)
                .map_err(|e| OIDCError::new(OIDCErrorCode::ServerError, Some(e.to_string()), None))?
                .to_string(),
        ),
        authorization_endpoint: Some(
            api_url
                .join(authorize_path.to_str().unwrap_or_default())
                .unwrap()
                .to_string(),
        ),
        token_endpoint: token_endpoint_url(tenant, project, api_url_string)?,
        jwks_uri: Some(
            api_url
                .join(jwks_path.to_str().unwrap_or_default())
                .unwrap()
                .to_string(),
        ),
        scopes_supported: Some(vec![
            "openid".to_string(),
            "profile".to_string(),
            "email".to_string(),
            "offline_access".to_string(),
            "fhirUser".to_string(),
            "launch".to_string(),
            "launch/patient".to_string(),
            "launch/encounter".to_string(),
            "patient/*.rs".to_string(),
            "user/*.cruds".to_string(),
            "system/*.cruds".to_string(),
        ]),
        response_types_supported: Some(vec!["code".to_string()]),
        token_endpoint_auth_methods_supported: Some(vec![
            "client_secret_basic".to_string(),
            "client_secret_post".to_string(),
            // Confidential asymmetric clients and backend services, with a
            // signed assertion in place of a secret.
            "private_key_jwt".to_string(),
            // Public clients, which use PKCE instead of a secret.
            "none".to_string(),
        ]),
        token_endpoint_auth_signing_alg_values_supported: Some(
            client_assertion::SIGNING_ALGORITHMS
                .iter()
                .map(ToString::to_string)
                .collect(),
        ),
        grant_types_supported: vec![
            "authorization_code".to_string(),
            "client_credentials".to_string(),
            "refresh_token".to_string(),
        ],
        capabilities: vec![
            "sso-openid-connect".to_string(),
            "authorize-post".to_string(),
            "client-public".to_string(),
            "client-confidential-symmetric".to_string(),
            "client-confidential-asymmetric".to_string(),
            "launch-standalone".to_string(),
            "launch-ehr".to_string(),
            "context-ehr-patient".to_string(),
            "context-ehr-encounter".to_string(),
            "context-banner".to_string(),
            "context-standalone-patient".to_string(),
            "context-style".to_string(),
            "permission-offline".to_string(),
            "permission-patient".to_string(),
            "permission-user".to_string(),
            "permission-v1".to_string(),
            "permission-v2".to_string(),
        ],
        code_challenge_methods_supported: vec!["S256".to_string()],
        registration_endpoint: None,
        smart_app_state_endpoint: None,
        associated_endpoints: None,
        user_access_brand_bundle: None,
        user_access_brand_identifier: None,
        management_endpoint: None,
        introspection_endpoint: Some(
            api_url
                .join(introspect_path.to_str().unwrap_or_default())
                .unwrap()
                .to_string(),
        ),
        revocation_endpoint: None,
    };

    Ok(smart_document)
}

pub async fn openid_configuration<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Json<WellKnownDiscoveryDocument>, OIDCError> {
    let api_url_string = &state.config.api_uri;

    Ok(Json(create_oidc_discovery_document(
        &tenant,
        &project,
        api_url_string,
    )?))
}

/// `requested` is the FHIR version the URL names, which must be the
/// project's. A URL that names none needs no lookup.
pub async fn smart_configuration<
    Repo: Repository + Send + Sync,
    Search: SearchEngine + Send + Sync,
    Terminology: FHIRTerminology + Send + Sync,
>(
    requested: Option<&'static SupportedFHIRVersions>,
    Cached(TenantIdentifier { tenant }): Cached<TenantIdentifier>,
    Cached(ProjectIdentifier { project }): Cached<ProjectIdentifier>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Json<SmartConfigurationDocument>, OIDCError> {
    if requested.is_some() {
        let project_version = project_fhir_version(state.repo.as_ref(), &tenant, &project)
            .await
            .map_err(|_| {
                OIDCError::new(
                    OIDCErrorCode::ServerError,
                    Some("Failed to retrieve project.".to_string()),
                    None,
                )
            })?;
        if let Some(refusal) = refused_version(&project, &project_version, requested) {
            return Err(OIDCError::new(
                OIDCErrorCode::InvalidRequest,
                Some(refusal),
                None,
            ));
        }
    }

    let api_url_string = &state.config.api_uri;

    Ok(Json(create_smart_configuration(
        &tenant,
        &project,
        api_url_string,
    )?))
}

#[cfg(test)]
mod tests {
    use super::is_project_resource;

    #[test]
    fn a_protected_resource_is_a_plain_path_under_the_projects_api() {
        for resource in [
            "api/v1/mcp",
            "api/v1/fhir/r4",
            "api/v1/fhir/r4/",
            "api/v1/fhir/r4/Patient/a-b.1/_history/2",
            "api/v1/fhir/r4/Patient/$everything",
        ] {
            assert!(is_project_resource(resource), "{resource}");
        }
        for resource in [
            "/evil.example/mcp",
            "//evil.example/mcp",
            "https://evil.example/mcp",
            "api/v1",
            "api/v1/",
            "api/v1//evil.example/mcp",
            "api/v1/../../other",
            "api/v1/fhir/%2e%2e/%2e%2e",
            "api/v1/fhir\\..\\..",
            "api/v2/mcp",
        ] {
            assert!(!is_project_resource(resource), "{resource}");
        }
    }
}
