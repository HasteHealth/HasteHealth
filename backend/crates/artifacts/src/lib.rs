//! The FHIR definitions the server is built with, for each release: the
//! profiles, value sets, code systems, search parameters and the rest that
//! every project of the release has.

use haste_fhir_model::{
    AnyResourceType, Bundle, FHIRRelease, PerRelease, Resource, views::SearchParameterView,
};
use rust_embed::{Embed, EmbeddedFile};
use std::collections::HashMap;

/// `resource`, or the resources it holds if it is a Bundle.
fn flatten_if_bundle(resource: Resource) -> Vec<Resource> {
    match Bundle::try_from(resource) {
        Ok(bundle) => bundle
            .entry
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| entry.resource.map(|resource| *resource))
            .collect(),
        Err(resource) => vec![resource],
    }
}

/// The embedded files of `release`'s definitions: Haste Health's own, then
/// the release's.
fn files(release: FHIRRelease) -> Vec<(Option<EmbeddedFile>, String)> {
    match release {
        FHIRRelease::R4 => EmbededHasteResourceAssets::iter()
            .map(|path| {
                (
                    EmbededHasteResourceAssets::get(path.as_ref()),
                    path.to_string(),
                )
            })
            .chain(
                EmbededResourceAssets::iter()
                    .map(|path| (EmbededResourceAssets::get(path.as_ref()), path.to_string())),
            )
            .collect(),
        FHIRRelease::R5 => Vec::new(),
    }
}

fn load_resources(release: FHIRRelease) -> Vec<Resource> {
    let mut resources = HashMap::new();

    for (data, path) in files(release) {
        let data = data.unwrap();
        let resource = release
            .parse_any_type(&data.data)
            .expect("Failed to parse artifact parameters JSON");

        for r in flatten_if_bundle(resource) {
            let resource_type: AnyResourceType = r.resource_type();
            let id = r.id().clone().unwrap_or_else(|| {
                panic!("Resource in '{path}' does not have an ID");
            });

            let key = (resource_type, id);

            if resources.contains_key(&key) {
                println!(
                    "Duplicate resource ID '{}' '{}' found in '{path}'",
                    key.0.as_ref(),
                    key.1,
                );
            }

            resources.insert(key, r);
        }
    }

    resources.into_values().collect()
}

static RESOURCES: PerRelease<Vec<Resource>> = PerRelease::new();

/// The definitions every project of `release` has, read once: Haste Health's
/// own and the release's. A release without a model has none yet.
///
/// # Panics
///
/// Panics if an embedded file is not a resource of the release, or a resource
/// has no id.
#[must_use]
pub fn resources(release: FHIRRelease) -> &'static [Resource] {
    RESOURCES.get_or_init(release, || load_resources(release))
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

/// The search parameters every project of `release` has, whatever its tenant:
/// Haste Health's own first, then HL7's, the order they had in one folder.
///
/// Reads the embedded definitions each time it is called, so its caller keeps
/// what it returns. A release without a model has none yet.
///
/// # Panics
///
/// Panics if an embedded file is not a resource of the release.
#[must_use]
pub fn search_parameters(release: FHIRRelease) -> Vec<SearchParameterView> {
    let files: Vec<Option<EmbeddedFile>> = match release {
        FHIRRelease::R4 => EmbededHasteSearchParameterAssets::iter()
            .map(|path| EmbededHasteSearchParameterAssets::get(path.as_ref()))
            .chain(
                EmbededSearchParameterAssets::iter()
                    .map(|path| EmbededSearchParameterAssets::get(path.as_ref())),
            )
            .collect(),
        FHIRRelease::R5 => Vec::new(),
    };

    files
        .into_iter()
        .flat_map(|file| {
            let resource = release
                .parse_any_type(&file.unwrap().data)
                .expect("Failed to parse search parameters JSON");

            SearchParameterView::all_in(resource)
        })
        .collect()
}
