use std::collections::BTreeSet;
use std::fmt::Write;

use crate::definitions::{Definitions, OperationDefinition, OperationParameter, ResourceTypes};
use crate::documentation::{format_documentation, generate_doc_attributes};
use crate::utilities::{FHIR_PRIMITIVES, RUST_KEYWORDS, generate::capitalize};
use proc_macro2::{Ident, Literal, TokenStream};
use quote::{format_ident, quote};
use serde::Deserialize;
use serde_json::Value;

/// The parameter type that stands for any resource.
const ANY_RESOURCE: &str = "Any";

/// Whom operation bindings are generated for, which decides what a
/// parameter's type is in Rust.
pub enum Target<'a> {
    /// One release, whose own types the bindings use: `r4`.
    Release(&'a str),
    /// Every release: operations that belong to none, such as Haste Health's
    /// own. `shared_types` are the data types every release defines alike; a
    /// value of any other type is held as the open type.
    Shared { shared_types: &'a BTreeSet<String> },
}

/// What a parameter is in Rust.
enum FieldKind {
    /// A data type, by its Rust name.
    Value(String),
    /// A resource of any release, `Some` when the parameter names its type.
    Resource(Option<String>),
}

fn get_name(op_def: &OperationDefinition) -> String {
    op_def
        .id
        .clone()
        .expect("Operation definition must have an id.")
        .split('-')
        .map(capitalize)
        .collect()
}

fn field_kind(type_: &str, target: &Target, resource_types: &ResourceTypes) -> FieldKind {
    // An abstract type (R5's `CanonicalResource`) names no one type to check.
    if type_ == ANY_RESOURCE || type_ == "Resource" || resource_types.is_abstract(type_) {
        FieldKind::Resource(None)
    } else if resource_types.contains(type_) {
        FieldKind::Resource(Some(type_.to_string()))
    } else if let Some(primitive) = FHIR_PRIMITIVES.get(type_) {
        FieldKind::Value(primitive.clone())
    } else if type_ == "Element" {
        FieldKind::Value(OPEN_TYPE.to_string())
    } else {
        match target {
            Target::Shared { shared_types } if !shared_types.contains(type_) => {
                FieldKind::Value(OPEN_TYPE.to_string())
            }
            _ => FieldKind::Value(type_.to_string()),
        }
    }
}

/// The type of a value of any type: `Extension.value[x]`'s, which is
/// `Parameters.parameter.value[x]`'s.
const OPEN_TYPE: &str = "ExtensionValueTypeChoice";

fn create_field_value(type_ident: &Ident, is_array: bool, required: bool) -> TokenStream {
    let field_type = if is_array {
        quote! { Vec<#type_ident> }
    } else {
        quote! { #type_ident }
    };

    if required {
        quote! { #field_type }
    } else {
        quote! { Option<#field_type> }
    }
}

/// Whether the output is one resource, named `return`, which is answered as
/// itself. Several (R5's `$evaluate-measure` returns Bundles) are answered as
/// parameters.
fn is_resource_return(parameters: &[&OperationParameter], resource_types: &ResourceTypes) -> bool {
    parameters.len() == 1
        && parameters[0].name.as_deref() == Some("return")
        && parameters[0].max.as_deref() == Some("1")
        && parameters[0]
            .type_
            .as_deref()
            .is_some_and(|parameter_type| {
                parameter_type == ANY_RESOURCE || resource_types.contains(parameter_type)
            })
}

fn generate_parameter_type(
    name: &str,
    parameters: &[&OperationParameter],
    is_base: bool,
    target: &Target,
    resource_types: &ResourceTypes,
) -> Vec<TokenStream> {
    let mut generated_types = Vec::new();
    let mut fields = Vec::with_capacity(parameters.len());

    for parameter in parameters {
        let (field_ident, attribute_rename) = process_field_names(parameter);

        let description = parameter.documentation.as_deref().map_or_else(
            || field_ident.to_string(),
            |documentation| format_documentation(documentation, resource_types),
        );

        let doc_attributes = generate_doc_attributes(&description);

        let is_array = parameter.max.as_deref() != Some("1");
        let required = parameter.min.unwrap_or_default() > 0;

        let (field_type, kind_attribute) = if let Some(type_) = parameter.type_.as_deref() {
            match field_kind(type_, target, resource_types) {
                FieldKind::Value(rust_type) => (
                    create_field_value(&format_ident!("{}", rust_type), is_array, required),
                    quote! {},
                ),
                FieldKind::Resource(declared) => (
                    create_field_value(&format_ident!("Resource"), is_array, required),
                    declared.map_or_else(
                        || quote! {},
                        |declared| quote! { #[parameter_resource = #declared] },
                    ),
                ),
            }
        } else {
            let nested_struct_name = format_nested_name(name, parameter);

            let nested_parameters = parameter.part.iter().collect::<Vec<_>>();

            generated_types.extend(generate_parameter_type(
                &nested_struct_name,
                &nested_parameters,
                false,
                target,
                resource_types,
            ));

            (
                create_field_value(&format_ident!("{}", nested_struct_name), is_array, required),
                quote! {
                    #[parameter_nested]
                },
            )
        };

        fields.push(quote! {
            #doc_attributes
            #attribute_rename
            #kind_attribute
            pub #field_ident: #field_type
        });
    }

    generated_types.push(build_struct_tokens(
        name,
        parameters,
        &fields,
        is_base,
        resource_types,
    ));

    generated_types
}

fn process_field_names(p: &OperationParameter) -> (Ident, TokenStream) {
    let initial_name = p.name.as_deref().expect("Parameter must have a name");

    // `-` and `.` cannot be in an identifier; R5's NamingSystem `$translate-id`
    // names outputs `targetIdentifier.period`.
    let replaced_name = initial_name.replace(['-', '.'], "_");

    // A leading `_` is a FHIR naming convention and is not meaningful to the
    // generated Rust field name. Preserve the original FHIR name through
    // #[parameter_rename = "..."] instead.
    let formatted_name = replaced_name
        .strip_prefix('_')
        .unwrap_or(&replaced_name)
        .to_string();

    let is_rust_keyword = RUST_KEYWORDS.contains(&formatted_name.as_str());

    let field_ident = if is_rust_keyword {
        format_ident!("{}_", formatted_name)
    } else {
        format_ident!("{}", formatted_name)
    };

    let attribute_rename = if formatted_name != *initial_name || is_rust_keyword {
        quote! {
            #[parameter_rename = #initial_name]
        }
    } else {
        quote! {}
    };

    (field_ident, attribute_rename)
}

fn format_nested_name(parent_name: &str, parameter: &OperationParameter) -> String {
    let initial_name = parameter
        .name
        .as_deref()
        .expect("Parameter must have a name");

    let formatted_name = initial_name.replace(['-', '.'], "_");

    let capitalized_parts = formatted_name
        .split('_')
        .map(capitalize)
        .collect::<String>();

    format!("{parent_name}{capitalized_parts}")
}

/// Constructs the final `TokenStream`: the struct, and what it is as an
/// operation's input (`Parameters`) or output (`OperationOutput`). An output
/// of one resource named `return` is that resource; any other is its
/// parameters.
fn build_struct_tokens(
    name: &str,
    parameters: &[&OperationParameter],
    fields: &[TokenStream],
    is_base: bool,
    resource_types: &ResourceTypes,
) -> TokenStream {
    let struct_name = format_ident!("{}", name);

    if is_base && name == "Output" && is_resource_return(parameters, resource_types) {
        let required = parameters[0].min.unwrap_or_default() > 0;
        let returned = if required {
            quote! { OperationOutput::Resource(value.return_) }
        } else {
            quote! {
                match value.return_ {
                    Some(resource) => OperationOutput::Resource(resource),
                    None => OperationOutput::Parameters(Parameters::default()),
                }
            }
        };

        return quote! {
            #[derive(Debug, FromParameters)]
            pub struct #struct_name {
                #(#fields),*
            }

            impl From<#struct_name> for OperationOutput {
                fn from(value: #struct_name) -> Self {
                    #returned
                }
            }
        };
    }

    let conversion = match (is_base, name) {
        (true, "Input") => quote! {
            impl From<#struct_name> for Parameters {
                fn from(value: #struct_name) -> Self {
                    Parameters {
                        parameter: Some(value.into()),
                        ..Default::default()
                    }
                }
            }
        },
        (true, _) => quote! {
            impl From<#struct_name> for OperationOutput {
                fn from(value: #struct_name) -> Self {
                    OperationOutput::Parameters(Parameters {
                        parameter: Some(value.into()),
                        ..Default::default()
                    })
                }
            }
        },
        (false, _) => quote! {},
    };

    quote! {
        #[derive(Debug, FromParameters, ToParameters)]
        pub struct #struct_name {
            #(#fields),*
        }

        #conversion
    }
}

fn generate_parameters(
    parameters: &[OperationParameter],
    parameter_use: &str,
    name: &str,
    target: &Target,
    resource_types: &ResourceTypes,
) -> Vec<TokenStream> {
    let parameters = parameters
        .iter()
        .filter(|parameter| parameter.use_.as_deref() == Some(parameter_use))
        .collect::<Vec<_>>();

    generate_parameter_type(name, &parameters, true, target, resource_types)
}

/// The names an operation's module imports: its value types, and whether a
/// parameter is a resource or of the open type.
#[derive(Default)]
struct OperationImports {
    values: BTreeSet<String>,
    resource: bool,
    open_type: bool,
}

fn add_parameter_type(
    imports: &mut OperationImports,
    parameter: &OperationParameter,
    target: &Target,
    resource_types: &ResourceTypes,
) {
    if let Some(type_) = parameter.type_.as_deref() {
        match field_kind(type_, target, resource_types) {
            FieldKind::Resource(_) => imports.resource = true,
            FieldKind::Value(rust_type) if rust_type == OPEN_TYPE => imports.open_type = true,
            FieldKind::Value(rust_type) => {
                imports.values.insert(rust_type);
            }
        }
    }

    for part in &parameter.part {
        add_parameter_type(imports, part, target, resource_types);
    }
}

fn collect_imports(
    parameters: &[OperationParameter],
    target: &Target,
    resource_types: &ResourceTypes,
) -> OperationImports {
    let mut imports = OperationImports::default();
    for parameter in parameters {
        add_parameter_type(&mut imports, parameter, target, resource_types);
    }
    imports
}

/// The definition as compact JSON in a raw string literal, so the generated
/// module carries what it was generated from.
fn definition_literal(op_def: &Value) -> Result<Literal, String> {
    let json = serde_json::to_string(op_def)
        .map_err(|e| format!("Failed to serialize OperationDefinition: {e}"))?;

    // Escape non-ASCII (JSON only has it inside strings) so HL7's zero-width
    // spaces don't sit invisibly in the generated source.
    let mut ascii = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_ascii() {
            ascii.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(ascii, "\\u{unit:04x}");
            }
        }
    }

    // A raw string ends at `"` followed by its hashes, so use one more than
    // any run of them after a `"` in the JSON.
    let mut hashes = String::from("#");
    while ascii.contains(&format!("\"{hashes}")) {
        hashes.push('#');
    }

    format!("r{hashes}\"{ascii}\"{hashes}")
        .parse()
        .map_err(|e| format!("Failed to build OperationDefinition literal: {e}"))
}

/* ------------------------------------------------------------------------- */
/* Operation generation                                                       */
/* ------------------------------------------------------------------------- */

fn generate_operation_definition(
    target: &Target,
    json: &Value,
    resource_types: &ResourceTypes,
) -> Result<(Ident, TokenStream), String> {
    let op_def = OperationDefinition::deserialize(json)
        .map_err(|e| format!("Failed to read OperationDefinition: {e}"))?;

    let name = format_ident!("{}", get_name(&op_def));

    let op_code = op_def.code.as_ref().expect("Operation must have a code.");

    let parameters = op_def.parameter.as_slice();

    let operation_description = op_def
        .description
        .as_deref()
        .map(|description| format_documentation(description, resource_types))
        .unwrap_or_default();

    let operation_doc_attributes = generate_doc_attributes(&operation_description);

    let imports = collect_imports(parameters, target, resource_types);

    let definition_json = definition_literal(json)?;

    let generated_input = generate_parameters(parameters, "in", "Input", target, resource_types);
    let generated_output = generate_parameters(parameters, "out", "Output", target, resource_types);

    let values = imports
        .values
        .iter()
        .map(|value| format_ident!("{}", value))
        .collect::<Vec<_>>();
    let value_use = match (target, values.is_empty()) {
        (_, true) => quote! {},
        (Target::Release(release), false) => {
            let release = format_ident!("{release}");
            quote! { use haste_fhir_model::#release::generated::types::{#(#values),*}; }
        }
        (Target::Shared { .. }, false) => quote! { use haste_fhir_model::types::{#(#values),*}; },
    };
    let resource_use = if imports.resource {
        quote! { use haste_fhir_model::Resource; }
    } else {
        quote! {}
    };
    let open_type_use = if imports.open_type {
        quote! { use haste_fhir_model::types::ExtensionValueTypeChoice; }
    } else {
        quote! {}
    };

    let (release, definition_doc) = match target {
        Target::Release(release) => {
            let variant = format_ident!("{}", release.to_uppercase());
            (
                quote! { Some(haste_fhir_model::FHIRRelease::#variant) },
                format!("The `OperationDefinition` this module was generated from, {release}'s."),
            )
        }
        Target::Shared { .. } => (
            quote! { None },
            "The `OperationDefinition` this module was generated from, which every release \
             defines alike."
                .to_string(),
        ),
    };

    Ok((
        name.clone(),
        quote! {
            #operation_doc_attributes
            pub mod #name {
                #value_use
                #resource_use
                #open_type_use
                use haste_fhir_model::Parameters;
                use haste_fhir_ops::{
                    Definition, OperationOutput,
                    derive::{FromParameters, ToParameters},
                };

                pub const CODE: &str = #op_code;

                // Its own const, so rustfmt can format around the long line.
                const OPERATION_DEFINITION_JSON: &str = #definition_json;

                #[doc = #definition_doc]
                pub static OPERATION_DEFINITION: Definition =
                    Definition::new(OPERATION_DEFINITION_JSON, #release);

                #(#generated_input)*
                #(#generated_output)*
            }
        },
    ))
}

/// Generates a module of typed `Input` and `Output` bindings for every
/// `OperationDefinition` in `operations`, in the order they were read, and
/// `DEFINITIONS`, the definition of each.
///
/// `resource_types` are the resource types of the release, or of every
/// release for [`Target::Shared`]: they decide whether a parameter's type is
/// a resource or a data type.
///
/// # Errors
///
/// Returns an error if an `OperationDefinition` cannot be read or its JSON
/// cannot be embedded.
pub fn generate_operation_definitions(
    target: &Target,
    operations: &Definitions,
    resource_types: &ResourceTypes,
) -> Result<String, String> {
    let mut generated_code = quote! {
        #![allow(non_snake_case)]
        #![doc = " @generated by `cargo codegen operations` - do not edit."]
    };

    let mut names = Vec::new();
    for json in operations.json("OperationDefinition") {
        let (name, module) = generate_operation_definition(target, json, resource_types)?;
        names.push(name);
        generated_code.extend(module);
    }

    generated_code.extend(quote! {
        /// The definition of every operation here, in order.
        pub static DEFINITIONS: &[&haste_fhir_ops::Definition] =
            &[#(&#names::OPERATION_DEFINITION),*];
    });

    Ok(generated_code.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::StructureDefinition;
    use serde_json::json;

    fn parameter(value: serde_json::Value) -> OperationParameter {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_dotted_name_is_an_identifier_that_keeps_its_name() {
        let (ident, rename) =
            process_field_names(&parameter(json!({"name": "targetIdentifier.period"})));
        assert_eq!(ident, "targetIdentifier_period");
        assert!(rename.to_string().contains("\"targetIdentifier.period\""));
    }

    #[test]
    fn an_abstract_resource_type_is_any_resource() {
        let definitions: Vec<StructureDefinition> = serde_json::from_value(json!([
            {"id": "CanonicalResource", "type": "CanonicalResource", "kind": "resource",
             "abstract": true, "derivation": "specialization"},
            {"id": "Patient", "type": "Patient", "kind": "resource", "abstract": false,
             "derivation": "specialization"},
        ]))
        .unwrap();
        let resource_types = ResourceTypes::new(&definitions);
        assert!(!resource_types.contains("CanonicalResource"));
        let target = Target::Release("r5");
        assert!(matches!(
            field_kind("CanonicalResource", &target, &resource_types),
            FieldKind::Resource(None)
        ));
        assert!(matches!(
            field_kind("Patient", &target, &resource_types),
            FieldKind::Resource(Some(declared)) if declared == "Patient"
        ));
    }

    #[test]
    fn only_one_returned_resource_is_answered_as_itself() {
        let resource_types: ResourceTypes = ["Bundle"].into_iter().collect();
        let returned = |max: &str| {
            parameter(
                json!({"name": "return", "use": "out", "min": 0, "max": max, "type": "Bundle"}),
            )
        };
        assert!(is_resource_return(&[&returned("1")], &resource_types));
        assert!(!is_resource_return(&[&returned("*")], &resource_types));
    }
}
