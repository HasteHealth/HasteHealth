//! The `secret-set-at` extension: what an element carries, with a
//! `data-absent-reason` of `masked`, when the server holds a secret for it and
//! does not return it.

use haste_artifacts::ARTIFACT_RESOURCES;
use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::types::Extension;
use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_profiling::{FHIRProfileArguments, validate_profile_by_url};
use serde_json::{Value, json};
use std::sync::Arc;

const SECRET_SET_AT: &str = "https://haste.health/fhir/StructureDefinition/secret-set-at";

/// The embedded `StructureDefinition`s, as JSON.
fn structure_definitions() -> impl Iterator<Item = Value> {
    ARTIFACT_RESOURCES
        .iter()
        .filter(|resource| matches!(resource, r4::Resource::StructureDefinition(_)))
        .map(|resource| serde_json::to_value(resource).unwrap())
}

/// Resolves a profile among the definitions the server embeds.
struct Embedded;

impl CanonicalResolver for Embedded {
    fn resolve(
        &self,
        _resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send {
        let found = ARTIFACT_RESOURCES
            .iter()
            .find(|resource| match resource {
                r4::Resource::StructureDefinition(definition) => {
                    definition.url.value.as_deref() == Some(canonical_url)
                }
                _ => false,
            })
            .cloned()
            .map(|resource| Arc::new(Resource::R4(resource)));
        std::future::ready(Ok(found))
    }
}

/// What validating `extension` against the definition finds wrong with it.
async fn issues(extension: Value) -> Vec<Value> {
    let extension: Extension = serde_json::from_value(extension).unwrap();
    let outcome = validate_profile_by_url(
        FHIRProfileArguments::new(Arc::new(Embedded)),
        SECRET_SET_AT,
        &extension,
    )
    .await
    .unwrap();
    outcome
        .issue
        .iter()
        .map(|issue| serde_json::to_value(issue).unwrap())
        .collect()
}

#[tokio::test]
async fn the_time_a_secret_was_set_is_an_instant() {
    let found = issues(json!({"url": SECRET_SET_AT, "valueInstant": "2026-12-01T10:15:00Z"})).await;

    assert!(found.is_empty(), "{found:?}");
}

#[tokio::test]
async fn a_value_of_another_type_is_refused() {
    for extension in [
        json!({"url": SECRET_SET_AT, "valueString": "2026-12-01T10:15:00Z"}),
        json!({"url": SECRET_SET_AT, "valueDateTime": "2026-12-01"}),
    ] {
        let found = issues(extension.clone()).await;

        assert!(!found.is_empty(), "{extension} was accepted");
    }
}

#[tokio::test]
async fn an_extension_without_the_time_is_refused() {
    let found = issues(json!({"url": SECRET_SET_AT, "id": "no-value"})).await;

    assert!(!found.is_empty());
}

/// The definition names the elements it is used on. Each is an element the
/// resource type has, and a string: what holds a secret.
#[test]
fn it_is_for_the_elements_that_hold_a_secret() {
    let definition = structure_definitions()
        .find(|definition| definition["url"] == SECRET_SET_AT)
        .expect("the extension is embedded");

    let contexts: Vec<&str> = definition["context"]
        .as_array()
        .unwrap()
        .iter()
        .map(|context| {
            assert_eq!(context["type"], "element");
            context["expression"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        contexts,
        [
            "ClientApplication.secret",
            "IdentityProvider.oidc.client.secret"
        ]
    );

    for path in contexts {
        let resource_type = path.split('.').next().unwrap();
        let resource = structure_definitions()
            .find(|definition| {
                definition["kind"] == "resource" && definition["type"] == resource_type
            })
            .unwrap_or_else(|| panic!("no definition of {resource_type}"));
        let element = resource["snapshot"]["element"]
            .as_array()
            .unwrap()
            .iter()
            .find(|element| element["path"] == path)
            .unwrap_or_else(|| panic!("{resource_type} has no element {path}"));

        assert_eq!(element["type"], json!([{"code": "string"}]), "{path}");
    }
}
