use crate::documentation::{format_documentation, generate_doc_attributes};
use crate::utilities::{RUST_KEYWORDS, generate::capitalize, load};
use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_generated_ops::generated::ValueSetExpand;
use haste_fhir_model::r4::generated::{
    resources::{Resource, ResourceType, ValueSet, ValueSetExpansionContains},
    terminology::IssueType,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_terminology::{FHIRTerminology, client::FHIRCanonicalTerminology};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use regex::Regex;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};
use walkdir::WalkDir;

#[derive(Hash, Ord, PartialOrd, Eq, PartialEq)]
struct Code {
    description: Option<String>,
    code: String,
}

fn flatten_concepts(contains: ValueSetExpansionContains) -> BTreeMap<String, Code> {
    let mut codes = BTreeMap::new();

    if let Some(code) = contains.code
        && let Some(code_string) = code.value.as_ref()
    {
        codes.insert(
            code_string.clone(),
            Code {
                description: contains.display.and_then(|d| d.value),
                code: code_string.clone(),
            },
        );
    }
    for contains in contains.contains.unwrap_or_default() {
        codes.extend(flatten_concepts(contains));
    }

    codes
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

fn generate_const_variants(value_set: ValueSet) -> Option<TokenStream> {
    let terminology_enum_name_str =
        format_term_struct_name(value_set.id.as_ref().expect("ValueSet must have an id"));
    let terminology_enum_name = format_ident!("{terminology_enum_name_str}");

    let terminology_url = value_set
        .url
        .as_ref()
        .and_then(|v| v.value.as_ref())
        .expect("ValueSet must have a url");

    if let Some(expansion) = value_set.expansion {
        let codes_map = expansion
            .clone()
            .contains
            .unwrap_or_default()
            .into_iter()
            .map(flatten_concepts)
            .reduce(|mut codes, cur| {
                codes.extend(cur);
                codes
            })
            .unwrap_or_default();

        let mut codes = codes_map.values().collect::<Vec<_>>();

        codes.sort_by(|a, b| a.code.cmp(&b.code));

        let code_vec = codes.iter().map(|c| &c.code).collect::<Vec<_>>();

        let type_name_snake_case =
            camelcase_to_snake_case(&terminology_enum_name_str).to_lowercase();

        // In event of concurrent `_` characters, replace with a single `_`.
        let repeated_underscores = Regex::new(r"_+").unwrap();

        let code_fn_variants = codes.iter().enumerate().map(|(i, c)| {
            let mut variant_name_str = repeated_underscores
                .replace_all(&format_const_code_name(&c.code).to_lowercase(), "_")
                .to_string();

            if RUST_KEYWORDS.contains(variant_name_str.as_str()) {
                variant_name_str.push('_');
            }

            // A code named like its ValueSet (`MeasurePopulation::measure_population`)
            // keeps its name, like every other code.
            let self_named_allow = if variant_name_str == type_name_snake_case {
                quote! { #[allow(clippy::self_named_constructors)] }
            } else {
                quote! {}
            };

            let variant = format_ident!("{variant_name_str}");
            let display = c.description.as_deref().unwrap_or(c.code.as_str());

            let formatted_display = format_documentation(display);
            let doc_attributes = generate_doc_attributes(&formatted_display);

            let index = u16::try_from(i).expect("too many code variants");

            quote! {
                #doc_attributes
                #[inline]
                #[must_use]
                #self_named_allow
                pub fn #variant() -> BoundCode<Self> {
                    BoundCode::from_index(#index)
                }
            }
        });

        if !codes.is_empty() && codes.len() < 400 {
            let formatted_url = format_documentation(terminology_url);
            let doc_attributes = generate_doc_attributes(&formatted_url);

            return Some(quote! {
                #doc_attributes
                pub struct #terminology_enum_name;

                impl ValueSetDef for #terminology_enum_name {
                    const URL: &str = #terminology_url;
                    const CODES: &[&str] = &[#(#code_vec),*];
                }

                impl #terminology_enum_name {
                    #(#code_fn_variants)*

                    #[inline]
                    #[must_use]
                    pub fn null() -> BoundCode<Self> {
                        BoundCode::null()
                    }
                }
            });
        }
    }

    None
}

type ResolverData = BTreeMap<ResourceType, BTreeMap<String, Arc<Resource>>>;

fn load_terminologies(
    file_paths: &Vec<String>,
) -> Result<Arc<ResolverData>, OperationOutcomeError> {
    let mut resolver_data: ResolverData = BTreeMap::new();
    resolver_data.insert(ResourceType::ValueSet, BTreeMap::new());
    resolver_data.insert(ResourceType::CodeSystem, BTreeMap::new());

    for dir_path in file_paths {
        let walker = WalkDir::new(dir_path).sort_by_file_name().into_iter();
        for entry in walker
            .filter_map(std::result::Result::ok)
            .filter(|e| e.metadata().unwrap().is_file())
            // Filter for json only
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
        {
            let resource = load::load_from_file(entry.path())
                .map_err(|f| OperationOutcomeError::error(IssueType::exception(), f))?;

            match resource {
                Resource::Bundle(bundle) => {
                    bundle.entry.unwrap_or_default().into_iter().for_each(|e| {
                        if let Some(resource) = e.resource {
                            match *resource {
                                Resource::ValueSet(vs) => {
                                    let data = resolver_data
                                        .get_mut(&ResourceType::ValueSet)
                                        .expect("Must have ValueSet");
                                    data.insert(
                                        vs.url
                                            .clone()
                                            .expect("VS Must have url")
                                            .value
                                            .expect("VS must have url"),
                                        Arc::new(Resource::ValueSet(vs)),
                                    );
                                }
                                Resource::CodeSystem(cs) => {
                                    let data = resolver_data
                                        .get_mut(&ResourceType::CodeSystem)
                                        .expect("Must have CodeSystem");
                                    data.insert(
                                        cs.url
                                            .clone()
                                            .expect("CS Must have url")
                                            .value
                                            .expect("CS must have url"),
                                        Arc::new(Resource::CodeSystem(cs)),
                                    );
                                }
                                _ => {}
                            }
                        }
                    });
                }
                Resource::ValueSet(vs) => {
                    let data = resolver_data
                        .get_mut(&ResourceType::ValueSet)
                        .expect("Must have ValueSet");
                    data.insert(
                        vs.url
                            .clone()
                            .expect("VS Must have url")
                            .value
                            .expect("VS must have url"),
                        Arc::new(Resource::ValueSet(vs)),
                    );
                }
                Resource::CodeSystem(cs) => {
                    let data = resolver_data
                        .get_mut(&ResourceType::CodeSystem)
                        .expect("Must have CodeSystem");
                    data.insert(
                        cs.url
                            .clone()
                            .expect("CS Must have url")
                            .value
                            .expect("CS must have url"),
                        Arc::new(Resource::CodeSystem(cs)),
                    );
                }
                _ => {}
            }
        }
    }

    Ok(Arc::new(resolver_data))
}

#[derive(Clone)]
struct InlineResolver {
    data: Arc<ResolverData>,
}

impl InlineResolver {
    pub fn new(data: Arc<ResolverData>) -> Self {
        InlineResolver { data }
    }
}

impl CanonicalResolver for InlineResolver {
    fn resolve(
        &self,
        resource_type: ResourceType,
        url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send {
        let data = self.data.clone();
        Box::pin(async move {
            if let Some(resources) = data.clone().get(&resource_type)
                && let Some(resource) = resources.get(url)
            {
                Ok(Some(resource.clone()))
            } else {
                Err(OperationOutcomeError::error(
                    IssueType::not_found(),
                    format!("Could not resolve canonical url: {url}"),
                ))
            }
        })
    }
}

pub struct GeneratedTerminologies {
    pub tokens: TokenStream,
    pub inlined_terminologies: HashMap<String, String>,
}

// Sets up the main datastructures to be used by generated inline terminologies
fn prebuilt_code() -> TokenStream {
    let imports = prebuilt_code_imports();
    let structure = prebuilt_code_struct();
    let implementation = prebuilt_code_impl();
    let traits = prebuilt_code_traits();
    let serde = prebuilt_code_serde();

    quote! {
        #imports
        #structure
        #implementation
        #traits
        #serde
    }
}

fn prebuilt_code_imports() -> TokenStream {
    quote! {
        use crate::r4::generated::types::{Element, Extension};
        use haste_reflect::MetaValue;
        use serde::{Deserialize, Deserializer, Serialize, Serializer};
        use std::{any::Any, fmt, marker::PhantomData, sync::OnceLock};
    }
}

fn prebuilt_code_struct() -> TokenStream {
    quote! {
        pub trait ValueSetDef: 'static + Send + Sync {
            const URL: &str;
            const CODES: &[&str];
        }

        pub struct BoundCode<VS: ValueSetDef> {
            code: Option<u16>,
            element: Option<Element>,
            value_cache: OnceLock<String>,
            _vs: PhantomData<VS>,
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

            #[must_use]
            pub fn new(s: &str) -> Option<Self> {
                VS::CODES
                    .binary_search(&s)
                    .ok()
                    .and_then(|i| u16::try_from(i).ok())
                    .map(Self::from_index)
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
            url: &str,
            s: &str,
        ) -> Result<u16, E> {
            // A ValueSet has fewer than 400 codes, so every index fits a u16.
            codes
                .binary_search(&s)
                .ok()
                .and_then(|i| u16::try_from(i).ok())
                .ok_or_else(|| {
                    E::custom(format_args!("'{s}' is not a valid code in ValueSet {url}"))
                })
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
                parse_code::<E>(VS::CODES, VS::URL, v)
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

pub async fn generate(
    file_paths: &Vec<String>,
) -> Result<GeneratedTerminologies, OperationOutcomeError> {
    let data = load_terminologies(file_paths)?;

    let resolver = InlineResolver::new(data.clone());
    let terminology = FHIRCanonicalTerminology::new();

    let mut codes = Vec::new();

    let mut inlined_terminologies = HashMap::new();

    for resource in data.get(&ResourceType::ValueSet).unwrap().values() {
        match &**resource {
            Resource::ValueSet(valueset) => {
                let expanded_valueset = terminology
                    .expand(
                        resolver.clone(),
                        ValueSetExpand::Input {
                            valueSet: Some(valueset.clone()),
                            url: None,
                            valueSetVersion: None,
                            context: None,
                            contextDirection: None,
                            filter: None,
                            date: None,
                            offset: None,
                            count: None,
                            includeDesignations: None,
                            designation: None,
                            includeDefinition: None,
                            activeOnly: None,
                            excludeNested: None,
                            excludeNotForUI: None,
                            excludePostCoordinated: None,
                            displayLanguage: None,
                            exclude_system: None,
                            system_version: None,
                            check_system_version: None,
                            force_system_version: None,
                        },
                    )
                    .await;
                if let Ok(expanded_valueset) = expanded_valueset
                    && let Some(code_enum_code) = generate_const_variants(expanded_valueset.return_)
                {
                    inlined_terminologies.insert(
                        valueset
                            .url
                            .clone()
                            .expect("VS must have url")
                            .value
                            .clone()
                            .expect("VS must have url"),
                        format_term_struct_name(
                            &valueset.id.clone().expect("ValueSet must have an id"),
                        ),
                    );
                    codes.push(code_enum_code);
                }
            }
            _ => panic!("Expected ValueSet resource"),
        }
    }

    let prebuilt_code = prebuilt_code();

    Ok(GeneratedTerminologies {
        inlined_terminologies,
        tokens: quote! {
            #![allow(dead_code)]
            #![allow(non_camel_case_types)]
            #![doc = " @generated by `bash scripts/types_build.sh` - do not edit."]
            #prebuilt_code

            #(#codes)*
        },
    })
}
