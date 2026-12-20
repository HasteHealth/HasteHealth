//! The element tree of every resource and datatype, read once from their
//! `StructureDefinition`s. Policies are checked and compiled against it.

use haste_fhir_model::{
    FHIRRelease,
    terminology::{StructureDefinitionKind, TypeDerivationRule},
    views::StructureDefinitionView,
};
use std::{collections::HashMap, sync::Arc};

/// Type codes of the values FHIR does not model as elements: a resource id, an
/// element id, an extension url.
const SYSTEM_TYPE: &str = "http://hl7.org/fhirpath/System.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeKind {
    Primitive,
    Complex,
    Resource,
}

#[derive(Debug)]
struct TypeInfo {
    kind: TypeKind,
    is_abstract: bool,
    /// The type this one specializes.
    base: Option<Arc<str>>,
}

/// One element of a resource, datatype or backbone element.
#[derive(Debug)]
pub(crate) struct Element {
    /// The name without a choice's `[x]`, which is the name the model reflects.
    pub name: Arc<str>,
    /// The full path, which keys the element's own children when it has any.
    pub path: Arc<str>,
    pub types: Vec<Arc<str>>,
    /// The backbone element whose children this element reuses.
    pub content: Option<Arc<str>>,
    pub required: bool,
    pub choice: bool,
}

impl Element {
    /// How a choice element is named when its value is of `type_name`:
    /// `valueQuantity`, `valueDateTime`.
    pub(crate) fn variant_name(&self, type_name: &str) -> String {
        self.name.chars().chain(capitalized(type_name)).collect()
    }
}

/// An element a policy path names, and the choice type the path picked.
pub(crate) struct Resolved<'a> {
    pub root: &'a Arc<str>,
    pub steps: Vec<(&'a Element, Option<&'a Arc<str>>)>,
}

impl Resolved<'_> {
    /// Whether the path ends on the url of an extension, which no action
    /// applies to.
    pub(crate) fn names_extension_url(&self) -> bool {
        self.steps
            .last()
            .is_some_and(|(element, _)| &*element.path == "Extension.url")
    }

    /// The types the named element can take: one, unless the path ends on a
    /// choice without picking a type.
    pub(crate) fn types(&self) -> Vec<Arc<str>> {
        self.steps
            .last()
            .map(|(element, variant)| {
                variant.map_or_else(|| element.types.clone(), |v| vec![(*v).clone()])
            })
            .unwrap_or_default()
    }
}

/// Every resource and datatype the server knows for a release, by element.
#[derive(Debug)]
pub struct Schema {
    release: FHIRRelease,
    types: HashMap<Arc<str>, TypeInfo>,
    /// Children by parent: a type name, or the path of a backbone element.
    children: HashMap<Arc<str>, Vec<Element>>,
}

fn capitalized(code: &str) -> impl Iterator<Item = char> + '_ {
    let mut chars = code.chars();
    chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(chars)
}

/// Whether `suffix` is how a choice element spells `code`: `Quantity` for
/// `Quantity`, `DateTime` for `dateTime`.
fn spells(suffix: &str, code: &str) -> bool {
    suffix.chars().eq(capitalized(code))
}

pub(crate) fn is_system_type(code: &str) -> bool {
    code.starts_with(SYSTEM_TYPE)
}

impl Schema {
    /// Reads the resources and datatypes among `definitions`, those of
    /// `release`. Profiles are skipped: they constrain a type and add no
    /// element to it.
    #[must_use]
    pub fn new<'a>(
        release: FHIRRelease,
        definitions: impl IntoIterator<Item = &'a dyn StructureDefinitionView>,
    ) -> Self {
        let empty = Schema {
            release,
            types: HashMap::new(),
            children: HashMap::new(),
        };
        definitions
            .into_iter()
            .fold(empty, |mut schema, definition| {
                schema.add(definition);
                schema
            })
    }

    /// The release whose definitions this is.
    #[must_use]
    pub fn release(&self) -> FHIRRelease {
        self.release
    }

    fn add(&mut self, definition: &dyn StructureDefinitionView) {
        let kind = match definition.kind() {
            kind if *kind == StructureDefinitionKind::primitive_type() => TypeKind::Primitive,
            kind if *kind == StructureDefinitionKind::complex_type() => TypeKind::Complex,
            kind if *kind == StructureDefinitionKind::resource() => TypeKind::Resource,
            _ => return,
        };
        if definition.derivation() == Some(&TypeDerivationRule::constraint()) {
            return;
        }
        let Some(name) = definition.type_().map(Arc::<str>::from) else {
            return;
        };
        let base = definition
            .base_definition()
            .and_then(|url| url.rsplit('/').next())
            .map(Arc::from);
        self.types.insert(
            name.clone(),
            TypeInfo {
                kind,
                is_abstract: definition.is_abstract() == Some(true),
                base,
            },
        );
        if kind == TypeKind::Primitive {
            return;
        }
        self.children.entry(name).or_default();

        for element in definition.snapshot().unwrap_or_default() {
            let Some((parent, name)) = element.path().and_then(|path| path.rsplit_once('.')) else {
                continue;
            };
            let stem = name.strip_suffix("[x]");
            let path = Arc::<str>::from(format!("{parent}.{}", stem.unwrap_or(name)));
            let types: Vec<Arc<str>> = element
                .types()
                .iter()
                .flatten()
                .filter_map(|t| t.code)
                .map(Arc::from)
                .collect();
            self.children
                .entry(Arc::from(parent))
                .or_default()
                .push(Element {
                    name: Arc::from(stem.unwrap_or(name)),
                    path,
                    choice: stem.is_some(),
                    types,
                    content: element
                        .content_reference()
                        .map(|r| Arc::from(r.trim_start_matches('#'))),
                    required: element.min().unwrap_or(0) > 0,
                });
        }
    }

    pub(crate) fn kind(&self, type_name: &str) -> Option<TypeKind> {
        self.types.get(type_name).map(|t| t.kind)
    }

    /// Whether `type_name` is a datatype an element can have.
    pub(crate) fn is_datatype(&self, type_name: &str) -> bool {
        self.types
            .get(type_name)
            .is_some_and(|t| t.kind != TypeKind::Resource && !t.is_abstract)
    }

    /// The elements of a type or backbone element, in definition order.
    pub(crate) fn children(&self, key: &str) -> &[Element] {
        self.children.get(key).map_or(&[], Vec::as_slice)
    }

    /// The resource types that have instances.
    pub(crate) fn resource_types(&self) -> impl Iterator<Item = &Arc<str>> {
        self.types
            .iter()
            .filter(|(_, t)| t.kind == TypeKind::Resource && !t.is_abstract)
            .map(|(name, _)| name)
    }

    /// The types `type_name` specializes, nearest first, starting at itself.
    pub(crate) fn lineage<'a>(&'a self, type_name: &'a str) -> impl Iterator<Item = &'a str> {
        std::iter::successors(Some(type_name), |name| {
            self.types.get(*name).and_then(|t| t.base.as_deref())
        })
    }

    /// Where the children of `element` are listed when its value is of type
    /// `type_name`: its own path, the backbone element it reuses, or the type.
    pub(crate) fn child_key<'a>(
        &'a self,
        element: &'a Element,
        type_name: &'a str,
    ) -> Option<&'a str> {
        if let Some(content) = &element.content {
            return Some(content);
        }
        if self.children.contains_key(&element.path) {
            return Some(&element.path);
        }
        (self.kind(type_name) == Some(TypeKind::Complex) && self.children.contains_key(type_name))
            .then_some(type_name)
    }

    /// The child of `key` a path segment names. A choice element is named by
    /// `value[x]`, or by one of its types as `valueQuantity`.
    fn child<'a>(
        &'a self,
        key: &str,
        segment: &str,
    ) -> Option<(&'a Element, Option<&'a Arc<str>>)> {
        let children = self.children.get(key)?;
        children
            .iter()
            .find(|e| !e.choice && &*e.name == segment)
            .map(|e| (e, None))
            .or_else(|| {
                children.iter().filter(|e| e.choice).find_map(|e| {
                    let suffix = segment.strip_prefix(&*e.name)?;
                    if suffix == "[x]" {
                        return Some((e, None));
                    }
                    e.types
                        .iter()
                        .find(|t| spells(suffix, t))
                        .map(|t| (e, Some(t)))
                })
            })
    }

    /// Follows `Type.a.b` from a resource or complex datatype, stepping into a
    /// datatype or reused backbone element where an element lists no children
    /// of its own. `None` when the path names no element.
    pub(crate) fn resolve(&self, path: &str) -> Option<Resolved<'_>> {
        let mut segments = path.split('.');
        let (root, info) = self.types.get_key_value(segments.next()?)?;
        if info.kind == TypeKind::Primitive {
            return None;
        }
        let mut key: &str = root;
        let mut steps: Vec<(&Element, Option<&Arc<str>>)> = Vec::new();
        for segment in segments {
            if let Some((element, variant)) = steps.last() {
                let type_name = match (variant, element.types.as_slice()) {
                    (Some(variant), _) => Some(&***variant),
                    (None, [only]) => Some(&**only),
                    // A backbone element reused by reference declares no type.
                    (None, []) => Some(""),
                    (None, _) => None,
                }?;
                key = self.child_key(element, type_name)?;
            }
            steps.push(self.child(key, segment)?);
        }
        (!steps.is_empty()).then_some(Resolved { root, steps })
    }
}
