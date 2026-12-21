#![allow(unused)]
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

/// Some of these keywords are present as properties in the FHIR spec.
/// We need to prefix them with an underscore to avoid conflicts.
/// And use an attribute to rename the field in the generated code.
pub static RUST_KEYWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut m = HashSet::new();
    m.insert("self");
    m.insert("Self");
    m.insert("super");
    m.insert("type");
    m.insert("use");
    m.insert("identifier");
    m.insert("abstract");
    m.insert("for");
    m.insert("if");
    m.insert("else");
    m.insert("match");
    m.insert("while");
    m.insert("loop");
    m.insert("break");
    m.insert("continue");
    m.insert("ref");
    m.insert("return");
    m.insert("async");
    m.insert("where");
    m.insert("in");
    m.insert("final");
    m.insert("as");
    m.insert("do");
    m.insert("box");
    m.insert("pub");
    m.insert("false");
    m.insert("true");
    m.insert("mod");
    m.insert("gen");
    m.insert("crate");
    m.insert("fn");
    m.insert("let");
    m.insert("const");
    m.insert("static");
    m.insert("struct");
    m.insert("enum");
    m.insert("trait");
    m.insert("impl");
    m.insert("unsafe");
    m.insert("extern");
    m.insert("move");
    m.insert("mut");
    m.insert("dyn");
    m.insert("await");
    m.insert("try");
    m.insert("yield");
    m.insert("macro");
    m.insert("union");
    m
});

pub static RUST_PRIMITIVES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert(
        "http://hl7.org/fhirpath/System.String".to_string(),
        "String".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Decimal".to_string(),
        "f64".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Boolean".to_string(),
        "bool".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Integer".to_string(),
        "i64".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Time".to_string(),
        "crate::datetime::Time".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Date".to_string(),
        "crate::datetime::Date".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.DateTime".to_string(),
        "crate::datetime::DateTime".to_string(),
    );
    m.insert(
        "http://hl7.org/fhirpath/System.Instant".to_string(),
        "crate::datetime::Instant".to_string(),
    );
    m
});

pub static FHIR_PRIMITIVES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    // bool type
    m.insert("boolean".to_string(), "FHIRBoolean".to_string());

    // f64 type
    m.insert("decimal".to_string(), "FHIRDecimal".to_string());

    // i64 type
    m.insert("integer".to_string(), "FHIRInteger".to_string());
    // R5's.
    m.insert("integer64".to_string(), "FHIRInteger64".to_string());
    // u64 type
    m.insert("positiveInt".to_string(), "FHIRPositiveInt".to_string());
    m.insert("unsignedInt".to_string(), "FHIRUnsignedInt".to_string());

    // String type
    m.insert("base64Binary".to_string(), "FHIRBase64Binary".to_string());
    m.insert("canonical".to_string(), "FHIRCanonical".to_string());
    m.insert("code".to_string(), "FHIRCode".to_string());
    m.insert("id".to_string(), "FHIRId".to_string());
    m.insert("markdown".to_string(), "FHIRMarkdown".to_string());
    m.insert("oid".to_string(), "FHIROid".to_string());
    m.insert("string".to_string(), "FHIRString".to_string());
    m.insert("uri".to_string(), "FHIRUri".to_string());
    m.insert("url".to_string(), "FHIRUrl".to_string());
    m.insert("uuid".to_string(), "FHIRUuid".to_string());
    m.insert("xhtml".to_string(), "FHIRXhtml".to_string());

    // Date and Time types
    m.insert("instant".to_string(), "FHIRInstant".to_string());
    m.insert("date".to_string(), "FHIRDate".to_string());
    m.insert("dateTime".to_string(), "FHIRDateTime".to_string());
    m.insert("time".to_string(), "FHIRTime".to_string());

    m
});

pub static FHIR_PRIMITIVE_VALUE_TYPE: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    // bool type
    m.insert("boolean".to_string(), "bool".to_string());

    // f64 type
    m.insert("decimal".to_string(), "f64".to_string());

    // i64 type
    m.insert("integer".to_string(), "i64".to_string());
    m.insert("integer64".to_string(), "i64".to_string());
    // u64 type
    m.insert("positiveInt".to_string(), "u64".to_string());
    m.insert("unsignedInt".to_string(), "u64".to_string());

    // String type
    m.insert("base64Binary".to_string(), "String".to_string());
    m.insert("canonical".to_string(), "String".to_string());
    m.insert("code".to_string(), "String".to_string());
    m.insert("date".to_string(), "String".to_string());
    m.insert("dateTime".to_string(), "String".to_string());
    m.insert("id".to_string(), "String".to_string());
    m.insert("instant".to_string(), "String".to_string());
    m.insert("markdown".to_string(), "String".to_string());
    m.insert("oid".to_string(), "String".to_string());
    m.insert("string".to_string(), "String".to_string());
    m.insert("time".to_string(), "String".to_string());
    m.insert("uri".to_string(), "String".to_string());
    m.insert("url".to_string(), "String".to_string());
    m.insert("uuid".to_string(), "String".to_string());
    m.insert("xhtml".to_string(), "String".to_string());

    m
});

pub mod conversion {
    use std::collections::HashMap;

    use super::{FHIR_PRIMITIVES, RUST_PRIMITIVES};
    use crate::definitions::ElementDefinition;
    use proc_macro2::TokenStream;
    use quote::{format_ident, quote};

    /// A type or value set of the model that generated code names.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Dependency {
        /// A type of the model, by the name of its Rust type: a data type, a
        /// resource, or a type generated inside one of them.
        Type(String),
        /// The bound code type of a value set.
        ValueSet {
            /// The value set's canonical.
            url: String,
            /// The name of its bound code type.
            type_name: String,
        },
    }

    /// The Rust type of an element, or of one type of a choice element.
    #[derive(Debug, Clone)]
    pub struct RustType {
        pub tokens: TokenStream,
        /// Whether one value of it is held in a `Box`: it is a generated FHIR
        /// type, not a Rust primitive or a bound code.
        pub boxed: bool,
        /// What of the model `tokens` names. `None` for a Rust primitive.
        pub names: Option<Dependency>,
    }

    impl RustType {
        /// A Rust primitive: `String`, `u64`.
        fn primitive(tokens: TokenStream) -> Self {
            Self {
                tokens,
                boxed: false,
                names: None,
            }
        }

        /// The model's type named `name`.
        #[must_use]
        pub fn of_model(name: &str, boxed: bool) -> Self {
            let ident = format_ident!("{name}");

            Self {
                tokens: quote! { #ident },
                boxed,
                names: Some(Dependency::Type(name.to_string())),
            }
        }
    }

    /// Converts a FHIR type to its corresponding Rust type.
    ///
    /// This function performs special handling for:
    /// - `unsignedInt.value` and `positiveInt.value`, which map to `u64`.
    /// - `instant.value`, which maps to the Rust `Instant` type.
    /// - Primitive FHIR types with required bindings that have been inlined into
    ///   generated terminology types.
    ///
    /// # Panics
    ///
    /// Panics if the internal `RUST_PRIMITIVES` mapping does not contain the
    /// `http://hl7.org/fhirpath/System.Instant` entry, or if any primitive type
    /// mapping stored in `RUST_PRIMITIVES` is not a valid `TokenStream`.
    pub fn fhir_type_to_rust_type<S: std::hash::BuildHasher>(
        element: &ElementDefinition,
        fhir_type: &str,
        inlined_terminology: &HashMap<String, String, S>,
    ) -> RustType {
        let path = element.path.as_deref();

        if matches!(path, Some("unsignedInt.value" | "positiveInt.value")) {
            return RustType::primitive(quote! { u64 });
        }

        if let Some(rust_primitive) = RUST_PRIMITIVES.get(fhir_type) {
            let rust_primitive = if matches!(path, Some("instant.value")) {
                RUST_PRIMITIVES
                    .get("http://hl7.org/fhirpath/System.Instant")
                    .unwrap()
            } else {
                rust_primitive
            };

            return RustType::primitive(rust_primitive.parse().unwrap());
        }

        let Some(primitive) = FHIR_PRIMITIVES.get(fhir_type) else {
            return RustType::of_model(fhir_type, true);
        };

        // A primitive with a required binding is the value set's bound code
        // type, when the value set has one. The binding's canonical may carry
        // a version: `url|version`.
        if let Some(binding) = element.binding.as_ref()
            && binding.strength.as_deref() == Some("required")
            && let Some(canonical) = binding.value_set.as_deref()
            && let Some(url) = canonical.split('|').next()
            && let Some(inlined) = inlined_terminology.get(url)
        {
            let inline_type = format_ident!("{}", inlined);

            return RustType {
                tokens: quote! { terminology::BoundCode<terminology::#inline_type> },
                boxed: false,
                names: Some(Dependency::ValueSet {
                    url: url.to_string(),
                    type_name: inlined.clone(),
                }),
            };
        }

        RustType::of_model(primitive, true)
    }
}

pub mod extract {
    use crate::definitions::{ElementDefinition, StructureDefinition};
    #[must_use]
    pub fn field_types(element: &ElementDefinition) -> Vec<&str> {
        element
            .type_
            .iter()
            .filter_map(|t| t.code.as_deref())
            .collect()
    }

    #[must_use]
    pub fn field_name(path: &str) -> String {
        let field_name: String = path
            .split('.')
            .next_back()
            .unwrap_or("")
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if i == 0 {
                    c.to_lowercase().next().unwrap_or(c)
                } else {
                    c
                }
            })
            .collect();
        if field_name.ends_with("[x]") {
            field_name.replace("[x]", "")
        } else {
            field_name.clone()
        }
    }

    #[must_use]
    pub fn is_abstract(sd: &StructureDefinition) -> bool {
        sd.abstract_ == Some(true)
    }

    #[must_use]
    pub fn path(element: &ElementDefinition) -> String {
        element.path.clone().unwrap_or_default()
    }
    #[must_use]
    pub fn element_description(element: &ElementDefinition) -> String {
        element.definition.clone().unwrap_or_else(|| {
            element
                .path
                .clone()
                .unwrap_or_else(|| "no description".to_string())
        })
    }

    /// Returns the FHIR type associated with an element.
    ///
    /// For the root element of a [`StructureDefinition`], the type is taken from
    /// the structure definition itself (`StructureDefinition.type_`).
    ///
    /// For all other elements, this function expects exactly one declared FHIR type
    /// in `ElementDefinition.type_` and returns its code.
    ///
    /// # Panics
    ///
    /// This function will panic if:
    /// - The root element does not have a `StructureDefinition.type_`.
    /// - A non-root element has no type code.
    /// - A non-root element has multiple declared types, as the FHIR type would be
    ///   ambiguous.
    ///
    /// # Arguments
    ///
    /// * `sd` - The [`StructureDefinition`] containing the element.
    /// * `element` - The [`ElementDefinition`] whose FHIR type is to be determined.
    ///
    /// # Returns
    ///
    /// A `String` containing the FHIR type name (e.g. `"Patient"`, `"string"`,
    /// `"CodeableConcept"`).
    #[must_use]
    pub fn fhir_type(sd: &StructureDefinition, element: &ElementDefinition) -> String {
        if crate::utilities::conditionals::is_root(sd, element) {
            sd.type_
                .as_ref()
                .expect("Root element must have a type")
                .clone()
        } else {
            let fhir_types = &element.type_;
            if fhir_types.len() == 1 {
                fhir_types[0]
                    .code
                    .as_ref()
                    .expect("Type must have a code")
                    .clone()
            } else {
                panic!("Element has multiple types, cannot determine FHIR type");
            }
        }
    }

    #[derive(Clone, Copy)]
    pub enum Max {
        Unlimited,
        Fixed(u64),
    }

    #[must_use]
    pub fn cardinality(element: &ElementDefinition) -> (u64, Max) {
        let min = element.min.unwrap_or(0);

        let max = element.max.as_deref().and_then(|s| {
            if s == "*" {
                Some(Max::Unlimited)
            } else {
                s.parse::<u64>().ok().map(Max::Fixed)
            }
        });

        (min, max.unwrap_or(Max::Fixed(1)))
    }
}

pub mod generate {
    use std::collections::HashMap;

    use crate::definitions::{ElementDefinition, StructureDefinition};
    use crate::utilities::conversion::RustType;
    use crate::utilities::{FHIR_PRIMITIVES, conditionals, conversion, extract};

    /// Capitalize the first character in s.
    #[must_use]
    pub fn capitalize(s: &str) -> String {
        let mut c = s.chars();
        match c.next() {
            None => String::new(),
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        }
    }

    /// Returns the generated Rust struct name for a FHIR element.
    ///
    /// For the root element, the struct name is derived from the structure
    /// definition's `id`. Primitive FHIR types are prefixed with `"FHIR"` to
    /// distinguish them from Rust primitive types (e.g. `string` → `FHIRString`).
    ///
    /// For nested elements, the struct name is constructed by:
    /// - Splitting the element id on `'.'`.
    /// - Capitalizing each path segment.
    /// - Concatenating the segments.
    /// - Removing the FHIR choice-type marker (`[x]`), if present.
    ///
    /// # Panics
    ///
    /// This function will panic if:
    /// - The root [`StructureDefinition`] does not have an `id`.
    /// - A non-root [`ElementDefinition`] does not have an `id`.
    ///
    /// # Arguments
    ///
    /// * `sd` - The [`StructureDefinition`] containing the element.
    /// * `element` - The [`ElementDefinition`] for which to generate a struct name.
    ///
    /// # Returns
    ///
    /// A `String` containing the generated Rust struct name.
    #[must_use]
    pub fn struct_name(sd: &StructureDefinition, element: &ElementDefinition) -> String {
        if conditionals::is_root(sd, element) {
            let mut interface_name: String = capitalize(sd.id.as_ref().unwrap());
            if conditionals::is_primitive_sd(sd) {
                interface_name = "FHIR".to_owned() + &interface_name;
            }
            interface_name
        } else {
            element
                .id
                .as_ref()
                .map(|p| p.split('.'))
                .map(|p| p.map(capitalize).collect::<String>())
                .unwrap()
                .replace("[x]", "")
        }
    }

    #[must_use]
    pub fn type_choice_name(sd: &StructureDefinition, element: &ElementDefinition) -> String {
        let name = struct_name(sd, element);
        name + "TypeChoice"
    }

    #[must_use]
    pub fn type_choice_variant_name(element: &ElementDefinition, fhir_type: &str) -> String {
        let field_name = extract::field_name(&extract::path(element));
        format!("{:0}{:1}", field_name, capitalize(fhir_type))
    }

    #[must_use]
    pub fn create_type_choice_variants(element: &ElementDefinition) -> Vec<String> {
        extract::field_types(element)
            .into_iter()
            .map(|fhir_type| type_choice_variant_name(element, fhir_type))
            .collect()
    }
    #[must_use]
    pub fn create_type_choice_primitive_variants(element: &ElementDefinition) -> Vec<String> {
        extract::field_types(element)
            .into_iter()
            .filter(|fhir_type| FHIR_PRIMITIVES.contains_key(*fhir_type))
            .map(|fhir_type| type_choice_variant_name(element, fhir_type))
            .collect()
    }

    /// Returns the Rust type for a generated struct field.
    ///
    /// The returned type depends on the kind of FHIR element:
    ///
    /// - **Choice elements** (`[x]`) use the generated choice enum.
    /// - **Nested complex elements** use the generated nested struct.
    /// - **All other elements** are mapped from their FHIR type to the
    ///   corresponding Rust type.
    ///
    /// # Panics
    ///
    /// This function will panic if a non-choice, non-nested element does not have
    /// a declared FHIR type or if the type code is missing.
    pub fn field_typename<S: ::std::hash::BuildHasher>(
        sd: &StructureDefinition,
        element: &ElementDefinition,
        inlined_terminology: &HashMap<String, String, S>,
    ) -> RustType {
        if conditionals::is_typechoice(element) {
            RustType::of_model(&type_choice_name(sd, element), false)
        } else if conditionals::is_nested_complex(element) {
            RustType::of_model(&struct_name(sd, element), false)
        } else {
            let fhir_type = element.type_[0].code.as_ref().unwrap();

            conversion::fhir_type_to_rust_type(element, fhir_type, inlined_terminology)
        }
    }
}

pub mod conditionals {
    use crate::definitions::{ElementDefinition, StructureDefinition};
    use crate::utilities::{FHIR_PRIMITIVES, RUST_PRIMITIVES, extract};

    #[must_use]
    pub fn is_root(sd: &StructureDefinition, element: &ElementDefinition) -> bool {
        element.path == sd.id
    }

    #[must_use]
    pub fn is_resource_sd(sd: &StructureDefinition) -> bool {
        sd.kind.as_deref() == Some("resource")
    }

    pub fn is_primitive_type(fhir_type: &str) -> bool {
        FHIR_PRIMITIVES.contains_key(fhir_type)
    }

    #[must_use]
    pub fn is_primitive_element(element: &ElementDefinition) -> bool {
        let types = extract::field_types(element);
        types.len() == 1 && is_primitive_type(types[0])
    }

    #[must_use]
    pub fn is_nested_complex(element: &ElementDefinition) -> bool {
        let types = extract::field_types(element);
        // Backbone or Typechoice elements Have inlined types created.
        types.len() > 1 || types[0] == "BackboneElement" || types[0] == "Element"
    }

    // All structs should be boxed if they are not rust primitive types.
    pub fn should_be_boxed(fhir_type: &str) -> bool {
        !RUST_PRIMITIVES.contains_key(fhir_type)
    }

    #[must_use]
    pub fn is_primitive_sd(sd: &StructureDefinition) -> bool {
        sd.kind.as_deref() == Some("primitive-type")
    }

    #[must_use]
    pub fn is_typechoice(element: &ElementDefinition) -> bool {
        extract::field_types(element).len() > 1
    }
}

pub mod load {
    use crate::definitions::StructureDefinition;

    /// Keeps the definitions of one tier, or all of them when `level` is
    /// `None`:
    ///
    /// - `"resource"` - resource definitions, and any with no kind.
    /// - `"complex-type"` - complex type definitions.
    /// - `"primitive-type"` - primitive type definitions.
    #[must_use]
    pub fn at_level<'a>(
        definitions: &'a [StructureDefinition],
        level: Option<&str>,
    ) -> Vec<&'a StructureDefinition> {
        definitions
            .iter()
            .filter(|sd| {
                level.is_none_or(|level| match sd.kind.as_deref() {
                    Some("resource") | None => level == "resource",
                    Some(kind @ ("complex-type" | "primitive-type")) => level == kind,
                    Some(_) => false,
                })
            })
            .collect()
    }
}
