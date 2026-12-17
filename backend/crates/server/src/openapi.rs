use crate::error::ServerError;
use crate::{SERVER_VERSION, load_artifacts::get_all_sds, services::ServerState};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    response::IntoResponse,
    response::Response,
};
use haste_fhir_model::{
    terminology::{IssueType, StructureDefinitionKind},
    views::StructureDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{SearchEngine, memory::system_parameters_by_code};
use haste_fhir_terminology::FHIRTerminology;
use haste_repository::{Repository, types::SupportedFHIRVersions};
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock},
};
use tokio::sync::Mutex;

/// A release's OpenAPI document and the JSON schema of each of its types,
/// generated once on the first request for them.
struct Generated {
    /// The OpenAPI document, as JSON.
    document: String,
    /// Each resource and complex type's JSON schema, by type name.
    schemas: HashMap<String, String>,
}

/// What was generated, by the URL its schemas are served at: a version's,
/// `{api}/schemas/fhir/r4`, or the unversioned `{api}/schemas/fhir`, which
/// is the system project's version.
static GENERATED: LazyLock<Mutex<HashMap<String, Arc<Generated>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Extract the set of supported resource type names from the loaded StructureDefinitions.
/// In the current architecture, every loaded resource SD is considered "supported".
fn get_supported_resource_names(sds: &[&dyn StructureDefinitionView]) -> HashSet<String> {
    haste_openapi_schema_generator::all_resource_names(sds)
}

/// Builds each supported resource's and each complex type's JSON schema.
/// References to other complex types (and "Element") use external `$ref`s
/// pointing back at `{schema_base_url}/{TypeName}` — the same endpoint these
/// schemas are themselves served from — rather than being inlined, so there's
/// no need to track or embed transitively-referenced types.
fn build_resource_schemas(
    sds: &[&dyn StructureDefinitionView],
    supported_names: &HashSet<String>,
    schema_base_url: &str,
) -> Result<HashMap<String, String>, OperationOutcomeError> {
    let mut schemas = HashMap::new();

    // "Element" is matched by name too since it's FHIR's abstract base type
    // and isn't always loaded with `kind: complex-type`.
    let named_sds = sds.iter().filter(|sd| {
        (*sd.kind() == StructureDefinitionKind::resource()
            && sd
                .type_()
                .is_some_and(|name| supported_names.contains(name)))
            || *sd.kind() == StructureDefinitionKind::complex_type()
            || sd.name() == Some("Element")
    });

    for &sd in named_sds {
        let type_name = sd
            .type_()
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::structure(),
                    "StructureDefinition missing type".to_string(),
                )
            })?
            .to_string();

        let schema = haste_sd_to_json_schema::isolated_schema(schema_base_url, sd)?;

        let json_str = serde_json::to_string(&schema).map_err(ServerError::from)?;

        schemas.insert(type_name, json_str);
    }

    Ok(schemas)
}

/// The base URL of the schemas of `version`, or of the unversioned route.
pub fn schema_base_url(api_uri: &str, version: Option<&SupportedFHIRVersions>) -> String {
    match version {
        Some(version) => format!("{api_uri}/schemas/fhir/{version}"),
        None => format!("{api_uri}/schemas/fhir"),
    }
}

/// The OpenAPI document and type schemas of `version`, served at
/// `schema_base_url`. The unversioned routes (`version` of `None`) are the
/// system project's version.
async fn generated(
    api_uri: &str,
    version: Option<&SupportedFHIRVersions>,
) -> Result<Arc<Generated>, OperationOutcomeError> {
    let schema_base_url = schema_base_url(api_uri, version);
    let mut generated = GENERATED.lock().await;
    if let Some(found) = generated.get(&schema_base_url) {
        return Ok(found.clone());
    }

    let release = version
        .unwrap_or(&SupportedFHIRVersions::SYSTEM_PROJECT)
        .release();
    let sps = system_parameters_by_code(release);
    let sds = get_all_sds(
        release,
        &[
            StructureDefinitionKind::resource(),
            StructureDefinitionKind::complex_type(),
        ],
    );
    let supported_names = get_supported_resource_names(&sds);

    let document = haste_openapi_schema_generator::open_api_schema_generator(
        api_uri,
        SERVER_VERSION,
        &schema_base_url,
        &sds,
        sps,
        &supported_names,
    )?;
    let made = Arc::new(Generated {
        document: serde_json::to_string(&document).map_err(ServerError::from)?,
        schemas: build_resource_schemas(&sds, &supported_names, &schema_base_url)?,
    });
    generated.insert(schema_base_url, made.clone());
    Ok(made)
}

fn json_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, "application/json".parse().unwrap());
    headers
}

/// Handler for `GET /openapi/{version}.json`, and `GET /openapi.json` for
/// the system project's version.
///
/// Returns the OpenAPI document of the version, with external `$ref`s to
/// its resource schemas. The document is generated once and cached for the
/// lifetime of the process.
pub async fn openapi_document_handler<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    version: Option<&'static SupportedFHIRVersions>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Response, OperationOutcomeError> {
    let generated = generated(&state.config.api_uri, version).await?;
    Ok((json_headers(), generated.document.clone()).into_response())
}

#[derive(Deserialize)]
pub struct SchemaPath {
    resource_type: String,
}

/// Handler for `GET /schemas/fhir/{version}/{resource_type}`, and
/// `GET /schemas/fhir/{resource_type}` for the system project's version.
///
/// Returns the JSON Schema for a FHIR resource type or complex type
/// (datatype) of the version. References to other complex types are
/// external `$ref`s back into the same route rather than inlined - the
/// route both the OpenAPI document's `components.schemas` entries and every
/// schema's own internal `$ref`s point to.
pub async fn resource_schema_handler<
    Repo: Repository + Send + Sync + 'static,
    Search: SearchEngine + Send + Sync + 'static,
    Terminology: FHIRTerminology + Send + Sync + 'static,
>(
    version: Option<&'static SupportedFHIRVersions>,
    Path(path): Path<SchemaPath>,
    State(state): State<Arc<ServerState<Repo, Search, Terminology>>>,
) -> Result<Response, OperationOutcomeError> {
    let generated = generated(&state.config.api_uri, version).await?;
    match generated.schemas.get(&path.resource_type) {
        Some(schema) => Ok((json_headers(), schema.clone()).into_response()),
        None => Err(OperationOutcomeError::error(
            IssueType::not_found(),
            format!("Schema not found for resource type: {}", path.resource_type),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_version_has_its_own_document_and_schemas() {
        let version = &SupportedFHIRVersions::ALL[0];
        let base = format!("http://api/schemas/fhir/{version}/");
        let versioned = generated("http://api", Some(version)).await.unwrap();
        assert!(versioned.schemas["Patient"].contains(&base));
        assert!(versioned.document.contains(&format!("{base}Patient")));

        // The unversioned routes keep their own URLs.
        let unversioned = generated("http://api", None).await.unwrap();
        assert!(!unversioned.schemas["Patient"].contains(&base));
        assert!(unversioned.schemas["Patient"].contains("http://api/schemas/fhir/HumanName"));
    }
}
