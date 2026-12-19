//! The FHIR definition resources the generators read, reduced to the fields
//! they read.
//!
//! These are not the generated model, on purpose. The model is what the
//! generators write, so reading definitions through it would tie a generator to
//! the release it last produced: it could not read the definitions of a release
//! whose `ElementDefinition` has a field the previous one lacks, and it could
//! not run at all while the model does not compile. Everything here ignores the
//! fields it does not name, so one reader serves every release.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use walkdir::WalkDir;

/// A definition resource that can be picked out of loaded files by its
/// `resourceType`.
pub trait Definition: DeserializeOwned {
    const RESOURCE_TYPE: &'static str;
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StructureDefinition {
    pub id: Option<String>,
    /// The type the definition describes: `Patient`, `HumanName`, `string`.
    #[serde(rename = "type")]
    pub type_: Option<String>,
    /// `primitive-type`, `complex-type`, `resource` or `logical`.
    pub kind: Option<String>,
    #[serde(rename = "abstract")]
    pub abstract_: Option<bool>,
    /// `specialization` or `constraint`; absent on the root types.
    pub derivation: Option<String>,
    pub snapshot: Option<Snapshot>,
}

impl Definition for StructureDefinition {
    const RESOURCE_TYPE: &'static str = "StructureDefinition";
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub element: Vec<ElementDefinition>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementDefinition {
    pub id: Option<String>,
    pub path: Option<String>,
    pub min: Option<u64>,
    /// A number, or `*`.
    pub max: Option<String>,
    #[serde(rename = "type", default)]
    pub type_: Vec<ElementType>,
    pub binding: Option<Binding>,
    /// `#` and the id of the element whose content this one repeats.
    pub content_reference: Option<String>,
    pub definition: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementType {
    pub code: Option<String>,
    #[serde(default)]
    pub target_profile: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub strength: Option<String>,
    /// The canonical of the bound value set, with its `|version` if it has one.
    pub value_set: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ValueSet {
    pub id: Option<String>,
    pub url: Option<String>,
    pub compose: Option<ValueSetCompose>,
}

impl Definition for ValueSet {
    const RESOURCE_TYPE: &'static str = "ValueSet";
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ValueSetCompose {
    #[serde(default)]
    pub include: Vec<ValueSetInclude>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueSetInclude {
    pub system: Option<String>,
    /// The codes listed in the value set itself.
    pub concept: Option<Vec<ValueSetConcept>>,
    /// Canonicals of the value sets this one includes.
    pub value_set: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ValueSetConcept {
    pub code: Option<String>,
    pub display: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CodeSystem {
    pub url: Option<String>,
    /// `not-present`, `example`, `fragment`, `complete` or `supplement`.
    pub content: Option<String>,
    pub concept: Option<Vec<CodeSystemConcept>>,
}

impl Definition for CodeSystem {
    const RESOURCE_TYPE: &'static str = "CodeSystem";
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CodeSystemConcept {
    pub code: Option<String>,
    pub display: Option<String>,
    /// Child concepts.
    pub concept: Option<Vec<CodeSystemConcept>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OperationDefinition {
    pub id: Option<String>,
    pub code: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub parameter: Vec<OperationParameter>,
}

impl Definition for OperationDefinition {
    const RESOURCE_TYPE: &'static str = "OperationDefinition";
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OperationParameter {
    pub name: Option<String>,
    /// `in` or `out`.
    #[serde(rename = "use")]
    pub use_: Option<String>,
    pub min: Option<i64>,
    /// A number, or `*`.
    pub max: Option<String>,
    pub documentation: Option<String>,
    /// A data type, a resource type, or `Any` for any resource. Absent on a
    /// parameter that has parts.
    #[serde(rename = "type")]
    pub type_: Option<String>,
    #[serde(default)]
    pub part: Vec<OperationParameter>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchParameter {
    pub id: Option<String>,
    pub url: Option<String>,
    pub expression: Option<String>,
    /// The resource types the parameter applies to.
    #[serde(default)]
    pub base: Vec<String>,
}

impl Definition for SearchParameter {
    const RESOURCE_TYPE: &'static str = "SearchParameter";
}

/// The resources read from a set of files or directories, in the order they
/// were read: paths as given, files by name within a directory, bundle entries
/// as the bundle lists them.
#[derive(Debug, Default)]
pub struct Definitions {
    resources: Vec<Value>,
}

impl Definitions {
    /// Reads every `.json` file at or under `paths`. A `Bundle` contributes its
    /// entries, so a `profiles-resources.min.json` can be passed directly; any
    /// other resource contributes itself.
    ///
    /// # Errors
    ///
    /// Returns an error naming the file if one cannot be read or is not JSON.
    pub fn load<P: AsRef<std::path::Path>>(paths: &[P]) -> Result<Self, String> {
        let mut resources = Vec::new();

        for path in paths {
            for entry in WalkDir::new(path)
                .sort_by_file_name()
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            {
                let contents = std::fs::read_to_string(entry.path())
                    .map_err(|e| format!("{}: {e}", entry.path().display()))?;

                let value: Value = serde_json::from_str(&contents)
                    .map_err(|e| format!("{}: {e}", entry.path().display()))?;

                resources.extend(unwrap_bundle(value));
            }
        }

        Ok(Self { resources })
    }

    #[cfg(test)]
    pub(crate) fn from_resources(resources: Vec<Value>) -> Self {
        Self { resources }
    }

    /// The JSON of every resource of `resource_type`, key order as in its file.
    pub fn json(&self, resource_type: &str) -> impl Iterator<Item = &Value> {
        self.resources
            .iter()
            .filter(move |resource| resource_type_of(resource) == Some(resource_type))
    }

    /// Every resource of the definition type `T`.
    ///
    /// # Errors
    ///
    /// Returns an error if a resource of that type does not have the shape the
    /// generators read: a string where a number is expected, say.
    pub fn of_type<T: Definition>(&self) -> Result<Vec<T>, String> {
        self.json(T::RESOURCE_TYPE)
            .map(|resource| {
                T::deserialize(resource).map_err(|e| {
                    let id = resource.get("id").and_then(Value::as_str).unwrap_or("?");
                    format!("{} '{id}': {e}", T::RESOURCE_TYPE)
                })
            })
            .collect()
    }
}

fn resource_type_of(resource: &Value) -> Option<&str> {
    resource.get("resourceType").and_then(Value::as_str)
}

fn unwrap_bundle(value: Value) -> Vec<Value> {
    if resource_type_of(&value) != Some("Bundle") {
        return vec![value];
    }

    let Value::Object(mut bundle) = value else {
        return vec![];
    };
    let Some(Value::Array(entries)) = bundle.remove("entry") else {
        return vec![];
    };

    entries
        .into_iter()
        .filter_map(|entry| match entry {
            Value::Object(mut entry) => entry.remove("resource"),
            _ => None,
        })
        .collect()
}

/// The names of the resource types a release defines, which is what the
/// generated `ResourceType` accepts: a resource's `type` and, where it differs,
/// its `id`.
#[derive(Debug, Clone, Default)]
pub struct ResourceTypes {
    names: BTreeSet<String>,
    /// The abstract resource types (`DomainResource`, R5's `CanonicalResource`):
    /// what a resource of any of several types is.
    abstract_: BTreeSet<String>,
}

impl ResourceTypes {
    #[must_use]
    pub fn new(definitions: &[StructureDefinition]) -> Self {
        Self {
            names: definitions
                .iter()
                .filter(|sd| sd.is_generated_resource())
                .flat_map(|sd| [sd.type_.clone(), sd.id.clone()])
                .flatten()
                .collect(),
            abstract_: definitions
                .iter()
                .filter(|sd| sd.is_abstract_resource())
                .filter_map(|sd| sd.type_.clone())
                .collect(),
        }
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Whether `name` is an abstract resource type, which no resource is of
    /// alone.
    #[must_use]
    pub fn is_abstract(&self, name: &str) -> bool {
        self.abstract_.contains(name)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

impl<S: Into<String>> FromIterator<S> for ResourceTypes {
    fn from_iter<I: IntoIterator<Item = S>>(names: I) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            abstract_: BTreeSet::new(),
        }
    }
}

impl StructureDefinition {
    /// Whether Rust types are generated for the definition: the root types and
    /// the specializations of them, without profiles (`constraint`) and
    /// without the abstract resources.
    #[must_use]
    pub fn is_generated(&self) -> bool {
        match self.derivation.as_deref() {
            None | Some("specialization") => {
                self.kind.as_deref() != Some("resource") || self.abstract_ != Some(true)
            }
            Some(_) => false,
        }
    }

    /// Whether the definition becomes a variant of the generated `Resource`.
    #[must_use]
    pub fn is_generated_resource(&self) -> bool {
        self.kind.as_deref() == Some("resource") && self.is_generated()
    }

    /// Whether the definition is an abstract resource type's, such as
    /// `DomainResource`: one the generated `Resource` has no variant of.
    #[must_use]
    pub fn is_abstract_resource(&self) -> bool {
        self.kind.as_deref() == Some("resource")
            && self.abstract_ == Some(true)
            && matches!(self.derivation.as_deref(), None | Some("specialization"))
    }
}

/// `definitions` without the abstract data types no element is of. Such a type
/// (R5's `Base`, `DataType`, `PrimitiveType` and `BackboneType`) only says what
/// others inherit, so nothing would hold its struct. `Element` and
/// `BackboneElement` stay: elements are of them.
#[must_use]
pub fn without_unheld_abstract_types(
    definitions: Vec<StructureDefinition>,
) -> Vec<StructureDefinition> {
    let held: BTreeSet<&str> = definitions
        .iter()
        .filter_map(|definition| definition.snapshot.as_ref())
        .flat_map(|snapshot| &snapshot.element)
        .flat_map(|element| &element.type_)
        .filter_map(|type_| type_.code.as_deref())
        .collect();

    let unheld: BTreeSet<String> = definitions
        .iter()
        .filter(|definition| {
            definition.abstract_ == Some(true)
                && definition.kind.as_deref() == Some("complex-type")
                && definition
                    .type_
                    .as_deref()
                    .is_some_and(|name| !held.contains(name))
        })
        .filter_map(|definition| definition.type_.clone())
        .collect();

    definitions
        .into_iter()
        .filter(|definition| {
            definition
                .type_
                .as_ref()
                .is_none_or(|name| !unheld.contains(name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HL7: &str = "../../../artifacts";

    fn structure_definitions(release: &str) -> Vec<StructureDefinition> {
        Definitions::load(&[
            format!("{HL7}/{release}/hl7-core/definitions/hl7/profiles-types.min.json"),
            format!("{HL7}/{release}/hl7-core/definitions/hl7/profiles-resources.min.json"),
        ])
        .expect("definitions load")
        .of_type()
        .expect("StructureDefinitions read")
    }

    /// R5's abstract `Base`, `DataType`, `PrimitiveType` and `BackboneType`
    /// type no element, so no struct is generated for them. `Element` and
    /// `BackboneElement` type elements in both releases, and stay.
    #[test]
    fn abstract_types_no_element_is_of_are_left_out() {
        let types = |release| -> Vec<String> {
            without_unheld_abstract_types(structure_definitions(release))
                .into_iter()
                .filter_map(|definition| definition.type_)
                .collect()
        };

        for release in ["r4", "r5"] {
            let types = types(release);
            for kept in ["Element", "BackboneElement", "Patient"] {
                assert!(types.iter().any(|name| name == kept), "{release}: {kept}");
            }
            for left_out in ["Base", "DataType", "PrimitiveType", "BackboneType"] {
                assert!(
                    !types.iter().any(|name| name == left_out),
                    "{release}: {left_out}"
                );
            }
        }
    }

    #[test]
    fn r4_resource_types_are_the_concrete_resources() {
        let resource_types = ResourceTypes::new(&structure_definitions("r4"));

        assert!(resource_types.contains("Patient"));
        assert!(resource_types.contains("Bundle"));
        // Abstract resources and data types are not resource types.
        assert!(!resource_types.contains("DomainResource"));
        assert!(!resource_types.contains("HumanName"));
    }

    /// The reason these structs exist: R5 definitions use elements the R4
    /// model does not have (`ElementDefinition.binding.additional`), and still
    /// have to be readable.
    #[test]
    fn r5_definitions_are_read_by_the_same_structs() {
        let definitions = structure_definitions("r5");
        let resource_types = ResourceTypes::new(&definitions);

        assert!(resource_types.contains("Patient"));
        // New in R5.
        assert!(resource_types.contains("DeviceAssociation"));

        let patient = definitions
            .iter()
            .find(|sd| sd.id.as_deref() == Some("Patient"))
            .expect("Patient is defined");
        let gender = patient
            .snapshot
            .as_ref()
            .and_then(|snapshot| {
                snapshot
                    .element
                    .iter()
                    .find(|element| element.path.as_deref() == Some("Patient.gender"))
            })
            .expect("Patient.gender is defined");

        assert_eq!(
            gender.binding.as_ref().and_then(|b| b.strength.as_deref()),
            Some("required")
        );
        assert_eq!(gender.type_[0].code.as_deref(), Some("code"));
    }

    #[test]
    fn a_bundle_contributes_its_entries_and_a_resource_itself() {
        let bundle = serde_json::json!({
            "resourceType": "Bundle",
            "entry": [
                { "resource": { "resourceType": "ValueSet", "id": "a" } },
                { "fullUrl": "urn:x" },
                { "resource": { "resourceType": "CodeSystem", "id": "b" } }
            ]
        });
        let single = serde_json::json!({ "resourceType": "ValueSet", "id": "c" });

        let definitions = Definitions {
            resources: [unwrap_bundle(bundle), unwrap_bundle(single)].concat(),
        };

        let ids: Vec<_> = definitions
            .of_type::<ValueSet>()
            .unwrap()
            .into_iter()
            .filter_map(|vs| vs.id)
            .collect();
        assert_eq!(ids, ["a", "c"]);
    }
}
