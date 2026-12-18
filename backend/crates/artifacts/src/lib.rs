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
        #[cfg(feature = "r5")]
        FHIRRelease::R5 => EmbededHasteResourceAssets::iter()
            .map(|path| {
                (
                    EmbededHasteResourceAssets::get(path.as_ref()),
                    path.to_string(),
                )
            })
            .chain(EmbededR5ResourceAssets::iter().map(|path| {
                (
                    EmbededR5ResourceAssets::get(path.as_ref()),
                    path.to_string(),
                )
            }))
            .collect(),
        #[cfg(not(feature = "r5"))]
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

/// A compartment of a release, from HL7's `CompartmentDefinition`: the type
/// whose compartment it is, and each type the definition lists with the codes
/// of the search parameters that place a resource of that type in it.
pub struct Compartment {
    pub resource_type: AnyResourceType,
    /// In the definition's order. A type listed with no parameter is in none
    /// of the compartment's resources.
    pub members: Vec<(AnyResourceType, Vec<String>)>,
    /// Each member's index in `members`.
    by_type: HashMap<AnyResourceType, usize>,
}

impl Compartment {
    /// The codes of the search parameters that place a resource of `member`
    /// in this compartment. `None` if the definition does not list the type.
    #[inline]
    #[must_use]
    pub fn parameters(&self, member: AnyResourceType) -> Option<&[String]> {
        self.by_type
            .get(&member)
            .map(|&index| self.members[index].1.as_slice())
    }
}

static COMPARTMENTS: PerRelease<Vec<Compartment>> = PerRelease::new();

/// The compartments of `release`, read once from its `CompartmentDefinition`s.
#[must_use]
pub fn compartments(release: FHIRRelease) -> &'static [Compartment] {
    COMPARTMENTS.get_or_init(release, || {
        resources(release)
            .iter()
            .filter_map(Resource::as_compartment_definition)
            .filter_map(|definition| {
                let members: Vec<(AnyResourceType, Vec<String>)> = definition
                    .members()
                    .into_iter()
                    .filter_map(|(member, parameters)| {
                        Some((
                            AnyResourceType::parse(release, member).ok()?,
                            parameters.into_iter().map(str::to_string).collect(),
                        ))
                    })
                    .collect();
                let by_type = members
                    .iter()
                    .enumerate()
                    .map(|(index, (member, _))| (*member, index))
                    .collect();

                Some(Compartment {
                    resource_type: AnyResourceType::parse(release, definition.code()?).ok()?,
                    members,
                    by_type,
                })
            })
            .collect()
    })
}

/// The compartment of `resource_type` (`Patient`, `Encounter`, ...) in
/// `release`.
#[must_use]
pub fn compartment(
    release: FHIRRelease,
    resource_type: AnyResourceType,
) -> Option<&'static Compartment> {
    compartments(release)
        .iter()
        .find(|compartment| compartment.resource_type == resource_type)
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

/// R4's definitions: HL7's, and the R5 subscription backport's.
#[derive(Embed)]
#[folder = "../../../artifacts/r4"]
#[include = "hl7-core/definitions/hl7/*.min.json"]
#[include = "r5-subscription-backport/**/*.json"]
#[exclude = "*/node_modules/**"]
#[exclude = "**/package.json"]
#[exclude = "**/typedoc.json"]
#[exclude = "**/.index.json"]
struct EmbededResourceAssets;

/// R5's definitions: HL7's. Embedded only with the `r5` feature.
#[cfg(feature = "r5")]
#[derive(Embed)]
#[folder = "../../../artifacts/r5"]
#[include = "hl7-core/definitions/hl7/*.min.json"]
#[exclude = "*/node_modules/**"]
struct EmbededR5ResourceAssets;

/// Haste Health's search parameters, among its own definitions.
const HASTE_SEARCH_PARAMETERS: &str = "hastehealth-core/definitions/haste-health/search_parameter/";

/// HL7's search parameters, among a release's definitions.
const HL7_SEARCH_PARAMETERS: &str = "hl7-core/definitions/hl7/search-parameters.min.json";

/// The search parameters every project of `release` has, whatever its tenant:
/// Haste Health's own first, then HL7's, the order they had in one folder.
/// They are read out of the definitions [`resources`] holds, from the same
/// embedded files; the subscription backport's are not searched.
///
/// Reads the embedded definitions each time it is called, so its caller keeps
/// what it returns. A release without a model has none.
///
/// # Panics
///
/// Panics if an embedded file is not a resource of the release.
#[must_use]
pub fn search_parameters(release: FHIRRelease) -> Vec<SearchParameterView> {
    let haste = || {
        EmbededHasteResourceAssets::iter()
            .filter(|path| path.starts_with(HASTE_SEARCH_PARAMETERS))
            .map(|path| EmbededHasteResourceAssets::get(path.as_ref()))
    };
    let files: Vec<Option<EmbeddedFile>> = match release {
        FHIRRelease::R4 => haste()
            .chain([EmbededResourceAssets::get(HL7_SEARCH_PARAMETERS)])
            .collect(),
        #[cfg(feature = "r5")]
        FHIRRelease::R5 => haste()
            .chain([EmbededR5ResourceAssets::get(HL7_SEARCH_PARAMETERS)])
            .collect(),
        #[cfg(not(feature = "r5"))]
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
