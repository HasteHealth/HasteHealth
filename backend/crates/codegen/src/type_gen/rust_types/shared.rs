//! The data types a set of FHIR releases define the same way. They are
//! generated once, into a module of their own, and each release's module
//! re-exports them: `r4::generated::types::Coding` and the R5 one are then one
//! Rust type.
//!
//! A data type is shared when every release generates the same code for it,
//! documentation aside, and it names only shared types. A value set a shared
//! type binds may gain codes from one release to the next: its bound code type
//! lists the codes of every release, and which release added a code.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use indexmap::IndexMap;
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use quote::quote;
use serde::Serialize;

use super::data_types;
use super::terminology::{self, BoundValueSet};
use crate::definitions::{Definitions, ElementDefinition, ResourceTypes, StructureDefinition};

/// The module of the model the shared types are generated into.
pub(super) fn shared_module() -> TokenStream {
    quote! { crate::shared::generated }
}

/// Every shared type has extensions, and `Extension` is not shared: the values
/// it holds differ between releases. It is the one type a shared type may name
/// from outside the shared set.
const EXTENSION: &str = "Extension";

/// What a set of releases share.
#[derive(Debug, Clone)]
pub struct Shared {
    /// The releases compared, oldest first.
    pub releases: Vec<String>,
    /// The shared data types, in the oldest release's order: the id of each
    /// definition, to the names of the Rust types generated from it.
    pub(super) types: IndexMap<String, Vec<String>>,
    /// The value sets the shared types bind, by canonical. Each lists the
    /// codes of every release.
    pub(super) value_sets: BTreeMap<String, BoundValueSet>,
    /// Why each other data type is not shared.
    pub(super) per_release: BTreeMap<String, String>,
}

/// The data types of one release.
struct Release<'a> {
    name: &'a str,
    data_types: IndexMap<String, StructureDefinition>,
    bound: BTreeMap<String, BoundValueSet>,
    /// Canonical of each bound value set, to the name of its type.
    inlined: HashMap<String, String>,
    resource_types: ResourceTypes,
}

/// A data type as one release generates it.
struct Generated {
    names: Vec<String>,
    /// The code without its documentation, which differs between releases
    /// without the type differing.
    code: String,
}

impl<'a> Release<'a> {
    fn new(name: &'a str, definitions: &Definitions) -> Result<Self, String> {
        let structure_definitions: Vec<StructureDefinition> = definitions.of_type()?;
        let resource_types = ResourceTypes::new(&structure_definitions);

        let bound = terminology::bound_value_sets(definitions.of_type()?, definitions.of_type()?)?;

        Ok(Self {
            name,
            inlined: bound
                .iter()
                .map(|(url, value_set)| (url.clone(), value_set.type_name()))
                .collect(),
            bound,
            resource_types,
            data_types: structure_definitions
                .into_iter()
                .filter(is_data_type)
                .map(|definition| {
                    let id = definition
                        .id
                        .clone()
                        .ok_or("a data type's StructureDefinition has no id")?;

                    Ok((id, definition))
                })
                .collect::<Result<_, String>>()?,
        })
    }

    fn generate(&self, definition: &StructureDefinition) -> Result<Generated, String> {
        let generated =
            data_types::generate_definition(definition, &self.inlined, &self.resource_types)?;

        Ok(Generated {
            names: generated.names,
            code: without_docs(generated.code).to_string(),
        })
    }
}

impl Shared {
    /// Compares the definitions of `releases`, each a name and what its model
    /// is generated from, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if no release is given, a definition cannot be read,
    /// or generating a data type fails.
    pub fn compare(releases: &[(&str, &Definitions)]) -> Result<Self, String> {
        let releases = releases
            .iter()
            .map(|(name, definitions)| {
                Release::new(name, definitions).map_err(|e| format!("release '{name}': {e}"))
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

        let mut shared = IndexMap::new();
        for (id, definition) in &oldest.data_types {
            match generated_alike(id, definition, oldest, later)? {
                Ok(names) => {
                    shared.insert(id.as_str(), (definition, names));
                }
                Err(reason) => {
                    per_release.insert(id.clone(), reason);
                }
            }
        }

        // A type that names an unshared type, or binds a value set a later
        // release takes a code from, is not shared either. Each one removed
        // can unshare the types that name it.
        while let Some((id, reason)) = shared.iter().find_map(|(id, (definition, _))| {
            unshared_name(definition, |name| shared.contains_key(name))
                .map(|name| format!("names `{name}`, which is not shared"))
                .or_else(|| {
                    bindings(definition, &oldest.bound).find_map(|url| lost_code(url, &releases))
                })
                .map(|reason| (*id, reason))
        }) {
            per_release.insert(id.to_string(), reason);
            shared.shift_remove(id);
        }

        let value_sets = shared
            .values()
            .flat_map(|(definition, _)| bindings(definition, &oldest.bound))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|url| (url.to_string(), every_code(url, &releases)))
            .collect();

        Ok(Self {
            releases: releases
                .iter()
                .map(|release| release.name.to_string())
                .collect(),
            types: shared
                .into_iter()
                .map(|(id, (_, names))| (id.to_string(), names))
                .collect(),
            value_sets,
            per_release,
        })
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

    /// The shared-types manifest: what is shared, which codes a release added
    /// to a shared value set, and why every other data type is not shared. It
    /// is checked in beside the shared module, so a release that changes a
    /// data type shows as a type that left `types`.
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
        }

        #[derive(Serialize)]
        struct ValueSet<'a> {
            #[serde(rename = "type")]
            type_: String,
            /// Code, to the first release that has it.
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            added: &'a BTreeMap<String, String>,
        }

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
        };

        serde_json::to_string_pretty(&manifest)
            .map(|json| json + "\n")
            .map_err(|e| e.to_string())
    }
}

/// The names of the Rust types of a data type that every release generates
/// the same code for, or else why the type is not shared.
///
/// Only a type every release has is generated, so the comparison does not
/// depend on the generator handling what one release alone defines.
fn generated_alike(
    id: &str,
    definition: &StructureDefinition,
    oldest: &Release,
    later: &[Release],
) -> Result<Result<Vec<String>, String>, String> {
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

    Ok(Ok(generated.names))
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

/// The first FHIR type `definition` names that is neither shared nor
/// `Extension`. The type of a primitive's value is a URL
/// (`http://hl7.org/fhirpath/System.String`) and names no FHIR type.
fn unshared_name(
    definition: &StructureDefinition,
    is_shared: impl Fn(&str) -> bool,
) -> Option<&str> {
    elements(definition)
        .iter()
        .flat_map(|element| &element.type_)
        .filter_map(|ty| ty.code.as_deref())
        .find(|code| !code.contains(':') && *code != EXTENSION && !is_shared(code))
}

/// The canonicals of the value sets `definition` binds to a bound code type.
fn bindings<'a>(
    definition: &'a StructureDefinition,
    bound: &'a BTreeMap<String, BoundValueSet>,
) -> impl Iterator<Item = &'a str> {
    elements(definition)
        .iter()
        .filter_map(|element| element.binding.as_ref())
        .filter(|binding| binding.strength.as_deref() == Some("required"))
        .filter_map(|binding| binding.value_set.as_deref()?.split('|').next())
        .filter(|url| bound.contains_key(*url))
}

fn codes<'a>(release: &'a Release, url: &str) -> impl Iterator<Item = &'a terminology::Code> {
    release
        .bound
        .get(url)
        .into_iter()
        .flat_map(|value_set| &value_set.codes)
}

/// Why the value set at `url` cannot be shared: a release lacks a code the
/// release before it has. A release may only add codes.
fn lost_code(url: &str, releases: &[Release]) -> Option<String> {
    releases.windows(2).find_map(|pair| {
        let kept: BTreeSet<&str> = codes(&pair[1], url).map(|c| c.code.as_str()).collect();

        codes(&pair[0], url)
            .find(|code| !kept.contains(code.code.as_str()))
            .map(|code| {
                format!(
                    "binds `{url}`, and `{}` is not a code of it in {}",
                    code.code, pair[1].name
                )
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

        Shared::compare(&[("r4", &oldest), ("r5", &newest)]).expect("the releases compare")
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
                complex("Extension", &[(dosage_field, "string")]),
                complex("Element", &[("extension", "Extension")]),
            ]
        };

        let shared = compare(definitions("text"), definitions("note"));

        assert_eq!(
            shared.types.keys().collect::<Vec<_>>(),
            ["string", "Element"]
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

    const HL7: &str = "../../../artifacts";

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

        let shared = Shared::compare(&[("r4", &r4), ("r5", &r5)]).expect("the releases compare");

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

        // Changed in R5, new in R5, and the type whose values differ.
        for id in ["Dosage", "Attachment", "CodeableReference", "Extension"] {
            assert!(!shared.types.contains_key(id), "{id} is not shared");
            assert!(shared.per_release.contains_key(id), "{id} has a reason");
        }

        let comparator = &shared.value_sets["http://hl7.org/fhir/ValueSet/quantity-comparator"];
        assert_eq!(
            comparator.added,
            BTreeMap::from([("ad".to_string(), "r5".to_string())])
        );
    }
}
