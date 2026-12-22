use super::GenerationTarget;
use super::shared::{release_variant, shared_module};
use crate::definitions::{CodeSystem, CodeSystemConcept, ResourceTypes, ValueSet, ValueSetInclude};
use crate::documentation::{format_documentation, generate_doc_attributes};
use crate::utilities::{RUST_KEYWORDS, generate::capitalize};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Hash, Ord, PartialOrd, Eq, PartialEq)]
pub(super) struct Code {
    pub(super) description: Option<String>,
    pub(super) code: String,
}

/// A value set that gets a bound code type.
#[derive(Clone, Debug)]
pub(super) struct BoundValueSet {
    pub(super) id: String,
    /// Sorted by code, each code once.
    pub(super) codes: Vec<Code>,
    /// The codes the oldest release sharing the value set lacks, to the first
    /// release that has them.
    pub(super) added: BTreeMap<String, String>,
}

impl BoundValueSet {
    /// The name of the value set's bound code type.
    pub(super) fn type_name(&self) -> String {
        format_term_struct_name(&self.id)
    }
}

fn camelcase_to_snake_case(s: &str) -> String {
    let mut snake_case = String::new();
    for (i, c) in s.chars().enumerate() {
        // Verify that the character is uppercase and not the first character, and the next character is not uppercase
        if i != s.len() - 1
            && c.is_uppercase()
            && i > 0
            && !s.chars().nth(i + 1).unwrap().is_uppercase()
        {
            snake_case.push('_');
        }
        snake_case.push(c.to_ascii_lowercase());
    }
    snake_case
}

fn camelcase_with_split(identifier: &str, split: char, join: Option<&str>) -> String {
    identifier
        .split(split)
        .map(capitalize)
        .collect::<Vec<_>>()
        .join(join.unwrap_or(""))
}

fn identifier_encode_special_characters(identifier: &str) -> String {
    // `-` separates words in a code, so a code of it alone (R5's optical
    // activity, beside `+`) is named for the sign.
    let identifier = if identifier == "-" {
        "Minus"
    } else {
        identifier
    };
    let safe_string = camelcase_with_split(identifier, ':', Some("_"));
    let safe_string = camelcase_with_split(&safe_string, '/', Some("_"));

    let safe_string = safe_string
        // Replacements
        .replace(' ', "")
        .replace('<', "Greater")
        .replace('>', "Less")
        .replace('=', "Equal")
        .replace('[', "LeftSquareBracket")
        .replace(']', "RightSquareBracket")
        .replace('*', "Star")
        .replace('%', "Percent")
        .replace('!', "Not")
        .replace(';', "Semicolon")
        // R5's MIME types (`application/fhir+json`).
        .replace('+', "Plus")
        .split('.')
        .map(capitalize)
        .collect::<String>();

    if safe_string.is_empty() {
        println!("Invalid '{identifier}'");
        panic!();
    }

    if safe_string.as_bytes()[0].is_ascii_digit() {
        format!("V{safe_string}")
    } else if safe_string == "Self" {
        "_Self".to_string()
    } else if safe_string == "Null" {
        "_Null".to_string()
    } else {
        safe_string
    }
}

fn format_term_struct_name(identifier: &str) -> String {
    let safe_string = identifier_encode_special_characters(identifier);
    camelcase_with_split(&safe_string, '-', None)
}

fn format_const_code_name(identifier: &str) -> String {
    let safe_string = identifier_encode_special_characters(identifier);
    let safe_string = camelcase_to_snake_case(&safe_string);
    camelcase_with_split(&safe_string, '-', Some("_"))
}

/// The name of each code's constructor, in the order of `codes`. Two codes can
/// make one name, as R5's `PHF` and `PhF` do: the later is told apart by its
/// place in `CODES`.
fn code_names<'a>(codes: impl Iterator<Item = &'a str>) -> Vec<String> {
    // In event of concurrent `_` characters, replace with a single `_`.
    let repeated_underscores = Regex::new(r"_+").unwrap();
    let mut taken = HashSet::new();

    codes
        .enumerate()
        .map(|(i, code)| {
            let mut name = repeated_underscores
                .replace_all(&format_const_code_name(code).to_lowercase(), "_")
                .to_string();

            if RUST_KEYWORDS.contains(name.as_str()) {
                name.push('_');
            }
            if !taken.insert(name.clone()) {
                name = format!("{name}_{i}");
                taken.insert(name.clone());
            }
            name
        })
        .collect()
}

/// The codes of a bound code type, sorted and each once, or `None` when the
/// expansion is empty or too large to be worth a type.
fn bound_codes(expansion: Vec<Code>) -> Option<Vec<Code>> {
    // A code listed twice keeps its last display.
    let codes: BTreeMap<String, Code> = expansion
        .into_iter()
        .map(|code| (code.code.clone(), code))
        .collect();

    (!codes.is_empty() && codes.len() < 400).then(|| codes.into_values().collect())
}

/// The bound code type of the value set at `terminology_url`.
fn generate_const_variants(
    value_set: &BoundValueSet,
    terminology_url: &str,
    resource_types: &ResourceTypes,
) -> TokenStream {
    // The oldest release's codes come first, so reading one of them never
    // looks at the codes later releases added. Both runs stay sorted.
    let (later, oldest): (Vec<&Code>, Vec<&Code>) = value_set
        .codes
        .iter()
        .partition(|c| value_set.added.contains_key(&c.code));
    let codes: Vec<&Code> = oldest.into_iter().chain(later).collect();

    let terminology_enum_name_str = value_set.type_name();
    let terminology_enum_name = format_ident!("{terminology_enum_name_str}");

    let code_vec = codes.iter().map(|c| &c.code).collect::<Vec<_>>();

    // The release that adds each code the oldest release lacks.
    let added = codes
        .iter()
        .filter_map(|c| {
            let release = format_ident!("{}", release_variant(value_set.added.get(&c.code)?));

            Some(quote! { FHIRRelease::#release as u8 })
        })
        .collect::<Vec<_>>();

    let added = if added.is_empty() {
        quote! {}
    } else {
        quote! { const ADDED: &[u8] = &[#(#added),*]; }
    };

    let type_name_snake_case = camelcase_to_snake_case(&terminology_enum_name_str).to_lowercase();

    let names = code_names(codes.iter().map(|c| c.code.as_str()));

    let code_fn_variants = codes.iter().zip(&names).enumerate().map(|(i, (c, name))| {
        let variant_name_str = name.as_str();

        // A code named like its ValueSet (`MeasurePopulation::measure_population`)
        // keeps its name, like every other code.
        let self_named_allow = if variant_name_str == type_name_snake_case {
            quote! { #[allow(clippy::self_named_constructors)] }
        } else {
            quote! {}
        };

        let variant = format_ident!("{variant_name_str}");
        let display = c.description.as_deref().unwrap_or(c.code.as_str());

        let formatted_display = format_documentation(display, resource_types);
        let doc_attributes = generate_doc_attributes(&formatted_display);

        let added_doc = value_set.added.get(&c.code).map(|release| {
            let line = format!("Not in releases before `{release}`.");

            quote! {
                #[doc = ""]
                #[doc = #line]
            }
        });

        let index = u16::try_from(i).expect("too many code variants");

        quote! {
            #doc_attributes
            #added_doc
            #[inline]
            #[must_use]
            #self_named_allow
            pub fn #variant() -> BoundCode<Self> {
                BoundCode::from_index(#index)
            }
        }
    });

    let formatted_url = format_documentation(terminology_url, resource_types);
    let doc_attributes = generate_doc_attributes(&formatted_url);

    quote! {
        #doc_attributes
        pub struct #terminology_enum_name;

        impl ValueSetDef for #terminology_enum_name {
            const URL: &str = #terminology_url;
            const CODES: &[&str] = &[#(#code_vec),*];
            #added
        }

        impl #terminology_enum_name {
            #(#code_fn_variants)*

            #[inline]
            #[must_use]
            pub fn null() -> BoundCode<Self> {
                BoundCode::null()
            }
        }
    }
}

/// The value sets and code systems of a release, by canonical URL. A URL
/// defined twice keeps its last definition.
struct Terminology {
    value_sets: BTreeMap<String, ValueSet>,
    code_systems: BTreeMap<String, CodeSystem>,
}

impl Terminology {
    fn new(value_sets: Vec<ValueSet>, code_systems: Vec<CodeSystem>) -> Result<Self, String> {
        Ok(Self {
            value_sets: value_sets
                .into_iter()
                .map(|value_set| match value_set.url.clone() {
                    Some(url) => Ok((url, value_set)),
                    None => Err(format!(
                        "ValueSet '{}' has no url",
                        value_set.id.as_deref().unwrap_or("?")
                    )),
                })
                .collect::<Result<_, _>>()?,
            code_systems: code_systems
                .into_iter()
                .map(|code_system| match code_system.url.clone() {
                    Some(url) => Ok((url, code_system)),
                    None => Err("A CodeSystem has no url".to_string()),
                })
                .collect::<Result<_, _>>()?,
        })
    }
}

/// Most concepts an expansion holds, nested concepts counted.
const MAX_EXPANSION_CONCEPTS: usize = 100_000;
/// Most value sets an expansion resolves through `compose.include.valueSet`.
const MAX_INCLUDED_VALUE_SETS: usize = 1_000;
/// Longest chain of `compose.include.valueSet` references an expansion follows.
const MAX_VALUE_SET_DEPTH: usize = 32;

/// One value set being expanded from the definitions alone.
///
/// This follows what the server's `$expand` does, so a bound code type holds
/// the codes the server would answer with: the codes a value set lists, every
/// concept of a code system it includes whole, and the expansion of each value
/// set it includes. Filters and excludes are not applied. An expansion that
/// needs a code system the definitions do not carry fails, and the value set
/// gets no type.
struct Expansion<'a> {
    terminology: &'a Terminology,
    /// Canonical of the value set the expansion is of.
    root: Option<&'a str>,
    /// Canonicals of the included value sets being expanded, outermost first.
    path: Vec<&'a str>,
    included_value_sets: usize,
    concepts: usize,
    /// The codes found so far, in the order the expansion lists them.
    codes: Vec<Code>,
}

impl<'a> Expansion<'a> {
    fn of(terminology: &'a Terminology, value_set: &'a ValueSet) -> Result<Vec<Code>, String> {
        let mut expansion = Self {
            terminology,
            root: value_set.url.as_deref(),
            path: Vec::new(),
            included_value_sets: 0,
            concepts: 0,
            codes: Vec::new(),
        };

        expansion.value_set(value_set)?;

        Ok(expansion.codes)
    }

    fn value_set(&mut self, value_set: &'a ValueSet) -> Result<(), String> {
        let includes = value_set
            .compose
            .as_ref()
            .map_or(&[][..], |compose| compose.include.as_slice());

        includes
            .iter()
            .try_for_each(|include| self.include(include))
    }

    fn include(&mut self, include: &'a ValueSetInclude) -> Result<(), String> {
        if let Some(concepts) = include.concept.as_ref() {
            self.add_concepts(concepts.len())?;
            self.codes.extend(concepts.iter().filter_map(|concept| {
                Some(Code {
                    code: concept.code.clone()?,
                    description: concept.display.clone(),
                })
            }));
        } else if let Some(canonicals) = include.value_set.as_ref() {
            for canonical in canonicals {
                self.enter(canonical)?;

                let included = self
                    .terminology
                    .value_sets
                    .get(canonical)
                    .ok_or_else(|| format!("Could not resolve canonical url: {canonical}"))?;
                self.value_set(included)?;

                self.path.pop();
            }
        } else if let Some(system) = include.system.as_ref() {
            let code_system = self
                .terminology
                .code_systems
                .get(system)
                .ok_or_else(|| format!("Could not resolve canonical url: {system}"))?;

            let concepts = match code_system.content.as_deref() {
                Some("fragment" | "complete" | "supplement") => {
                    code_system.concept.as_deref().unwrap_or_default()
                }
                Some("not-present") => {
                    return Err("CodeSystem content is 'not-present'".to_string());
                }
                _ => return Err("CodeSystem content has invalid value".to_string()),
            };

            self.add_concepts(count_concepts(concepts))?;
            self.code_system_concepts(concepts);
        }

        Ok(())
    }

    /// Adds `concepts` and the concepts under them, parents first.
    fn code_system_concepts(&mut self, concepts: &[CodeSystemConcept]) {
        for concept in concepts {
            if let Some(code) = concept.code.clone() {
                self.codes.push(Code {
                    code,
                    description: concept.display.clone(),
                });
            }
            self.code_system_concepts(concept.concept.as_deref().unwrap_or_default());
        }
    }

    /// Records that the value set at `canonical` is about to be expanded
    /// inside the ones already on the path.
    fn enter(&mut self, canonical: &'a str) -> Result<(), String> {
        if self.root == Some(canonical) || self.path.contains(&canonical) {
            return Err(format!(
                "ValueSet '{canonical}' includes itself through compose.include.valueSet"
            ));
        }
        if self.path.len() >= MAX_VALUE_SET_DEPTH {
            return Err(format!(
                "ValueSet includes other value sets more than {MAX_VALUE_SET_DEPTH} levels deep"
            ));
        }
        self.included_value_sets += 1;
        if self.included_value_sets > MAX_INCLUDED_VALUE_SETS {
            return Err(format!(
                "ValueSet includes more than {MAX_INCLUDED_VALUE_SETS} other value sets"
            ));
        }
        self.path.push(canonical);
        Ok(())
    }

    fn add_concepts(&mut self, count: usize) -> Result<(), String> {
        self.concepts = self.concepts.saturating_add(count);
        if self.concepts > MAX_EXPANSION_CONCEPTS {
            return Err(format!(
                "ValueSet expands to more than {MAX_EXPANSION_CONCEPTS} concepts"
            ));
        }
        Ok(())
    }
}

fn count_concepts(concepts: &[CodeSystemConcept]) -> usize {
    concepts
        .iter()
        .map(|c| 1 + c.concept.as_deref().map_or(0, count_concepts))
        .sum()
}

pub struct GeneratedTerminologies {
    pub tokens: TokenStream,
    pub inlined_terminologies: HashMap<String, String>,
}

/// `BoundCode` and `ValueSetDef`, which every bound code type is built on.
/// `types` is the path of the module that has `Element` and `Extension`.
fn prebuilt_code(types: &TokenStream) -> TokenStream {
    let imports = prebuilt_code_imports(types);
    let structure = prebuilt_code_struct();
    let implementation = prebuilt_code_impl();
    let constant = prebuilt_code_const();
    let traits = prebuilt_code_traits();
    let serde = prebuilt_code_serde();

    quote! {
        #imports
        #structure
        #implementation
        #constant
        #traits
        #serde
    }
}

fn prebuilt_code_imports(types: &TokenStream) -> TokenStream {
    quote! {
        use #types::{Element, Extension};
        use haste_reflect::MetaValue;
        use serde::{Deserialize, Deserializer, Serialize, Serializer};
        use std::{any::Any, fmt, marker::PhantomData, sync::OnceLock};
    }
}

fn prebuilt_code_struct() -> TokenStream {
    quote! {
        pub trait ValueSetDef: 'static + Send + Sync {
            const URL: &str;
            /// The codes, sorted. For a value set shared between FHIR releases:
            /// the oldest release's, sorted, then the ones later releases
            /// added, sorted.
            const CODES: &[&str];
            /// For each code a later release added, the number of the first
            /// release that has it. They are the last `ADDED.len()` of `CODES`.
            const ADDED: &[u8] = &[];
        }

        pub struct BoundCode<VS: ValueSetDef> {
            code: Option<u16>,
            element: Option<Element>,
            value_cache: OnceLock<String>,
            _vs: PhantomData<VS>,
        }
    }
}

/// `BoundCode::every_release_has`: what `BoundCode::new` answers, asked where
/// a constant is evaluated.
fn prebuilt_code_const() -> TokenStream {
    quote! {
        impl<VS: ValueSetDef> BoundCode<VS> {
            /// Whether every release has the code `s`: whether [`Self::new`]
            /// reads it. `const`, so that source which names a code can
            /// assert it where it is compiled.
            #[must_use]
            pub const fn every_release_has(s: &str) -> bool {
                let s = s.as_bytes();
                let mut code = VS::CODES.len() - VS::ADDED.len();
                while code > 0 {
                    code -= 1;
                    let candidate = VS::CODES[code].as_bytes();
                    let mut same = candidate.len() == s.len();
                    let mut byte = 0;
                    while same && byte < s.len() {
                        same = candidate[byte] == s[byte];
                        byte += 1;
                    }
                    if same {
                        return true;
                    }
                }
                false
            }
        }
    }
}

fn prebuilt_code_impl() -> TokenStream {
    quote! {
        impl<VS: ValueSetDef> BoundCode<VS> {
            #[must_use]
            pub const fn from_index(i: u16) -> Self {
                Self {
                    code: Some(i),
                    element: None,
                    value_cache: OnceLock::new(),
                    _vs: PhantomData,
                }
            }

            #[must_use]
            pub const fn null() -> Self {
                Self {
                    code: None,
                    element: None,
                    value_cache: OnceLock::new(),
                    _vs: PhantomData,
                }
            }

            /// The code `s`, if every release has it. Nothing here knows
            /// which release the value is for, so a code a later release
            /// added is refused. Parsing a resource knows, and reads the
            /// codes of the resource's release.
            #[must_use]
            pub fn new(s: &str) -> Option<Self> {
                VS::CODES[..VS::CODES.len() - VS::ADDED.len()]
                    .binary_search(&s)
                    .ok()
                    .and_then(|i| u16::try_from(i).ok())
                    .map(Self::from_index)
            }

            /// The number of the first release that has the code, when the
            /// oldest release lacks it.
            #[must_use]
            pub fn added_in_release(&self) -> Option<u8> {
                usize::from(self.code?)
                    .checked_sub(VS::CODES.len() - VS::ADDED.len())
                    .map(|added| VS::ADDED[added])
            }

            pub fn as_str(&self) -> Option<&'static str> {
                self.code.map(|i| VS::CODES[i as usize])
            }

            /// The id and extensions of the code, when it has either.
            pub fn element(&self) -> Option<&Element> {
                self.element
                    .as_ref()
                    .filter(|e| e.id.is_some() || e.extension.is_some())
            }

            pub fn element_mut(&mut self) -> &mut Element {
                self.element.get_or_insert_with(Default::default)
            }

            pub fn extension_mut(&mut self) -> &mut Option<Vec<Extension>> {
                &mut self.element_mut().extension
            }

            pub fn id_mut(&mut self) -> &mut Option<String> {
                &mut self.element_mut().id
            }

            pub fn empty(&self) -> bool {
                self.code.is_none() && self.element().is_none()
            }

            /// Serializes this bound code as a FHIR field, including its
            /// element metadata when present.
            ///
            /// The code value is serialized under `field_name`, while element
            /// metadata is serialized under `_{field_name}`.
            ///
            /// # Errors
            ///
            /// Returns an error if the serializer fails to serialize the code
            /// value or element metadata.
            pub fn serialize_as_field<M: serde::ser::SerializeMap>(
                &self,
                field_name: &str,
                serializer: &mut M,
            ) -> Result<(), M::Error> {
                let code = self.as_str();
                let element = self.element();

                if let Some(value) = code {
                    serializer.serialize_entry(field_name, &value)?;
                }

                if let Some(element) = element {
                    let element_key = format!("_{field_name}");
                    serializer.serialize_entry(&element_key, element)?;
                }

                Ok(())
            }

            /// Serializes a slice of bound codes as a FHIR array field,
            /// including corresponding element metadata when present.
            ///
            /// The value array is serialized under `field_name`, while element
            /// metadata is serialized under `_{field_name}`.
            ///
            /// # Errors
            ///
            /// Returns an error if the serializer fails to serialize either
            /// the value array or the element metadata array.
            pub fn serialize_as_vector<M: serde::ser::SerializeMap>(
                field_name: &str,
                values: &[Self],
                serializer: &mut M,
            ) -> Result<(), M::Error> {
                let value_array: Vec<Option<&'static str>> =
                    values.iter().map(BoundCode::as_str).collect();

                let element_array: Vec<Option<_>> =
                    values.iter().map(|v| v.element()).collect();

                if value_array.iter().any(Option::is_some) {
                    serializer.serialize_entry(field_name, &value_array)?;
                }

                if element_array.iter().any(Option::is_some) {
                    let element_key = format!("_{field_name}");
                    let element_array: Vec<Option<_>> = values.iter().map(|v| v.element()).collect();
                    serializer.serialize_entry(&element_key, &element_array)?;
                }

                Ok(())
            }
        }
    }
}

fn prebuilt_code_traits() -> TokenStream {
    quote! {
        impl<VS: ValueSetDef> Clone for BoundCode<VS> {
            fn clone(&self) -> Self {
                Self {
                    code: self.code,
                    element: self.element.clone(),
                    value_cache: OnceLock::new(),
                    _vs: PhantomData,
                }
            }
        }

        impl<VS: ValueSetDef> fmt::Debug for BoundCode<VS> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                // e.g. `AdministrativeGender("male")`
                write!(f, "{}({:?})", std::any::type_name::<VS>(), self.as_str())
            }
        }

        // Code-index equality only, per the earlier discussion: `g == AdministrativeGender::MALE`
        // must not go false because the value carries an extension.
        impl<VS: ValueSetDef> PartialEq for BoundCode<VS> {
            fn eq(&self, other: &Self) -> bool {
                self.code == other.code
            }
        }

        impl<VS: ValueSetDef> Eq for BoundCode<VS> {}

        impl<VS: ValueSetDef> MetaValue for BoundCode<VS> {
            fn fields(&self) -> &'static [&'static str] {
                &["value", "id", "extension"]
            }

            fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
                match field {
                    "value" => self.code.as_ref().map(|i| {
                        self.value_cache
                            .get_or_init(|| VS::CODES[*i as usize].to_string())
                            as &dyn MetaValue
                    }),
                    _ => self.element.as_ref().and_then(|e| e.get_field(field)),
                }
            }

            fn get_field_mut<'a>(
                &'a mut self,
                field: &str,
            ) -> Option<&'a mut dyn MetaValue> {
                // The holders, as a derived struct answers: an extension can be
                // given to a code that has none.
                match field {
                    "id" => Some(self.id_mut()),
                    "extension" => Some(self.extension_mut()),
                    _ => None,
                }
            }

            fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
                None
            }

            fn get_index_mut(
                &mut self,
                _index: usize,
            ) -> Option<&mut dyn MetaValue> {
                None
            }

            fn flatten(&self) -> Vec<&dyn MetaValue> {
                vec![self]
            }

            fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
                out.push(self);
            }

            fn as_any(&self) -> &dyn Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn Any {
                self
            }

            /// Leaves a code that is `empty`: no value, id or extension.
            fn clear(&mut self) -> bool {
                *self = Self::null();
                true
            }

            fn fhir_type(&self) -> &'static str {
                "code"
            }

            fn is_many(&self) -> bool {
                false
            }
        }
    }
}

fn prebuilt_code_serde() -> TokenStream {
    quote! {
        // Non-generic over VS — monomorphizes per Deserializer, i.e. ~once.
        fn parse_code<E: serde::de::Error>(
            codes: &[&str],
            added: &[u8],
            url: &str,
            s: &str,
        ) -> Result<u16, E> {
            // A ValueSet has fewer than 400 codes, so every index fits a u16.
            codes[..codes.len() - added.len()]
                .binary_search(&s)
                .ok()
                .or_else(|| added_code(codes, added, s))
                .and_then(|i| u16::try_from(i).ok())
                .ok_or_else(|| {
                    E::custom(format_args!("'{s}' is not a valid code in ValueSet {url}"))
                })
        }

        /// The index of `s` among the codes later releases added, when the
        /// release being parsed has it. A code a later release added is valid
        /// in a resource of that release or a newer one. Outside a resource
        /// only the codes every release has are.
        ///
        /// Out of line: reading a code of the oldest release never gets here.
        #[cold]
        #[inline(never)]
        fn added_code(codes: &[&str], added: &[u8], s: &str) -> Option<usize> {
            let oldest = codes.len() - added.len();
            let i = codes[oldest..].binary_search(&s).ok()?;

            haste_fhir_serialization_json::release::current()
                .is_some_and(|release| release >= added[i])
                .then_some(oldest + i)
        }

        struct BoundCodeVisitor<VS>(PhantomData<VS>);

        impl<VS: ValueSetDef> serde::de::Visitor<'_> for BoundCodeVisitor<VS> {
            type Value = BoundCode<VS>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "a string code in ValueSet {}", VS::URL)
            }

            fn visit_str<E: serde::de::Error>(
                self,
                v: &str,
            ) -> Result<Self::Value, E> {
                parse_code::<E>(VS::CODES, VS::ADDED, VS::URL, v)
                    .map(BoundCode::from_index)
            }
        }

        impl<'de, VS: ValueSetDef> Deserialize<'de> for BoundCode<VS> {
            fn deserialize<D: Deserializer<'de>>(
                d: D,
            ) -> Result<Self, D::Error> {
                d.deserialize_str(BoundCodeVisitor(PhantomData))
            }
        }

        impl<VS: ValueSetDef> Serialize for BoundCode<VS> {
            fn serialize<S: Serializer>(
                &self,
                s: S,
            ) -> Result<S::Ok, S::Error> {
                match self.as_str() {
                    Some(c) => s.serialize_str(c),
                    None => s.serialize_none(),
                }
            }
        }

        impl<VS: ValueSetDef> Default for BoundCode<VS> {
            fn default() -> Self {
                Self::null()
            }
        }
    }
}

/// The value sets that get a bound code type, by canonical: every one that
/// expands, from the definitions alone, to between 1 and 399 codes.
///
/// # Errors
///
/// Returns an error if a value set or code system has no `url`, or a value
/// set that expands has no `id`.
pub(super) fn bound_value_sets(
    value_sets: Vec<ValueSet>,
    code_systems: Vec<CodeSystem>,
) -> Result<BTreeMap<String, BoundValueSet>, String> {
    let terminology = Terminology::new(value_sets, code_systems)?;

    let mut bound = BTreeMap::new();

    for (url, value_set) in &terminology.value_sets {
        let Ok(expansion) = Expansion::of(&terminology, value_set) else {
            continue;
        };

        let id = value_set
            .id
            .clone()
            .ok_or_else(|| format!("ValueSet '{url}' has no id"))?;

        if let Some(codes) = bound_codes(expansion) {
            bound.insert(
                url.clone(),
                BoundValueSet {
                    id,
                    codes,
                    added: BTreeMap::new(),
                },
            );
        }
    }

    Ok(bound)
}

/// Generates the terminology module of `target`: a bound code type for each of
/// its value sets, on `BoundCode` and `ValueSetDef`, which the shared module
/// defines when there is one.
///
/// `release` is the module of the model the code is generated into (`r4`),
/// and `bound` the release's value sets that get a type.
pub(super) fn generate(
    release: &str,
    bound: &BTreeMap<String, BoundValueSet>,
    target: GenerationTarget,
    resource_types: &ResourceTypes,
) -> GeneratedTerminologies {
    let (prelude, value_sets): (TokenStream, Vec<(&String, &BoundValueSet)>) = match target {
        GenerationTarget::WholeModel => {
            let release = format_ident!("{release}");

            (
                prebuilt_code(&quote! { crate::#release::generated::types }),
                bound.iter().collect(),
            )
        }
        GenerationTarget::SharedAcrossReleases(shared) => {
            let prebuilt = prebuilt_code(&quote! { super::types });

            (
                quote! {
                    use super::FHIRRelease;
                    #prebuilt

                    impl<VS: ValueSetDef> BoundCode<VS> {
                        /// The first release that has the code, when the
                        /// oldest release lacks it.
                        #[must_use]
                        pub fn added_in(&self) -> Option<FHIRRelease> {
                            self.added_in_release().and_then(FHIRRelease::from_number)
                        }
                    }
                },
                shared.value_sets.iter().collect(),
            )
        }
        GenerationTarget::OwnToRelease(shared) => {
            let module = shared_module();
            let names = shared
                .value_sets
                .values()
                .map(|value_set| format_ident!("{}", value_set.type_name()));

            // For the release's own generated code only, which binds some of
            // them: code outside it imports what is shared from the shared
            // module.
            (
                quote! {
                    #[allow(unused_imports)]
                    pub(super) use #module::terminology::{BoundCode, ValueSetDef, #(#names),*};
                },
                bound
                    .iter()
                    .filter(|(url, _)| !shared.value_sets.contains_key(*url))
                    .collect(),
            )
        }
    };

    let codes = value_sets
        .iter()
        .map(|(url, value_set)| generate_const_variants(value_set, url, resource_types));

    // A shared type binds only shared value sets; the rest of a release sees
    // every value set of the release.
    let inlined = match target {
        GenerationTarget::SharedAcrossReleases(shared) => &shared.value_sets,
        GenerationTarget::WholeModel | GenerationTarget::OwnToRelease(_) => bound,
    };

    GeneratedTerminologies {
        inlined_terminologies: inlined
            .iter()
            .map(|(url, value_set)| (url.clone(), value_set.type_name()))
            .collect(),
        tokens: quote! {
            #![allow(dead_code)]
            #![allow(non_camel_case_types)]
            #![doc = " @generated by `cargo codegen types` - do not edit."]
            #prelude

            #(#codes)*
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::{ValueSetCompose, ValueSetConcept};

    /// R5's codes that are signs, or differ only in case, still make names a
    /// constructor can have, each its own.
    #[test]
    fn every_code_gets_a_name_of_its_own() {
        assert_eq!(
            code_names(["PHF", "PhF", "+", "-", "application/fhir+json"].into_iter()),
            ["phf", "phf_1", "plus", "minus", "application_fhir_plusjson"]
        );
    }

    const VALUE_SET: &str = "http://example.org/ValueSet/a";
    const CODE_SYSTEM: &str = "http://example.org/CodeSystem/a";

    fn concept(code: &str, display: &str, children: Vec<CodeSystemConcept>) -> CodeSystemConcept {
        CodeSystemConcept {
            code: Some(code.to_string()),
            display: Some(display.to_string()),
            concept: (!children.is_empty()).then_some(children),
        }
    }

    fn code_system(content: &str, concept: Vec<CodeSystemConcept>) -> CodeSystem {
        CodeSystem {
            url: Some(CODE_SYSTEM.to_string()),
            content: Some(content.to_string()),
            concept: Some(concept),
        }
    }

    fn value_set(url: &str, include: Vec<ValueSetInclude>) -> ValueSet {
        ValueSet {
            id: url.rsplit('/').next().map(ToString::to_string),
            url: Some(url.to_string()),
            compose: Some(ValueSetCompose { include }),
        }
    }

    fn system(url: &str) -> ValueSetInclude {
        ValueSetInclude {
            system: Some(url.to_string()),
            ..Default::default()
        }
    }

    fn value_sets(urls: &[&str]) -> ValueSetInclude {
        ValueSetInclude {
            value_set: Some(urls.iter().map(ToString::to_string).collect()),
            ..Default::default()
        }
    }

    fn listed(codes: &[&str]) -> ValueSetInclude {
        ValueSetInclude {
            system: Some(CODE_SYSTEM.to_string()),
            concept: Some(
                codes
                    .iter()
                    .map(|code| ValueSetConcept {
                        code: Some((*code).to_string()),
                        display: None,
                    })
                    .collect(),
            ),
            ..Default::default()
        }
    }

    /// The codes `VALUE_SET` expands to, in expansion order.
    fn expand(
        value_sets: Vec<ValueSet>,
        code_systems: Vec<CodeSystem>,
    ) -> Result<Vec<String>, String> {
        let terminology = Terminology::new(value_sets, code_systems)?;

        Expansion::of(&terminology, &terminology.value_sets[VALUE_SET])
            .map(|codes| codes.into_iter().map(|code| code.code).collect())
    }

    #[test]
    fn an_included_code_system_contributes_every_concept_parents_first() {
        let codes = expand(
            vec![value_set(VALUE_SET, vec![system(CODE_SYSTEM)])],
            vec![code_system(
                "complete",
                vec![
                    concept("a", "A", vec![concept("a1", "A1", vec![])]),
                    concept("b", "B", vec![]),
                ],
            )],
        );

        assert_eq!(codes.unwrap(), ["a", "a1", "b"]);
    }

    /// Codes the value set lists win over the code system it names: the
    /// system is not expanded, and need not be among the definitions.
    #[test]
    fn listed_codes_are_taken_as_listed() {
        let codes = expand(
            vec![value_set(VALUE_SET, vec![listed(&["x", "y"])])],
            vec![],
        );

        assert_eq!(codes.unwrap(), ["x", "y"]);
    }

    #[test]
    fn an_included_value_set_is_expanded_in_place() {
        let other = "http://example.org/ValueSet/b";
        let codes = expand(
            vec![
                value_set(VALUE_SET, vec![listed(&["x"]), value_sets(&[other])]),
                value_set(other, vec![listed(&["y"])]),
            ],
            vec![],
        );

        assert_eq!(codes.unwrap(), ["x", "y"]);
    }

    /// Without the code system there is nothing to say which codes are in,
    /// so the value set gets no bound code type rather than a partial one.
    #[test]
    fn a_code_system_that_is_not_defined_fails_the_expansion() {
        let error = expand(
            vec![value_set(VALUE_SET, vec![system(CODE_SYSTEM)])],
            vec![],
        );

        assert_eq!(
            error.unwrap_err(),
            format!("Could not resolve canonical url: {CODE_SYSTEM}")
        );
    }

    #[test]
    fn a_code_system_without_its_content_fails_the_expansion() {
        for content in ["not-present", "example"] {
            let error = expand(
                vec![value_set(VALUE_SET, vec![system(CODE_SYSTEM)])],
                vec![code_system(content, vec![concept("a", "A", vec![])])],
            );

            assert!(error.is_err(), "{content}");
        }
    }

    #[test]
    fn value_sets_that_include_each_other_fail_the_expansion() {
        let other = "http://example.org/ValueSet/b";
        let error = expand(
            vec![
                value_set(VALUE_SET, vec![value_sets(&[other])]),
                value_set(other, vec![value_sets(&[VALUE_SET])]),
            ],
            vec![],
        );

        assert_eq!(
            error.unwrap_err(),
            format!("ValueSet '{VALUE_SET}' includes itself through compose.include.valueSet")
        );
    }

    fn code(code: &str, description: &str) -> Code {
        Code {
            code: code.to_string(),
            description: Some(description.to_string()),
        }
    }

    /// The bound code type of a value set `id` of `codes`, with those a later
    /// release added.
    fn bound_code_type(id: &str, codes: Vec<Code>, added: &[(&str, &str)]) -> String {
        let value_set = BoundValueSet {
            id: id.to_string(),
            codes,
            added: added
                .iter()
                .map(|(code, release)| ((*code).to_string(), (*release).to_string()))
                .collect(),
        };

        generate_const_variants(&value_set, VALUE_SET, &ResourceTypes::default()).to_string()
    }

    #[test]
    fn a_bound_code_type_lists_its_codes_sorted_and_once() {
        let codes = bound_codes(vec![code("b", "B"), code("a", "first"), code("a", "last")])
            .expect("a type is generated");

        let generated = bound_code_type("example-status", codes, &[]);

        assert!(
            generated.contains("pub struct ExampleStatus"),
            "{generated}"
        );
        assert!(generated.contains(r#"& ["a" , "b"]"#), "{generated}");
        // A code listed twice keeps its last display.
        assert!(generated.contains("last") && !generated.contains("first"));
    }

    #[test]
    fn an_empty_or_very_large_expansion_gets_no_type() {
        let codes = |count: usize| {
            (0..count)
                .map(|i| Code {
                    code: format!("c{i}"),
                    description: None,
                })
                .collect()
        };

        for (count, generated) in [(0, false), (399, true), (400, false)] {
            assert_eq!(
                bound_codes(codes(count)).is_some(),
                generated,
                "{count} codes"
            );
        }
    }

    #[test]
    fn a_code_a_later_release_added_is_listed_after_the_oldest_releases() {
        let codes = vec![
            code("a", "Added"),
            code("b", "Before"),
            code("c", "Added too"),
            code("d", "Before too"),
        ];

        let generated = bound_code_type(
            "quantity-comparator",
            codes.clone(),
            &[("a", "r5"), ("c", "r5")],
        );

        assert!(
            generated.contains(r#"& ["b" , "d" , "a" , "c"]"#),
            "{generated}"
        );
        assert!(
            generated.contains(
                "const ADDED : & [u8] = & [FHIRRelease :: R5 as u8 , FHIRRelease :: R5 as u8]"
            ),
            "{generated}"
        );
        assert!(generated.contains("Not in releases before `r5`."));

        // A value set no release added to keeps the trait's empty default.
        let unchanged = bound_code_type("quantity-comparator", codes, &[]);
        assert!(!unchanged.contains("ADDED"), "{unchanged}");
    }
}
