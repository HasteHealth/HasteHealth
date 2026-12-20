//! The data types a set of FHIR releases define the same way. They are
//! generated once, into a module of their own, and each release's module
//! re-exports them: `r4::generated::types::Coding` and the R5 one are then one
//! Rust type.
//!
//! A data type is shared when every release generates the same code for it,
//! documentation aside, and it names only shared types and value sets.
//!
//! A value set is shared when every release gives it a bound code type of the
//! same name and no release takes a code from it, whatever binds it: a data
//! type, a resource or nothing. It may gain codes from one release to the
//! next: its bound code type lists the codes of every release, and which
//! release added a code.
//!
//! What is generated from a resource is shared by the rule of a data type:
//! the resource's own struct, a backbone element, or the choice of a
//! `value[x]`, that every release generates the same code for and that names
//! only shared types and value sets. `OperationOutcomeIssue` is one. A
//! resource's own struct is one when it holds no resource (`contained` is the
//! release's): Haste Health's own resources, which are the same in every
//! release, and `Binary`. A shared resource has no release of its own, and is
//! parsed as the release of whatever reads it.
//!
//! `Extension` is shared too, though the values it can hold differ between
//! releases. Its value is the shared types, and for each release with a model
//! one variant that holds the types the release defines its own way.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;

use indexmap::IndexMap;
use proc_macro2::{Delimiter, Group, Ident, TokenStream, TokenTree};
use quote::{format_ident, quote};
use serde::Serialize;

use super::data_types::{self, GeneratedType};
use super::terminology::{self, BoundValueSet};
use crate::definitions::{
    Definitions, ElementDefinition, ResourceTypes, StructureDefinition,
    without_unheld_abstract_types,
};
use crate::utilities::conversion::Dependency;

/// The module of the model the shared types are generated into.
pub(super) fn shared_module() -> TokenStream {
    quote! { crate::shared::generated }
}

/// Every shared type has extensions. `Extension` is compared apart from the
/// other types, since its values differ between releases, so a shared type
/// may name it whatever the comparison of the rest finds.
const EXTENSION: &str = "Extension";

/// The element whose types are the values an extension can hold.
const EXTENSION_VALUE: &str = "Extension.value[x]";

/// The name of a release in the shared module's `FHIRRelease`: `R4` for `r4`.
pub(super) fn release_variant(release: &str) -> String {
    release.to_uppercase()
}

/// How generated code names one release. What is written for each release
/// with a model is made from one of these per release, not from lists that
/// must line up.
pub(super) struct ReleaseNames {
    /// Its variant of `FHIRRelease` and of `Resource`: `R5`.
    pub(super) variant: Ident,
    /// Its module of the model: `r5`.
    pub(super) module: Ident,
    /// The cargo feature its model is compiled with, for a release that is
    /// not in every build.
    feature: Option<String>,
}

impl ReleaseNames {
    /// The attribute on code that names the release's model:
    /// `#[cfg(feature = "r6")]`. `None` for a release every build compiles.
    pub(super) fn gate(&self) -> Option<TokenStream> {
        self.feature
            .as_ref()
            .map(|feature| quote! { #[cfg(feature = #feature)] })
    }

    /// The attribute on the arm that stands in for the release in a build
    /// without its feature: `#[cfg(not(feature = "r6"))]`.
    pub(super) fn gate_off(&self) -> Option<TokenStream> {
        self.feature
            .as_ref()
            .map(|feature| quote! { #[cfg(not(feature = #feature))] })
    }
}

/// A release whose data types are compared with the others'.
#[derive(Clone, Copy)]
pub struct Candidate<'a> {
    pub name: &'a str,
    /// What the release's model is generated from.
    pub definitions: &'a Definitions,
    /// Whether a model is generated for the release. The shared `Extension`
    /// holds the release's own values only then: they are types of its model.
    pub generated: bool,
    /// The cargo feature the release's model is compiled with, for a release
    /// that is not in every build.
    pub feature: Option<&'a str>,
}

/// The types an extension's value can be.
#[derive(Debug, Clone, Default)]
pub(super) struct ExtensionValues {
    /// The shared types every release lists, in the oldest release's order.
    shared: Vec<String>,
    /// For each release, the rest of what it lists: the types it defines its
    /// own way, and the shared types another release does not list.
    per_release: IndexMap<String, ReleaseValues>,
}

#[derive(Debug, Clone)]
struct ReleaseValues {
    types: Vec<String>,
    generated: bool,
}

/// What a set of releases share.
#[derive(Debug, Clone)]
pub struct Shared {
    /// The releases compared, oldest first.
    pub releases: Vec<String>,
    /// The releases with a model, oldest first.
    models: Vec<String>,
    /// The cargo feature of each release whose model is not in every build.
    features: BTreeMap<String, String>,
    /// The shared data types, in the oldest release's order: the id of each
    /// definition, to the names of the Rust types generated from it.
    pub(super) types: IndexMap<String, Vec<String>>,
    /// The shared value sets, by canonical. Each lists the codes of every
    /// release.
    pub(super) value_sets: BTreeMap<String, BoundValueSet>,
    /// Why each other data type is not shared.
    pub(super) per_release: BTreeMap<String, String>,
    /// Why each other value set of the oldest release is not shared, by
    /// canonical.
    pub(super) value_sets_per_release: BTreeMap<String, String>,
    /// The shared types generated from resources (a resource's own struct, a
    /// backbone element, the choice of a `value[x]`), in the oldest release's
    /// order: the Rust name of each, to the id of the resource definition it
    /// is generated from. A resource's own struct is named by that id, so it
    /// is the one entry that maps to itself.
    pub(super) types_from_resources: IndexMap<String, String>,
    /// Why each other type generated from a resource of the oldest release
    /// is not shared.
    pub(super) types_from_resources_per_release: BTreeMap<String, String>,
    /// The ids of the oldest release's resource definitions: the names of
    /// the resources' own structs.
    resource_ids: BTreeSet<String>,
    pub(super) extension: ExtensionValues,
    /// The resource types of every release: the oldest release's in its
    /// order, then the ones each later release adds.
    resource_types: Vec<SharedResourceType>,
}

/// A resource type, and the releases that define it.
#[derive(Debug, Clone)]
struct SharedResourceType {
    /// The FHIR name: the definition's `type`.
    resource_type: String,
    /// The name of its Rust struct: the definition's `id`.
    rust_type_name: String,
    /// A bit for each release that defines it, at the release's number.
    releases: u8,
}

/// A resource type of [`Shared`], as the generator reads it.
pub(super) struct ResourceTypeOf<'a> {
    pub(super) resource_type: &'a str,
    pub(super) rust_type_name: &'a str,
    pub(super) releases: u8,
}

/// The data types and resources of one release.
struct Release<'a> {
    name: &'a str,
    generated: bool,
    /// The `type` and `id` of each resource the release defines.
    resources: Vec<(String, String)>,
    /// The resources code is generated for, by id.
    resource_definitions: IndexMap<String, StructureDefinition>,
    data_types: IndexMap<String, StructureDefinition>,
    bound: BTreeMap<String, BoundValueSet>,
    /// Canonical of each bound value set, to the name of its type.
    inlined: HashMap<String, String>,
    resource_types: ResourceTypes,
}

/// A definition as one release generates it.
struct Generated {
    names: Vec<String>,
    /// The code without its documentation, which differs between releases
    /// without the type differing.
    code: String,
    /// Each type by name: the same code, and what of the model it names.
    types: IndexMap<String, GeneratedType>,
}

/// Something that may be shared, and names types and value sets of the model.
trait DependsOn {
    fn depends_on(&self) -> impl Iterator<Item = &Dependency>;
}

/// A data type is shared whole: it names what any type generated from its
/// definition does.
impl DependsOn for Generated {
    fn depends_on(&self) -> impl Iterator<Item = &Dependency> {
        self.types.values().flat_map(|ty| &ty.depends_on)
    }
}

/// A type generated inside a resource, with the id of the resource.
impl DependsOn for (&str, Vec<Dependency>) {
    fn depends_on(&self) -> impl Iterator<Item = &Dependency> {
        self.1.iter()
    }
}

impl<'a> Release<'a> {
    fn new(candidate: Candidate<'a>) -> Result<Self, String> {
        let Candidate {
            name,
            definitions,
            generated,
            ..
        } = candidate;
        let structure_definitions = without_unheld_abstract_types(definitions.of_type()?);
        let resource_types = ResourceTypes::new(&structure_definitions);

        let bound = terminology::bound_value_sets(definitions.of_type()?, definitions.of_type()?)?;

        let resources = structure_definitions
            .iter()
            .filter(|definition| definition.is_generated_resource())
            .map(|definition| {
                definition
                    .type_
                    .clone()
                    .zip(definition.id.clone())
                    .ok_or("a resource's StructureDefinition has no type or no id")
            })
            .collect::<Result<_, _>>()?;

        let (mut data_types, mut resource_definitions) = (IndexMap::new(), IndexMap::new());
        for definition in structure_definitions {
            let kind = if is_data_type(&definition) {
                &mut data_types
            } else if definition.is_generated_resource() {
                &mut resource_definitions
            } else {
                continue;
            };
            let id = definition
                .id
                .clone()
                .ok_or("a StructureDefinition code is generated for has no id")?;

            kind.insert(id, definition);
        }

        Ok(Self {
            name,
            generated,
            resources,
            resource_definitions,
            inlined: bound
                .iter()
                .map(|(url, value_set)| (url.clone(), value_set.type_name()))
                .collect(),
            bound,
            resource_types,
            data_types,
        })
    }

    fn generate(&self, definition: &StructureDefinition) -> Result<Generated, String> {
        let types: IndexMap<String, GeneratedType> =
            data_types::generate_definition(definition, &self.inlined, &self.resource_types)?
                .0
                .into_iter()
                .map(|(name, generated)| {
                    let code = without_docs(generated.code);

                    (name, GeneratedType { code, ..generated })
                })
                .collect();

        Ok(Generated {
            names: types.keys().cloned().collect(),
            code: types
                .values()
                .map(|ty| ty.code.clone())
                .collect::<TokenStream>()
                .to_string(),
            types,
        })
    }
}

impl Shared {
    /// Compares the definitions of `releases`, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if no release is given, a definition cannot be read,
    /// generating a data type fails, or `Extension` differs between releases
    /// in more than its value.
    pub fn compare(releases: &[Candidate]) -> Result<Self, String> {
        let features = releases
            .iter()
            .filter_map(|candidate| {
                Some((candidate.name.to_string(), candidate.feature?.to_string()))
            })
            .collect();
        let releases = releases
            .iter()
            .map(|candidate| {
                Release::new(*candidate).map_err(|e| format!("release '{}': {e}", candidate.name))
            })
            .collect::<Result<Vec<_>, _>>()?;

        let (oldest, later) = releases
            .split_first()
            .ok_or("no release to share types between")?;

        let mut per_release: BTreeMap<String, String> = later
            .iter()
            .flat_map(|release| release.data_types.keys())
            .filter(|id| !oldest.data_types.contains_key(*id))
            .map(|id| (id.clone(), format!("not in {}", oldest.name)))
            .collect();

        let mut shared: IndexMap<&str, Generated> = IndexMap::new();
        for (id, definition) in &oldest.data_types {
            match generated_alike(id, definition, oldest, later)? {
                Ok(generated) => {
                    shared.insert(id.as_str(), generated);
                }
                Err(reason) => {
                    per_release.insert(id.clone(), reason);
                }
            }
        }

        let value_sets_per_release: BTreeMap<String, String> = oldest
            .bound
            .keys()
            .filter_map(|url| Some((url.clone(), unshared_value_set(url, &releases)?)))
            .collect();

        per_release.extend(remove_dependent_data_types(
            &mut shared,
            &value_sets_per_release,
        ));

        let value_sets: BTreeMap<String, BoundValueSet> = oldest
            .bound
            .keys()
            .filter(|url| !value_sets_per_release.contains_key(*url))
            .map(|url| (url.clone(), every_code(url, &releases)))
            .collect();

        let extension = ExtensionValues::of(&releases, |name| shared.contains_key(name))?;
        let resource_types = every_resource_type(&releases)?;

        let from_resources = TypesFromResources::of(
            oldest,
            later,
            &shared
                .values()
                .flat_map(|generated| &generated.names)
                .chain(extension.iter().flat_map(|extension| &extension.names))
                .map(String::as_str)
                .collect(),
            &value_sets,
        )?;

        let mut types: IndexMap<String, Vec<String>> = shared
            .into_iter()
            .map(|(id, generated)| (id.to_string(), generated.names))
            .collect();

        if let Some(extension) = &extension {
            per_release.remove(EXTENSION);
            types.insert(EXTENSION.to_string(), extension.names.clone());
        }

        Ok(Self {
            releases: releases
                .iter()
                .map(|release| release.name.to_string())
                .collect(),
            models: releases
                .iter()
                .filter(|release| release.generated)
                .map(|release| release.name.to_string())
                .collect(),
            features,
            types,
            value_sets,
            per_release,
            value_sets_per_release,
            types_from_resources: from_resources.shared,
            types_from_resources_per_release: from_resources.per_release,
            resource_ids: oldest.resource_definitions.keys().cloned().collect(),
            extension: extension
                .map(|extension| extension.values)
                .unwrap_or_default(),
            resource_types,
        })
    }

    /// The resource types of every release, in the order of `ResourceType`.
    pub(super) fn resource_types(&self) -> impl Iterator<Item = ResourceTypeOf<'_>> {
        self.resource_types
            .iter()
            .map(|resource_type| ResourceTypeOf {
                resource_type: &resource_type.resource_type,
                rust_type_name: &resource_type.rust_type_name,
                releases: resource_type.releases,
            })
    }

    /// `FHIRRelease`: the releases compared, oldest first. A release's number is
    /// what a resource of it enters while it is parsed, and what a code a
    /// later release added is compared with.
    #[must_use]
    pub fn release_enum(&self) -> TokenStream {
        let variants: Vec<_> = self
            .releases
            .iter()
            .map(|release| quote::format_ident!("{}", release_variant(release)))
            .collect();
        let names = &self.releases;
        let numbers = (0u8..).take(self.releases.len());

        quote! {
            /// A FHIR release this model is generated from, oldest first.
            ///
            /// The shared types are the same in every one. What differs is
            /// read by the release of the resource being parsed: the values
            /// an `Extension` holds, and the codes a later release added to a
            /// value set.
            #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
            #[repr(u8)]
            pub enum FHIRRelease {
                #(#variants),*
            }

            impl FHIRRelease {
                /// Every release, oldest first.
                pub const ALL: &[FHIRRelease] = &[#(FHIRRelease::#variants),*];

                /// The release's name: `r4`.
                #[must_use]
                pub const fn name(self) -> &'static str {
                    match self {
                        #(FHIRRelease::#variants => #names),*
                    }
                }

                /// The release with this number: its place in [`FHIRRelease::ALL`].
                #[must_use]
                pub const fn from_number(number: u8) -> Option<FHIRRelease> {
                    match number {
                        #(#numbers => Some(FHIRRelease::#variants),)*
                        _ => None,
                    }
                }

                /// The release of the resource being parsed, or `None`
                /// outside one.
                #[must_use]
                pub fn current() -> Option<FHIRRelease> {
                    haste_fhir_serialization_json::release::current().and_then(FHIRRelease::from_number)
                }

                /// Parses as this release until the scope returned is
                /// dropped. A resource enters its release itself: this is for
                /// a data type of the release that is parsed on its own.
                pub fn enter(self) -> haste_fhir_serialization_json::release::Scope {
                    haste_fhir_serialization_json::release::enter(self as u8)
                }
            }
        }
    }

    /// The shared types an extension can hold.
    pub(super) fn shared_extension_values(&self) -> impl Iterator<Item = &str> {
        self.extension.shared.iter().map(String::as_str)
    }

    /// The types an extension of `release` can hold that the release defines
    /// its own way.
    pub(super) fn release_extension_values(&self, release: &str) -> Vec<&str> {
        self.extension
            .per_release
            .get(release)
            .map(|values| values.types.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// The releases with a model and extension values of their own: the ones
    /// the shared `Extension` has a variant for.
    pub(super) fn generated_extension_values(&self) -> impl Iterator<Item = &str> {
        self.extension
            .per_release
            .iter()
            .filter(|(_, values)| values.generated && !values.types.is_empty())
            .map(|(release, _)| release.as_str())
    }

    /// Every type the shared `Extension` reads a value of: the shared ones,
    /// then those of each release it has a variant for, each type once.
    pub(super) fn extension_value_types(&self) -> impl Iterator<Item = &str> {
        let mut seen = BTreeSet::new();

        self.shared_extension_values()
            .chain(
                self.generated_extension_values()
                    .flat_map(|release| self.release_extension_values(release)),
            )
            .filter(move |fhir_type| seen.insert(*fhir_type))
    }

    /// Whether `definition` is of a shared type.
    pub(super) fn has(&self, definition: &StructureDefinition) -> bool {
        is_data_type(definition)
            && definition
                .id
                .as_ref()
                .is_some_and(|id| self.types.contains_key(id))
    }

    /// The Rust types generated from the shared definitions.
    pub(super) fn type_names(&self) -> impl Iterator<Item = &String> {
        self.types.values().flatten()
    }

    /// Whether the type named `name`, generated from a resource, is shared.
    pub(super) fn has_type_from_resource(&self, name: &str) -> bool {
        self.types_from_resources.contains_key(name)
    }

    /// Whether the struct of the resource whose definition has the id `id` is
    /// shared: the entry of `types_from_resources` that maps to itself. It
    /// then has no release of its own.
    pub(super) fn has_resource(&self, id: &str) -> bool {
        self.types_from_resources
            .get(id)
            .is_some_and(|resource| resource == id)
    }

    /// The resources whose own struct is shared, in the oldest release's
    /// order: the version-agnostic resources.
    pub(super) fn resources(&self) -> impl Iterator<Item = &str> {
        self.types_from_resources
            .keys()
            .map(String::as_str)
            .filter(|name| self.has_resource(name))
    }

    /// Whether a model is generated for `release`.
    pub(super) fn has_model(&self, release: &str) -> bool {
        self.models.iter().any(|model| model == release)
    }

    /// How generated code names `release`.
    pub(super) fn names(&self, release: &str) -> ReleaseNames {
        ReleaseNames {
            variant: format_ident!("{}", release_variant(release)),
            module: format_ident!("{release}"),
            feature: self.features.get(release).cloned(),
        }
    }

    /// How generated code names each release with a model, oldest first: one
    /// record per release, from which each list of per-release arms is made.
    pub(super) fn modeled(&self) -> Vec<ReleaseNames> {
        self.releases
            .iter()
            .filter(|release| self.has_model(release))
            .map(|release| self.names(release))
            .collect()
    }

    /// The `FHIRRelease` variant of each release without a model.
    pub(super) fn unmodeled(&self) -> Vec<Ident> {
        self.releases
            .iter()
            .filter(|release| !self.has_model(release))
            .map(|release| format_ident!("{}", release_variant(release)))
            .collect()
    }

    /// Checks that every definition `required` is shared: a resource's own
    /// struct, or a data type. They are the definitions that belong to no
    /// release, such as Haste Health's own.
    ///
    /// # Errors
    ///
    /// Names each one that is not shared, with why.
    pub fn require(&self, required: &[StructureDefinition]) -> Result<(), String> {
        let unshared: Vec<String> = required
            .iter()
            .filter(|definition| definition.is_generated())
            .filter_map(|definition| definition.id.as_deref())
            .filter(|id| !self.has_resource(id) && !self.types.contains_key(*id))
            .map(|id| {
                let reason = self
                    .types_from_resources_per_release
                    .get(id)
                    .or_else(|| self.per_release.get(id))
                    .map_or("it is in no release's definitions", String::as_str);

                format!("`{id}` must be the same in every release, and is not: {reason}")
            })
            .collect();

        if unshared.is_empty() {
            Ok(())
        } else {
            Err(unshared.join("; "))
        }
    }

    /// Whether any type generated from the resource `definition` is shared.
    pub(super) fn has_types_from(&self, definition: &StructureDefinition) -> bool {
        definition.id.as_ref().is_some_and(|id| {
            self.types_from_resources
                .values()
                .any(|resource| resource == id)
        })
    }

    /// The shared types generated from resources.
    pub(super) fn type_from_resource_names(&self) -> impl Iterator<Item = &String> {
        self.types_from_resources.keys()
    }

    /// The shared-types manifest: what is shared, which codes a release added
    /// to a shared value set, and why every other data type, value set and
    /// type generated inside a resource is not shared. It is checked in beside the shared module, so a release
    /// that changes a data type shows as a type that left `types`.
    ///
    /// # Errors
    ///
    /// Returns an error if the manifest cannot be written as JSON.
    pub fn manifest(&self) -> Result<String, String> {
        #[derive(Serialize)]
        struct Manifest<'a> {
            releases: &'a [String],
            types: BTreeSet<&'a str>,
            value_sets: BTreeMap<&'a str, ValueSet<'a>>,
            per_release: &'a BTreeMap<String, String>,
            value_sets_per_release: &'a BTreeMap<String, String>,
            /// The resources whose own struct is shared.
            resources: BTreeSet<&'a str>,
            resources_per_release: BTreeMap<&'a str, &'a str>,
            /// The shared types generated inside resources.
            types_in_resources: BTreeSet<&'a str>,
            types_in_resources_per_release: BTreeMap<&'a str, &'a str>,
            extension_values: ExtensionValueTypes<'a>,
            /// The resource types some release does not define, with the
            /// releases that do.
            resource_types: BTreeMap<&'a str, Vec<&'a str>>,
        }

        /// The types an extension's value can be: the shared ones, and for
        /// each release the ones it defines its own way.
        #[derive(Serialize)]
        struct ExtensionValueTypes<'a> {
            shared: &'a [String],
            per_release: BTreeMap<&'a str, &'a [String]>,
        }

        #[derive(Serialize)]
        struct ValueSet<'a> {
            #[serde(rename = "type")]
            type_: String,
            /// Code, to the first release that has it.
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            added: &'a BTreeMap<String, String>,
        }

        // Why each type generated from a resource is not shared: the
        // resources' own structs, or the types inside them.
        let per_release = |resources: bool| -> BTreeMap<&str, &str> {
            self.types_from_resources_per_release
                .iter()
                .filter(|(name, _)| self.resource_ids.contains(*name) == resources)
                .map(|(name, reason)| (name.as_str(), reason.as_str()))
                .collect()
        };

        let manifest = Manifest {
            releases: &self.releases,
            types: self.types.keys().map(String::as_str).collect(),
            value_sets: self
                .value_sets
                .iter()
                .map(|(url, value_set)| {
                    (
                        url.as_str(),
                        ValueSet {
                            type_: value_set.type_name(),
                            added: &value_set.added,
                        },
                    )
                })
                .collect(),
            per_release: &self.per_release,
            value_sets_per_release: &self.value_sets_per_release,
            resources: self.resources().collect(),
            resources_per_release: per_release(true),
            types_in_resources: self
                .types_from_resources
                .keys()
                .map(String::as_str)
                .filter(|name| !self.has_resource(name))
                .collect(),
            types_in_resources_per_release: per_release(false),
            extension_values: ExtensionValueTypes {
                shared: &self.extension.shared,
                per_release: self
                    .extension
                    .per_release
                    .iter()
                    .map(|(release, values)| (release.as_str(), values.types.as_slice()))
                    .collect(),
            },
            resource_types: self
                .resource_types
                .iter()
                .map(|resource_type| {
                    let releases: Vec<&str> = self
                        .releases
                        .iter()
                        .enumerate()
                        .filter(|(number, _)| resource_type.releases & (1 << number) != 0)
                        .map(|(_, release)| release.as_str())
                        .collect();

                    (resource_type.resource_type.as_str(), releases)
                })
                .filter(|(_, releases)| releases.len() < self.releases.len())
                .collect(),
        };

        serde_json::to_string_pretty(&manifest)
            .map(|json| json + "\n")
            .map_err(|e| e.to_string())
    }
}

/// The resource types of every release: the oldest release's in its order,
/// then the ones each later release adds, each with the releases that define
/// it. A release's own types keep their order among themselves, which is the
/// order `ResourceType` compares in.
fn every_resource_type(releases: &[Release]) -> Result<Vec<SharedResourceType>, String> {
    if releases.len() > u8::BITS as usize {
        return Err(format!(
            "a resource type records at most {} releases",
            u8::BITS
        ));
    }

    let mut resource_types: IndexMap<&str, SharedResourceType> = IndexMap::new();

    for (number, release) in releases.iter().enumerate() {
        for (resource_type, rust_type_name) in &release.resources {
            resource_types
                .entry(rust_type_name)
                .or_insert_with(|| SharedResourceType {
                    resource_type: resource_type.clone(),
                    rust_type_name: rust_type_name.clone(),
                    releases: 0,
                })
                .releases |= 1 << number;
        }
    }

    Ok(resource_types.into_values().collect())
}

/// The types generated from resources: a resource's own struct, a backbone
/// element, or the choice of a `value[x]`.
struct TypesFromResources {
    /// The shared ones, to the id of their resource's definition.
    shared: IndexMap<String, String>,
    /// Why each other one is not shared.
    per_release: BTreeMap<String, String>,
}

impl TypesFromResources {
    /// Compares what `oldest` generates inside each of its resources with
    /// what the `later` releases do. `shared_types` are the names of the
    /// shared data types, and `value_sets` the shared value sets.
    fn of(
        oldest: &Release,
        later: &[Release],
        shared_types: &BTreeSet<&str>,
        value_sets: &BTreeMap<String, BoundValueSet>,
    ) -> Result<Self, String> {
        let mut still_shareable: IndexMap<String, (&str, Vec<Dependency>)> = IndexMap::new();
        let mut why_not_shared = BTreeMap::new();

        for (id, definition) in &oldest.resource_definitions {
            let generated = oldest.generate(definition)?;
            let others = later
                .iter()
                .map(|release| {
                    release
                        .resource_definitions
                        .get(id)
                        .map(|other| release.generate(other))
                        .transpose()
                        .map(|other| (release.name, other))
                })
                .collect::<Result<Vec<_>, _>>()?;

            for (name, generated) in generated.types {
                let source = generated.code.to_string();
                let differs = others.iter().find_map(|(release, other)| {
                    match other.as_ref().and_then(|other| other.types.get(&name)) {
                        None => Some(format!("not in {release}")),
                        Some(other) if other.code.to_string() != source => {
                            Some(format!("its generated code differs in {release}"))
                        }
                        Some(_) => None,
                    }
                });

                match differs {
                    Some(reason) => {
                        why_not_shared.insert(name, reason);
                    }
                    None => {
                        still_shareable.insert(name, (id.as_str(), generated.depends_on));
                    }
                }
            }
        }

        // Unlike a data type, one generated type is shared at a time, and the
        // candidates are keyed by the Rust name a dependency carries. A named
        // type is shared as a data type, or as another candidate. `Extension`
        // is among the shared data types by now.
        why_not_shared.extend(remove_dependents(
            &mut still_shareable,
            |still_shareable, dependency| match dependency {
                Dependency::ValueSet { url, type_name } if !value_sets.contains_key(url) => {
                    Some(format!("binds `{type_name}`, which is not shared"))
                }
                Dependency::Type(ty)
                    if !shared_types.contains(ty.as_str()) && !still_shareable.contains_key(ty) =>
                {
                    Some(format!("names `{ty}`, which is not shared"))
                }
                Dependency::ValueSet { .. } | Dependency::Type(_) => None,
            },
        ));

        Ok(Self {
            shared: still_shareable
                .into_iter()
                .map(|(name, (id, _))| (name, id.to_string()))
                .collect(),
            per_release: why_not_shared,
        })
    }
}

/// `Extension` as the releases define it.
struct Extension {
    /// The Rust types generated for it.
    names: Vec<String>,
    values: ExtensionValues,
}

impl ExtensionValues {
    /// The values of `Extension` in `releases`, split by whether every
    /// release can hold the type as the same type. `None` when the oldest
    /// release defines no `Extension`.
    ///
    /// A shared type one release does not list (R5 defines `Contributor` as
    /// R4 does, and its extensions cannot hold one) is a value of the releases
    /// that list it, so the others refuse it.
    ///
    /// `Extension` may differ between releases in the types of its value and
    /// nothing else: it is generated from the oldest release's definition.
    fn of(
        releases: &[Release],
        is_shared: impl Fn(&str) -> bool,
    ) -> Result<Option<Extension>, String> {
        fn rest(definition: &StructureDefinition) -> Vec<impl PartialEq + '_> {
            elements(definition)
                .iter()
                .filter(|element| element.path.as_deref() != Some(EXTENSION_VALUE))
                .map(|element| (element.path.as_deref(), shape(element)))
                .collect()
        }

        let Some(oldest) = releases[0].data_types.get(EXTENSION) else {
            return Ok(None);
        };

        // What each release lists.
        let listed = releases
            .iter()
            .map(|release| {
                let definition = release
                    .data_types
                    .get(EXTENSION)
                    .ok_or_else(|| format!("release '{}' defines no `Extension`", release.name))?;

                if rest(definition) != rest(oldest) {
                    return Err(format!(
                        "`Extension` differs in {} in more than its value",
                        release.name
                    ));
                }

                Ok(elements(definition)
                    .iter()
                    .filter(|element| element.path.as_deref() == Some(EXTENSION_VALUE))
                    .flat_map(|element| &element.type_)
                    .filter_map(|ty| ty.code.as_deref())
                    .collect::<Vec<&str>>())
            })
            .collect::<Result<Vec<_>, String>>()?;

        let in_every_release = |fhir_type: &str| {
            is_shared(fhir_type) && listed.iter().all(|types| types.contains(&fhir_type))
        };
        let own = |types: &[&str]| {
            types
                .iter()
                .copied()
                .filter(|fhir_type| !in_every_release(fhir_type))
                .map(str::to_string)
                .collect()
        };

        let values = Self {
            shared: listed[0]
                .iter()
                .copied()
                .filter(|fhir_type| in_every_release(fhir_type))
                .map(str::to_string)
                .collect(),
            per_release: releases
                .iter()
                .zip(&listed)
                .map(|(release, types)| {
                    (
                        release.name.to_string(),
                        ReleaseValues {
                            types: own(types),
                            generated: release.generated,
                        },
                    )
                })
                .collect(),
        };

        Ok(Some(Extension {
            names: releases[0].generate(oldest)?.names,
            values,
        }))
    }
}

/// Removes from `candidates` each one that names something unshared, and
/// returns why each one is not shared. `unshared` is why what a candidate
/// names is not shared, if it is not, given the candidates still left: each
/// one removed can unshare those that name it.
fn remove_dependents<K, V>(
    candidates: &mut IndexMap<K, V>,
    unshared: impl Fn(&IndexMap<K, V>, &Dependency) -> Option<String>,
) -> BTreeMap<String, String>
where
    K: Clone + Hash + Eq + ToString,
    V: DependsOn,
{
    let mut removed = BTreeMap::new();

    while let Some((key, reason)) = candidates.iter().find_map(|(key, candidate)| {
        candidate
            .depends_on()
            .find_map(|dependency| unshared(candidates, dependency))
            .map(|reason| (key.clone(), reason))
    }) {
        candidates.shift_remove(&key);
        removed.insert(key.to_string(), reason);
    }

    removed
}

/// Removes from `shared` the data types that name an unshared type or bind an
/// unshared value set, and returns why each one is not shared.
fn remove_dependent_data_types(
    shared: &mut IndexMap<&str, Generated>,
    value_sets_per_release: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    // The definition each Rust type is generated from.
    let definition_of: HashMap<String, &str> = shared
        .iter()
        .flat_map(|(id, generated)| generated.names.iter().map(|name| (name.clone(), *id)))
        .collect();

    // Unlike a type inside a resource, a data type is shared whole, and the
    // candidates are keyed by definition id: a dependency's Rust name is
    // looked up as its definition, which has to be a candidate still.
    remove_dependents(shared, |shared, dependency| match dependency {
        // `Extension` is no candidate, and shared whatever this comparison
        // finds: it is compared apart, and holds each release's own values.
        Dependency::Type(name) if name == EXTENSION => None,
        Dependency::Type(name) => {
            let definition = definition_of.get(name).copied();

            (!definition.is_some_and(|id| shared.contains_key(id))).then(|| {
                format!(
                    "names `{}`, which is not shared",
                    definition.unwrap_or(name)
                )
            })
        }
        Dependency::ValueSet { url, .. } => {
            let reason = value_sets_per_release.get(url)?;

            Some(format!("binds `{url}`, and {reason}"))
        }
    })
}

/// A data type as the oldest release generates it, when every release
/// generates the same code for it, or else why the type is not shared.
///
/// Only a type every release has is generated, so the comparison does not
/// depend on the generator handling what one release alone defines.
fn generated_alike(
    id: &str,
    definition: &StructureDefinition,
    oldest: &Release,
    later: &[Release],
) -> Result<Result<Generated, String>, String> {
    if let Some(release) = later
        .iter()
        .find(|release| !release.data_types.contains_key(id))
    {
        return Ok(Err(format!("not in {}", release.name)));
    }

    let generated = oldest.generate(definition)?;

    for release in later {
        let other = &release.data_types[id];

        if release.generate(other)?.code != generated.code {
            return Ok(Err(difference(definition, other, release.name)));
        }
    }

    Ok(Ok(generated))
}

/// Whether Rust code is generated for the definition as a data type.
fn is_data_type(definition: &StructureDefinition) -> bool {
    matches!(
        definition.kind.as_deref(),
        Some("primitive-type" | "complex-type")
    ) && definition.is_generated()
}

fn elements(definition: &StructureDefinition) -> &[ElementDefinition] {
    definition
        .snapshot
        .as_ref()
        .map_or(&[], |snapshot| snapshot.element.as_slice())
}

fn codes<'a>(release: &'a Release, url: &str) -> impl Iterator<Item = &'a terminology::Code> {
    release
        .bound
        .get(url)
        .into_iter()
        .flat_map(|value_set| &value_set.codes)
}

/// Why the value set at `url` of the oldest release is not shared, if it is
/// not: a later release has no bound code type for it, names the type another
/// way, or lacks a code the release before it has. A release may only add
/// codes.
fn unshared_value_set(url: &str, releases: &[Release]) -> Option<String> {
    let name = releases[0].bound[url].type_name();

    releases[1..]
        .iter()
        .find_map(|release| match release.bound.get(url) {
            None => Some(format!("it has no bound code type in {}", release.name)),
            Some(value_set) if value_set.type_name() != name => Some(format!(
                "its type is `{}` in {}",
                value_set.type_name(),
                release.name
            )),
            Some(_) => None,
        })
        .or_else(|| {
            releases.windows(2).find_map(|pair| {
                let kept: BTreeSet<&str> = codes(&pair[1], url).map(|c| c.code.as_str()).collect();

                codes(&pair[0], url)
                    .find(|code| !kept.contains(code.code.as_str()))
                    .map(|code| format!("`{}` is not a code of it in {}", code.code, pair[1].name))
            })
        })
}

/// The value set at `url` with the codes of every release. A code keeps the
/// display of the first release that has it, which is recorded unless it is
/// the oldest.
fn every_code(url: &str, releases: &[Release]) -> BoundValueSet {
    let mut all = BTreeMap::new();
    let mut added = BTreeMap::new();

    for (index, release) in releases.iter().enumerate() {
        for code in codes(release, url) {
            all.entry(code.code.as_str()).or_insert_with(|| {
                if index > 0 {
                    added.insert(code.code.clone(), release.name.to_string());
                }

                code.clone()
            });
        }
    }

    BoundValueSet {
        id: releases[0].bound[url].id.clone(),
        codes: all.into_values().collect(),
        added,
    }
}

/// What an element contributes to the generated code.
fn shape(element: &ElementDefinition) -> impl PartialEq + '_ {
    (
        element.min,
        element.max.as_deref(),
        element
            .type_
            .iter()
            .map(|ty| (ty.code.as_deref(), &ty.target_profile))
            .collect::<Vec<_>>(),
        element
            .binding
            .as_ref()
            .filter(|binding| binding.strength.as_deref() == Some("required"))
            .and_then(|binding| binding.value_set.as_deref()?.split('|').next()),
        element.content_reference.as_deref(),
    )
}

/// Names the first element that differs between a type's definition in the
/// oldest release and in `release`, for the manifest.
fn difference(oldest: &StructureDefinition, other: &StructureDefinition, release: &str) -> String {
    fn by_path(definition: &StructureDefinition) -> HashMap<&str, &ElementDefinition> {
        elements(definition)
            .iter()
            .filter_map(|element| Some((element.path.as_deref()?, element)))
            .collect()
    }
    let (in_oldest, in_other) = (by_path(oldest), by_path(other));

    elements(oldest)
        .iter()
        .filter_map(|element| element.path.as_deref())
        .find_map(|path| match in_other.get(path) {
            None => Some(format!("`{path}` is not in {release}")),
            Some(element) if shape(element) != shape(in_oldest[path]) => {
                Some(format!("`{path}` differs in {release}"))
            }
            Some(_) => None,
        })
        .or_else(|| {
            elements(other)
                .iter()
                .filter_map(|element| element.path.as_deref())
                .find(|path| !in_oldest.contains_key(path))
                .map(|path| format!("`{path}` is new in {release}"))
        })
        .unwrap_or_else(|| format!("its generated code differs in {release}"))
}

/// `tokens` without its `#[doc = ...]` attributes.
fn without_docs(tokens: TokenStream) -> TokenStream {
    let mut kept = Vec::new();
    let mut tokens = tokens.into_iter().peekable();

    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Punct(ref punct) if punct.as_char() == '#' => {
                if matches!(tokens.peek(), Some(TokenTree::Group(group)) if is_doc(group)) {
                    tokens.next();
                } else {
                    kept.push(token);
                }
            }
            TokenTree::Group(group) => kept.push(TokenTree::Group(Group::new(
                group.delimiter(),
                without_docs(group.stream()),
            ))),
            token => kept.push(token),
        }
    }

    kept.into_iter().collect()
}

fn is_doc(attribute: &Group) -> bool {
    attribute.delimiter() == Delimiter::Bracket
        && matches!(
            attribute.stream().into_iter().next(),
            Some(TokenTree::Ident(name)) if name == "doc"
        )
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn element(path: &str, type_: &str) -> Value {
        json!({ "id": path, "path": path, "min": 0, "max": "1", "type": [{ "code": type_ }] })
    }

    /// A complex type named `id` with one element per `(name, type)`.
    fn complex(id: &str, fields: &[(&str, &str)]) -> Value {
        let mut elements =
            vec![json!({ "id": id, "path": id, "definition": format!("About {id}") })];
        elements.extend(
            fields
                .iter()
                .map(|(name, type_)| element(&format!("{id}.{name}"), type_)),
        );

        json!({
            "resourceType": "StructureDefinition",
            "id": id,
            "type": id,
            "kind": "complex-type",
            "derivation": "specialization",
            "snapshot": { "element": elements }
        })
    }

    fn string() -> Value {
        json!({
            "resourceType": "StructureDefinition",
            "id": "string",
            "type": "string",
            "kind": "primitive-type",
            "derivation": "specialization",
            "snapshot": { "element": [
                { "id": "string", "path": "string" },
                {
                    "id": "string.value",
                    "path": "string.value",
                    "min": 0,
                    "max": "1",
                    "type": [{ "code": "http://hl7.org/fhirpath/System.String" }]
                }
            ] }
        })
    }

    /// A type with a `code` element bound to a value set of `codes`.
    fn with_codes(id: &str, codes: &[&str]) -> Vec<Value> {
        let url = format!("http://example.org/ValueSet/{id}-status");
        let mut definition = complex(id, &[]);
        definition["snapshot"]["element"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id": format!("{id}.status"),
                "path": format!("{id}.status"),
                "min": 0,
                "max": "1",
                "type": [{ "code": "code" }],
                "binding": { "strength": "required", "valueSet": format!("{url}|1.0") }
            }));

        vec![
            definition,
            json!({
                "resourceType": "ValueSet",
                "id": format!("{id}-status"),
                "url": url,
                "compose": { "include": [{
                    "system": "http://example.org/CodeSystem/status",
                    "concept": codes.iter().map(|code| json!({ "code": code })).collect::<Vec<_>>()
                }] }
            }),
        ]
    }

    fn code() -> Value {
        let mut code = string();
        code["id"] = json!("code");
        code["type"] = json!("code");
        code["snapshot"]["element"][0] = json!({ "id": "code", "path": "code" });
        code["snapshot"]["element"][1]["id"] = json!("code.value");
        code["snapshot"]["element"][1]["path"] = json!("code.value");
        code
    }

    fn compare(oldest: Vec<Value>, newest: Vec<Value>) -> Shared {
        let (oldest, newest) = (
            Definitions::from_resources(oldest),
            Definitions::from_resources(newest),
        );

        Shared::compare(&[
            candidate("r4", &oldest, true),
            candidate("r5", &newest, false),
        ])
        .expect("the releases compare")
    }

    fn candidate<'a>(
        name: &'a str,
        definitions: &'a Definitions,
        generated: bool,
    ) -> Candidate<'a> {
        Candidate {
            name,
            definitions,
            generated,
            feature: None,
        }
    }

    /// `Extension`, whose value is one of `values`.
    fn extension(values: &[&str]) -> Value {
        let mut extension = complex("Extension", &[("url", "string")]);
        extension["snapshot"]["element"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id": EXTENSION_VALUE,
                "path": EXTENSION_VALUE,
                "min": 0,
                "max": "1",
                "type": values.iter().map(|value| json!({ "code": value })).collect::<Vec<_>>()
            }));
        extension
    }

    #[test]
    fn a_type_with_the_same_elements_is_shared_whatever_its_documentation() {
        let mut reworded = complex("Coding", &[("display", "string")]);
        reworded["snapshot"]["element"][0]["definition"] = json!("Reworded in R5");

        let shared = compare(
            vec![string(), complex("Coding", &[("display", "string")])],
            vec![string(), reworded],
        );

        assert_eq!(shared.releases, ["r4", "r5"]);
        assert_eq!(
            shared.types.keys().collect::<Vec<_>>(),
            ["string", "Coding"]
        );
        assert_eq!(shared.types["string"], ["FHIRString"]);
        assert!(shared.per_release.is_empty());
    }

    #[test]
    fn a_type_that_changed_or_is_in_one_release_is_not_shared() {
        let shared = compare(
            vec![
                string(),
                complex("Dosage", &[("text", "string")]),
                complex("Population", &[("age", "string")]),
            ],
            vec![
                string(),
                complex("Dosage", &[("text", "string"), ("asNeeded", "string")]),
                complex("RatioRange", &[("low", "string")]),
            ],
        );

        assert_eq!(shared.types.keys().collect::<Vec<_>>(), ["string"]);
        assert_eq!(
            shared.per_release,
            BTreeMap::from([
                (
                    "Dosage".to_string(),
                    "`Dosage.asNeeded` is new in r5".to_string()
                ),
                ("Population".to_string(), "not in r5".to_string()),
                ("RatioRange".to_string(), "not in r4".to_string()),
            ])
        );
    }

    #[test]
    fn a_type_that_names_an_unshared_type_is_not_shared_and_extension_is_the_exception() {
        let definitions = |dosage_field: &str| {
            vec![
                string(),
                complex("Dosage", &[(dosage_field, "string")]),
                // Names Dosage, which differs.
                complex("Timing", &[("dose", "Dosage")]),
                // Names Timing, which names Dosage.
                complex("Schedule", &[("timing", "Timing")]),
                extension(&["string", "Dosage"]),
                complex("Element", &[("extension", "Extension")]),
            ]
        };

        let shared = compare(definitions("text"), definitions("note"));

        assert_eq!(
            shared.types.keys().collect::<Vec<_>>(),
            ["string", "Element", "Extension"]
        );
        assert_eq!(
            shared.per_release["Timing"],
            "names `Dosage`, which is not shared"
        );
        assert_eq!(
            shared.per_release["Schedule"],
            "names `Timing`, which is not shared"
        );
    }

    #[test]
    fn a_bound_value_set_lists_the_codes_of_every_release_and_who_added_them() {
        let definitions = |codes: &[&str]| {
            let mut definitions = vec![string(), code()];
            definitions.extend(with_codes("Quantity", codes));
            definitions
        };

        let shared = compare(definitions(&["<", ">"]), definitions(&["<", ">", "ad"]));

        assert!(shared.types.contains_key("Quantity"));

        let value_set = &shared.value_sets["http://example.org/ValueSet/Quantity-status"];
        assert_eq!(
            value_set
                .codes
                .iter()
                .map(|code| code.code.as_str())
                .collect::<Vec<_>>(),
            ["<", ">", "ad"]
        );
        assert_eq!(
            value_set.added,
            BTreeMap::from([("ad".to_string(), "r5".to_string())])
        );

        let manifest: Value = serde_json::from_str(&shared.manifest().unwrap()).unwrap();
        assert_eq!(
            manifest["value_sets"]["http://example.org/ValueSet/Quantity-status"],
            json!({ "type": "QuantityStatus", "added": { "ad": "r5" } })
        );
    }

    #[test]
    fn a_type_whose_value_set_loses_a_code_is_not_shared() {
        let definitions = |codes: &[&str]| {
            let mut definitions = vec![string(), code()];
            definitions.extend(with_codes("Quantity", codes));
            definitions
        };

        let shared = compare(definitions(&["<", ">"]), definitions(&["<"]));

        assert!(!shared.types.contains_key("Quantity"));
        assert!(shared.value_sets.is_empty());
        assert_eq!(
            shared.per_release["Quantity"],
            "binds `http://example.org/ValueSet/Quantity-status`, and `>` is not a code of it in r5"
        );
    }

    #[test]
    fn a_value_set_is_shared_whatever_binds_it() {
        const URL: &str = "http://example.org/ValueSet/Outcome-status";

        // `Outcome` gains an element in R5, so it is not shared. Its value
        // set is, and so is the one nothing binds.
        let definitions = |fields: &[(&str, &str)], codes: &[&str]| {
            let mut bound = with_codes("Outcome", codes);
            let fields = complex("Outcome", fields);
            bound[0]["snapshot"]["element"]
                .as_array_mut()
                .unwrap()
                .extend(fields["snapshot"]["element"].as_array().unwrap()[1..].to_vec());

            let mut definitions = vec![string(), code()];
            definitions.extend(bound);
            definitions.push(with_codes("Unbound", &["a"]).remove(1));
            definitions
        };

        let shared = compare(
            definitions(&[], &["error", "fatal"]),
            definitions(&[("note", "string")], &["error", "fatal", "success"]),
        );

        assert!(!shared.types.contains_key("Outcome"));
        assert_eq!(
            shared.value_sets[URL].added,
            BTreeMap::from([("success".to_string(), "r5".to_string())])
        );
        assert!(
            shared
                .value_sets
                .contains_key("http://example.org/ValueSet/Unbound-status")
        );
        assert!(shared.value_sets_per_release.is_empty());
    }

    #[test]
    fn a_value_set_a_release_changes_is_not_shared_and_the_manifest_says_why() {
        let value_set = |id: &str, codes: &[&str]| with_codes(id, codes).remove(1);
        let url = |id: &str| format!("http://example.org/ValueSet/{id}-status");

        let mut renamed = value_set("Renamed", &["a"]);
        renamed["id"] = json!("other-name");

        let shared = compare(
            vec![
                value_set("Kept", &["a"]),
                value_set("Gone", &["a"]),
                value_set("Renamed", &["a"]),
                value_set("Narrowed", &["a", "b"]),
            ],
            vec![
                value_set("Kept", &["a"]),
                renamed,
                value_set("Narrowed", &["a"]),
            ],
        );

        assert_eq!(shared.value_sets.keys().collect::<Vec<_>>(), [&url("Kept")]);

        let manifest: Value = serde_json::from_str(&shared.manifest().unwrap()).unwrap();
        assert_eq!(
            manifest["value_sets_per_release"],
            json!({
                url("Gone"): "it has no bound code type in r5",
                url("Renamed"): "its type is `OtherName` in r5",
                url("Narrowed"): "`b` is not a code of it in r5",
            })
        );
    }

    /// A resource `id` with an element for each `(path under it, type)`. An
    /// element of type `BackboneElement` holds the ones under its path.
    fn resource(id: &str, fields: &[(&str, &str)]) -> Value {
        let mut elements = vec![json!({ "id": id, "path": id })];
        elements.extend(
            fields
                .iter()
                .map(|(path, type_)| element(&format!("{id}.{path}"), type_)),
        );

        json!({
            "resourceType": "StructureDefinition",
            "id": id,
            "type": id,
            "kind": "resource",
            "abstract": false,
            "derivation": "specialization",
            "snapshot": { "element": elements }
        })
    }

    #[test]
    fn a_type_generated_inside_a_resource_is_shared_like_a_data_type() {
        let definitions = |title: &str, gone: Option<Value>| {
            let mut definitions = vec![
                string(),
                code(),
                resource(
                    "Outcome",
                    &[
                        ("contained", "Resource"),
                        ("issue", "BackboneElement"),
                        ("issue.diagnostics", "string"),
                    ],
                ),
                resource(
                    "Report",
                    &[("section", "BackboneElement"), ("section.title", title)],
                ),
            ];
            definitions.extend(gone);
            definitions
        };
        let gone = resource(
            "Gone",
            &[("part", "BackboneElement"), ("part.name", "string")],
        );

        let shared = compare(definitions("string", Some(gone)), definitions("code", None));

        // A resource that holds a resource stays its release's; what is
        // generated inside it is shared.
        assert_eq!(
            shared.types_from_resources,
            IndexMap::from([("OutcomeIssue".to_string(), "Outcome".to_string())])
        );
        assert!(shared.has_type_from_resource("OutcomeIssue"));
        assert!(!shared.has_type_from_resource("Outcome"));
        assert!(!shared.has_resource("Outcome"));

        let manifest: Value = serde_json::from_str(&shared.manifest().unwrap()).unwrap();
        assert_eq!(manifest["resources"], json!([]));
        assert_eq!(
            manifest["resources_per_release"],
            json!({
                "Outcome": "names `Resource`, which is not shared",
                "Report": "names `ReportSection`, which is not shared",
                "Gone": "not in r5",
            })
        );
        assert_eq!(manifest["types_in_resources"], json!(["OutcomeIssue"]));
        assert_eq!(
            manifest["types_in_resources_per_release"],
            json!({
                "ReportSection": "its generated code differs in r5",
                "GonePart": "not in r5",
            })
        );
    }

    /// A resource every release generates alike from shared types is shared
    /// itself, with what is generated inside it: it holds no resource, which
    /// would be its release's. A definition that must be shared and is not
    /// fails the generation.
    #[test]
    fn a_resource_that_holds_no_resource_is_shared() {
        let member = || {
            resource(
                "Member",
                &[
                    ("user", "string"),
                    ("role", "BackboneElement"),
                    ("role.name", "string"),
                ],
            )
        };
        let holder = || resource("Holder", &[("contained", "Resource")]);
        let changed = |field: &str| resource("Changed", &[(field, "string")]);
        let definitions = |field: &str| vec![string(), member(), holder(), changed(field)];

        let shared = compare(definitions("name"), definitions("title"));

        assert!(shared.has_resource("Member"));
        assert!(
            shared.has_type_from_resource("Member") && shared.has_type_from_resource("MemberRole")
        );
        // An element inside a shared resource is not a resource.
        assert!(!shared.has_resource("MemberRole"));
        assert!(!shared.has_resource("Holder") && !shared.has_resource("Changed"));

        let manifest: Value = serde_json::from_str(&shared.manifest().unwrap()).unwrap();
        assert_eq!(manifest["resources"], json!(["Member"]));
        assert_eq!(manifest["types_in_resources"], json!(["MemberRole"]));
        assert_eq!(
            manifest["resources_per_release"],
            json!({
                "Holder": "names `Resource`, which is not shared",
                "Changed": "its generated code differs in r5",
            })
        );

        let required = |definitions: Vec<Value>| -> Vec<StructureDefinition> {
            Definitions::from_resources(definitions).of_type().unwrap()
        };
        assert_eq!(shared.require(&required(vec![member(), string()])), Ok(()));
        assert_eq!(
            shared.require(&required(vec![member(), changed("name"), holder()])),
            Err(
                "`Changed` must be the same in every release, and is not: its generated code \
                 differs in r5; `Holder` must be the same in every release, and is not: names \
                 `Resource`, which is not shared"
                    .to_string()
            )
        );
    }

    /// What names a release that is behind a cargo feature is compiled only
    /// with it, and a build without it answers that it has no such resource.
    /// The releases in every build share an arm.
    #[test]
    fn what_names_a_release_behind_a_feature_is_compiled_only_with_it() {
        let definitions = || {
            Definitions::from_resources(vec![string(), resource("Member", &[("user", "string")])])
        };
        let (oldest, newest) = (definitions(), definitions());
        let generated = |feature| {
            let shared = Shared::compare(&[
                candidate("r4", &oldest, true),
                Candidate {
                    feature,
                    ..candidate("r6", &newest, true)
                },
            ])
            .expect("the releases compare");

            data_types::version_agnostic_resources(&shared).to_string()
        };
        let has = |code: &str, expected: TokenStream| code.contains(&expected.to_string());

        let gated = generated(Some("r6"));
        assert!(has(
            &gated,
            quote! { #[cfg(feature = "r6")] crate::Resource::R6(_) => None, }
        ));
        assert!(has(
            &gated,
            quote! { #[cfg(feature = "r6")] resource @ crate::Resource::R6(_) => Err(resource), }
        ));
        assert!(has(
            &gated,
            quote! { #[cfg(feature = "r6")] FHIRRelease::R6 => Some }
        ));
        assert!(has(
            &gated,
            quote! { #[cfg(not(feature = "r6"))] FHIRRelease::R6 => None, }
        ));
        assert!(has(&gated, quote! { crate::Resource::R4(_) => None, }));
        assert!(!gated.contains(r#""r4""#));

        let always = generated(None);
        assert!(!always.contains("cfg"));
        assert!(has(
            &always,
            quote! { crate::Resource::R4(_) | crate::Resource::R6(_) => None, }
        ));
        assert!(has(
            &always,
            quote! { resource @ (crate::Resource::R4(_) | crate::Resource::R6(_)) => Err(resource), }
        ));
    }

    /// What a type names is recorded where its fields' types are chosen: the
    /// model's types and bound value sets, and no Rust primitive.
    #[test]
    fn a_generated_type_records_the_types_and_value_sets_it_names() {
        let mut resources = with_codes("Quantity", &["<"]);
        resources.extend([
            string(),
            code(),
            resource(
                "Report",
                &[
                    ("title", "string"),
                    ("amount", "Quantity"),
                    ("section", "BackboneElement"),
                    ("section.text", "string"),
                ],
            ),
        ]);
        let definitions = Definitions::from_resources(resources);
        let release = Release::new(candidate("r4", &definitions, true)).unwrap();

        let depends_on = |definition: &StructureDefinition| -> Vec<(String, Vec<Dependency>)> {
            release
                .generate(definition)
                .unwrap()
                .types
                .into_iter()
                .map(|(name, generated)| (name, generated.depends_on))
                .collect()
        };
        let named = |name: &str| Dependency::Type(name.to_string());

        assert_eq!(
            depends_on(&release.resource_definitions["Report"]),
            [
                ("ReportSection".to_string(), vec![named("FHIRString")]),
                (
                    "Report".to_string(),
                    vec![
                        named("FHIRString"),
                        named("Quantity"),
                        named("ReportSection")
                    ]
                ),
            ]
        );
        assert_eq!(
            depends_on(&release.data_types["Quantity"]),
            [(
                "Quantity".to_string(),
                vec![Dependency::ValueSet {
                    url: "http://example.org/ValueSet/Quantity-status".to_string(),
                    type_name: "QuantityStatus".to_string(),
                }]
            )]
        );
        // The value of a primitive is a Rust type, which is none of the model's.
        assert_eq!(
            depends_on(&release.data_types["string"]),
            [("FHIRString".to_string(), vec![])]
        );
    }

    #[test]
    fn a_type_inside_a_resource_that_names_an_unshared_type_is_not_shared() {
        // `Dosage` differs between the releases. `OrderItemDetail` names it,
        // and `OrderItem` names `OrderItemDetail`.
        let definitions = |dosage_field: &str| {
            vec![
                string(),
                complex("Dosage", &[(dosage_field, "string")]),
                resource(
                    "Order",
                    &[
                        ("item", "BackboneElement"),
                        ("item.detail", "BackboneElement"),
                        ("item.detail.dose", "Dosage"),
                        ("note", "BackboneElement"),
                        ("note.text", "string"),
                    ],
                ),
            ]
        };

        let shared = compare(definitions("text"), definitions("patientInstruction"));

        assert_eq!(
            shared.type_from_resource_names().collect::<Vec<_>>(),
            ["OrderNote"]
        );
        assert_eq!(
            shared.types_from_resources_per_release["OrderItemDetail"],
            "names `Dosage`, which is not shared"
        );
        assert_eq!(
            shared.types_from_resources_per_release["OrderItem"],
            "names `OrderItemDetail`, which is not shared"
        );
    }

    #[test]
    fn an_extension_holds_the_shared_types_and_each_releases_own() {
        // `Dosage` differs between the releases, and only R5 has `RatioRange`.
        let definitions = |dosage_field: &str, own: &[Value], values: &[&str]| {
            let mut definitions = vec![
                string(),
                complex("Coding", &[("display", "string")]),
                complex("Dosage", &[(dosage_field, "string")]),
                extension(values),
            ];
            definitions.extend_from_slice(own);
            definitions
        };
        let (r4, r5) = (
            Definitions::from_resources(definitions("text", &[], &["string", "Coding", "Dosage"])),
            Definitions::from_resources(definitions(
                "note",
                &[complex("RatioRange", &[("low", "string")])],
                &["string", "Coding", "Dosage", "RatioRange"],
            )),
        );

        // Only R4 has a model, so only R4's own values get a variant.
        let shared =
            Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, false)]).unwrap();

        assert_eq!(
            shared.types["Extension"],
            ["ExtensionValueTypeChoice", "Extension"]
        );
        assert!(!shared.per_release.contains_key("Extension"));
        assert_eq!(
            shared.shared_extension_values().collect::<Vec<_>>(),
            ["string", "Coding"]
        );
        assert_eq!(shared.release_extension_values("r4"), ["Dosage"]);
        assert_eq!(
            shared.release_extension_values("r5"),
            ["Dosage", "RatioRange"]
        );
        assert_eq!(
            shared.generated_extension_values().collect::<Vec<_>>(),
            ["r4"]
        );
        assert_eq!(
            shared.extension_value_types().collect::<Vec<_>>(),
            ["string", "Coding", "Dosage"]
        );

        // With an R5 model its own values are read too, each type once.
        let shared =
            Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, true)]).unwrap();
        assert_eq!(
            shared.extension_value_types().collect::<Vec<_>>(),
            ["string", "Coding", "Dosage", "RatioRange"]
        );
    }

    /// R5 defines `Contributor` as R4 does and no longer lists it among the
    /// types an extension can hold, so it is R4's value and not every
    /// release's: an R5 extension holding one is refused.
    #[test]
    fn a_shared_type_one_release_does_not_list_is_a_value_of_the_others() {
        let definitions = |values: &[&str]| {
            Definitions::from_resources(vec![
                string(),
                complex("Coding", &[("display", "string")]),
                complex("Contributor", &[("name", "string")]),
                extension(values),
            ])
        };
        let (r4, r5) = (
            definitions(&["string", "Contributor", "Coding"]),
            definitions(&["string", "Coding"]),
        );

        let shared =
            Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, true)]).unwrap();

        assert!(shared.types.contains_key("Contributor"));
        assert_eq!(
            shared.shared_extension_values().collect::<Vec<_>>(),
            ["string", "Coding"]
        );
        assert_eq!(shared.release_extension_values("r4"), ["Contributor"]);
        assert!(shared.release_extension_values("r5").is_empty());
        assert_eq!(
            shared.generated_extension_values().collect::<Vec<_>>(),
            ["r4"]
        );
    }

    #[test]
    fn an_extension_that_differs_in_more_than_its_value_is_an_error() {
        let mut changed = extension(&["string"]);
        changed["snapshot"]["element"][1]["max"] = json!("*");

        let (r4, r5) = (
            Definitions::from_resources(vec![string(), extension(&["string"])]),
            Definitions::from_resources(vec![string(), changed]),
        );

        assert_eq!(
            Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, false)])
                .unwrap_err(),
            "`Extension` differs in r5 in more than its value"
        );
    }

    const HL7: &str = "../../../artifacts";

    /// An `OperationOutcome`'s issue is the same in R4 and R5, so an error is
    /// one list of issues whatever release answers it.
    #[test]
    fn r4_and_r5_share_the_issue_of_an_operation_outcome() {
        let load = |release: &str| {
            Definitions::load(&[
                format!("{HL7}/{release}/hl7-core/definitions/hl7/profiles-types.min.json"),
                format!("{HL7}/{release}/hl7-core/definitions/hl7/profiles-resources.min.json"),
                format!("{HL7}/{release}/hl7-core/definitions/hl7/valuesets.min.json"),
            ])
            .expect("definitions load")
        };
        let (r4, r5) = (load("r4"), load("r5"));

        let shared = Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, false)])
            .expect("the releases compare");

        assert_eq!(
            shared.types_from_resources["OperationOutcomeIssue"],
            "OperationOutcome"
        );
        assert!(shared.has_type_from_resource("BundleEntryRequest"));

        // `Binary` holds no resource and is the same in R5, so it is shared.
        // A resource with `contained` holds its release's resources.
        assert!(shared.has_resource("Binary"));
        assert!(!shared.has_resource("OperationOutcome"));
        assert_eq!(
            shared.types_from_resources_per_release["Patient"],
            "names `Resource`, which is not shared"
        );

        // An entry holds a resource, which is its release's.
        assert_eq!(
            shared.types_from_resources_per_release["BundleEntryResponse"],
            "names `Resource`, which is not shared"
        );
        // R5 adds an element to a parameter.
        assert_eq!(
            shared.types_from_resources_per_release["ParametersParameter"],
            "its generated code differs in r5"
        );
    }

    /// The releases this repository generates from.
    #[test]
    fn r4_and_r5_share_the_datatypes_hand_written_code_names() {
        let load = |release: &str| {
            Definitions::load(&[
                format!("{HL7}/{release}/hl7-core/definitions/hl7/profiles-types.min.json"),
                format!("{HL7}/{release}/hl7-core/definitions/hl7/valuesets.min.json"),
            ])
            .expect("definitions load")
        };
        let (r4, r5) = (load("r4"), load("r5"));

        let shared = Shared::compare(&[candidate("r4", &r4, true), candidate("r5", &r5, false)])
            .expect("the releases compare");

        for id in [
            "string",
            "positiveInt",
            "Coding",
            "CodeableConcept",
            "Reference",
            "Meta",
            "Quantity",
            "Timing",
        ] {
            assert!(shared.types.contains_key(id), "{id} is shared");
        }
        assert!(
            shared
                .type_names()
                .any(|name| name == "TimingRepeatBoundsTypeChoice")
        );

        // Changed in R5, and new in R5.
        for id in ["Dosage", "Attachment", "CodeableReference"] {
            assert!(!shared.types.contains_key(id), "{id} is not shared");
            assert!(shared.per_release.contains_key(id), "{id} has a reason");
        }

        // An extension holds R4's own types in R4's variant, and R5 has none
        // until it has a model.
        assert!(shared.types.contains_key("Extension"));
        assert!(shared.shared_extension_values().any(|ty| ty == "Coding"));
        assert!(shared.release_extension_values("r4").contains(&"Dosage"));
        assert!(
            shared
                .release_extension_values("r5")
                .contains(&"CodeableReference")
        );
        assert_eq!(
            shared.generated_extension_values().collect::<Vec<_>>(),
            ["r4"]
        );

        let comparator = &shared.value_sets["http://hl7.org/fhir/ValueSet/quantity-comparator"];
        assert_eq!(
            comparator.added,
            BTreeMap::from([("ad".to_string(), "r5".to_string())])
        );

        // Bound from a resource: the codes of an `OperationOutcome`'s issue.
        let issue_type = &shared.value_sets["http://hl7.org/fhir/ValueSet/issue-type"];
        assert_eq!(issue_type.type_name(), "IssueType");
        assert_eq!(
            issue_type.added.keys().collect::<Vec<_>>(),
            ["limited-filter", "success"]
        );

        // R5 takes codes from an encounter's status.
        assert_eq!(
            shared.value_sets_per_release["http://hl7.org/fhir/ValueSet/encounter-status"],
            "`arrived` is not a code of it in r5"
        );
    }
}
