use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::resources::SearchParameter;
use rust_embed::Embed;
use std::{collections::HashMap, sync::LazyLock};

fn flatten_if_bundle(resource: r4::Resource) -> Vec<r4::Resource> {
    match resource {
        r4::Resource::Bundle(bundle) => bundle
            .entry
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| e.resource.map(|r| *r))
            .collect(),
        _ => vec![resource],
    }
}

fn load_resources() -> Vec<r4::Resource> {
    let mut resources = HashMap::new();

    let files = EmbededHasteResourceAssets::iter()
        .map(|path| (EmbededHasteResourceAssets::get(path.as_ref()), path))
        .chain(
            EmbededResourceAssets::iter()
                .map(|path| (EmbededResourceAssets::get(path.as_ref()), path)),
        );

    for (data, path) in files {
        let data = data.unwrap();
        let resource = serde_json::from_str::<r4::Resource>(str::from_utf8(&data.data).unwrap())
            .expect("Failed to parse artifact parameters JSON");

        for r in flatten_if_bundle(resource) {
            let resource_type = r.resource_type();
            let id = r.id().clone().unwrap_or_else(|| {
                panic!("Resource in '{}' does not have an ID", path.as_ref());
            });

            let key = (resource_type, id);

            if resources.contains_key(&key) {
                println!(
                    "Duplicate resource ID '{}' '{}' found in '{}'",
                    key.0.as_ref(),
                    key.1,
                    path.as_ref()
                );
            }

            resources.insert(key, r);
        }
    }

    resources.into_values().collect()
}

/// Haste Health's own definitions, which belong to no FHIR release.
#[derive(Embed)]
#[folder = "../../../artifacts/haste"]
#[include = "hastehealth-core/definitions/**/*.json"]
// Consumed by the TypeScript packages only; the server implements none of these.
#[exclude = "hastehealth-core/definitions/haste-health/operation-frontend-only/**"]
// The artifact folders are also pnpm workspace packages; none of the npm
// metadata, nor anything pnpm links into them, is a FHIR resource.
#[exclude = "*/node_modules/**"]
#[exclude = "**/package.json"]
#[exclude = "**/typedoc.json"]
#[exclude = "**/.index.json"]
struct EmbededHasteResourceAssets;

#[derive(Embed)]
#[folder = "../../../artifacts/r4"]
#[include = "hl7-core/definitions/hl7/*.min.json"]
#[include = "r5-subscription-backport/**/*.json"]
#[exclude = "*/node_modules/**"]
#[exclude = "**/package.json"]
#[exclude = "**/typedoc.json"]
#[exclude = "**/.index.json"]
struct EmbededResourceAssets;

pub static ARTIFACT_RESOURCES: LazyLock<Vec<r4::Resource>> = LazyLock::new(load_resources);

#[derive(Embed)]
#[folder = "../../../artifacts/haste"]
#[include = "hastehealth-core/definitions/haste-health/search_parameter/*.json"]
#[exclude = "*/node_modules/**"]
struct EmbededHasteSearchParameterAssets;

#[derive(Embed)]
#[folder = "../../../artifacts/r4"]
#[include = "hl7-core/definitions/hl7/search-parameters.min.json"]
#[exclude = "*/node_modules/**"]
struct EmbededSearchParameterAssets;

/// System level Search Parameters. These are used for all tenants and projects and are loaded from embedded assets at startup.
pub static R4_SEARCH_PARAMETERS: LazyLock<Vec<SearchParameter>> = LazyLock::new(|| {
    let mut search_parameters = Vec::new();

    // Haste Health's first, then HL7's: the order they had in one folder.
    let files = EmbededHasteSearchParameterAssets::iter()
        .map(|path| EmbededHasteSearchParameterAssets::get(path.as_ref()))
        .chain(
            EmbededSearchParameterAssets::iter()
                .map(|path| EmbededSearchParameterAssets::get(path.as_ref())),
        );

    for data in files {
        let data = data.unwrap();

        let bundle = serde_json::from_str::<r4::Resource>(std::str::from_utf8(&data.data).unwrap())
            .expect("Failed to parse search parameters JSON");

        search_parameters.extend(
            flatten_if_bundle(bundle)
                .into_iter()
                .filter_map(|resource| match resource {
                    r4::Resource::SearchParameter(param) => Some(param),
                    _ => None,
                }),
        );
    }

    search_parameters
});
