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

fn get_name(op_def: &OperationDefinition) -> String {
    op_def
        .id
        .clone()
        .expect("Operation definition must have an id.")
        .split('-')
        .map(capitalize)
        .collect()
}

fn parameter_type_name(type_: &str) -> &str {
    if let Some(primitive) = FHIR_PRIMITIVES.get(type_) {
        primitive.as_str()
    } else if type_ == "Element" {
        "ParametersParameterValueTypeChoice"
    } else {
        type_
    }
}

fn parameter_type_ident(type_: &str) -> Ident {
    format_ident!("{}", parameter_type_name(type_))
}

fn create_field_value(type_: &str, is_array: bool, required: bool) -> TokenStream {
    let type_ident = parameter_type_ident(type_);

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

fn is_resource_return(parameters: &[&OperationParameter], resource_types: &ResourceTypes) -> bool {
    parameters.len() == 1
        && parameters[0].name.as_deref() == Some("return")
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

        let (field_type, nested_attribute) = if let Some(type_) = parameter.type_.as_deref() {
            let type_name = if type_ == ANY_RESOURCE {
                "Resource"
            } else {
                type_
            };

            (create_field_value(type_name, is_array, required), quote! {})
        } else {
            let nested_struct_name = format_nested_name(name, parameter);

            let nested_parameters = parameter.part.iter().collect::<Vec<_>>();

            generated_types.extend(generate_parameter_type(
                &nested_struct_name,
                &nested_parameters,
                false,
                resource_types,
            ));

            (
                create_field_value(&nested_struct_name, is_array, required),
                quote! {
                    #[parameter_nested]
                },
            )
        };

        fields.push(quote! {
            #doc_attributes
            #attribute_rename
            #nested_attribute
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

    let replaced_name = initial_name.replace('-', "_");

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

    let formatted_name = initial_name.replace('-', "_");

    let capitalized_parts = formatted_name
        .split('_')
        .map(capitalize)
        .collect::<String>();

    format!("{parent_name}{capitalized_parts}")
}

fn resource_return_tokens(
    parameters: &[&OperationParameter],
    resource_types: &ResourceTypes,
) -> Option<TokenStream> {
    if !is_resource_return(parameters, resource_types) {
        return None;
    }

    let parameter = parameters.first()?;

    let required = parameter.min.unwrap_or_default() > 0;

    let type_str = parameter.type_.as_deref().unwrap_or_default();

    let return_type = if type_str == ANY_RESOURCE {
        "Resource"
    } else {
        type_str
    };

    let return_type_ident = format_ident!("{}", return_type);

    let return_value = if required {
        quote! { value.return_ }
    } else {
        quote! { value.return_.unwrap_or_default() }
    };

    Some(if return_type == "Resource" {
        quote! { #return_value }
    } else {
        quote! { Resource::#return_type_ident(#return_value) }
    })
}

/// Constructs the final `TokenStream` (struct definition and `From`
/// implementation) by differentiating between base resource returns and
/// standard parameter wraps.
fn build_struct_tokens(
    name: &str,
    parameters: &[&OperationParameter],
    fields: &[TokenStream],
    is_base: bool,
    resource_types: &ResourceTypes,
) -> TokenStream {
    let struct_name = format_ident!("{}", name);

    if is_base && let Some(returned_value) = resource_return_tokens(parameters, resource_types) {
        return quote! {
            #[derive(Debug, FromParameters)]
            pub struct #struct_name {
                #(#fields),*
            }

            impl From<#struct_name> for Resource {
                fn from(value: #struct_name) -> Self {
                    #returned_value
                }
            }
        };
    }

    quote! {
        #[derive(Debug, FromParameters, ToParameters)]
        pub struct #struct_name {
            #(#fields),*
        }

        impl From<#struct_name> for Resource {
            fn from(value: #struct_name) -> Self {
                let parameters: Vec<ParametersParameter> = value.into();

                Resource::Parameters(Parameters {
                    parameter: Some(parameters),
                    ..Default::default()
                })
            }
        }
    }
}

fn generate_parameters(
    parameters: &[OperationParameter],
    parameter_use: &str,
    name: &str,
    resource_types: &ResourceTypes,
) -> Vec<TokenStream> {
    let parameters = parameters
        .iter()
        .filter(|parameter| parameter.use_.as_deref() == Some(parameter_use))
        .collect::<Vec<_>>();

    generate_parameter_type(name, &parameters, true, resource_types)
}

fn generate_output(
    parameters: &[OperationParameter],
    resource_types: &ResourceTypes,
) -> Vec<TokenStream> {
    generate_parameters(parameters, "out", "Output", resource_types)
}

fn generate_input(
    parameters: &[OperationParameter],
    resource_types: &ResourceTypes,
) -> Vec<TokenStream> {
    generate_parameters(parameters, "in", "Input", resource_types)
}

struct OperationImports {
    resources: Vec<Ident>,
    types: Vec<Ident>,
}

impl OperationImports {
    fn new() -> Self {
        Self {
            resources: Vec::new(),
            types: Vec::new(),
        }
    }

    fn add_resource(&mut self, name: &str) {
        self.resources.push(format_ident!("{}", name));
    }

    fn add_type(&mut self, name: &str) {
        self.types.push(format_ident!("{}", name));
    }

    fn sort_and_dedup(&mut self) {
        Self::sort_and_dedup_idents(&mut self.resources);
        Self::sort_and_dedup_idents(&mut self.types);
    }

    fn sort_and_dedup_idents(idents: &mut Vec<Ident>) {
        idents.sort_by_key(std::string::ToString::to_string);
        idents.dedup_by_key(|ident| ident.to_string());
    }
}

fn add_parameter_type(
    imports: &mut OperationImports,
    parameter: &OperationParameter,
    resource_types: &ResourceTypes,
) {
    if let Some(type_) = parameter.type_.as_deref() {
        let type_name = if type_ == ANY_RESOURCE {
            "Resource"
        } else {
            type_
        };

        if type_name == "Resource" {
            imports.add_resource("Resource");
        } else if type_name == "Element" {
            imports.add_resource("ParametersParameterValueTypeChoice");
        } else if let Some(primitive) = FHIR_PRIMITIVES.get(type_name) {
            imports.add_type(primitive);
        } else if resource_types.contains(type_name) {
            imports.add_resource(type_name);
        } else {
            imports.add_type(type_name);
        }
    }

    for part in &parameter.part {
        add_parameter_type(imports, part, resource_types);
    }
}

fn collect_imports(
    parameters: &[OperationParameter],
    resource_types: &ResourceTypes,
) -> OperationImports {
    let mut imports = OperationImports::new();

    imports.add_resource("OperationDefinition");
    imports.add_resource("Parameters");
    imports.add_resource("ParametersParameter");
    imports.add_resource("Resource");

    for parameter in parameters {
        add_parameter_type(&mut imports, parameter, resource_types);
    }

    imports.sort_and_dedup();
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
    release: &Ident,
    json: &Value,
    resource_types: &ResourceTypes,
) -> Result<TokenStream, String> {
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

    let imports = collect_imports(parameters, resource_types);

    let definition_json = definition_literal(json)?;

    let generated_input = generate_input(parameters, resource_types);
    let generated_output = generate_output(parameters, resource_types);

    let resource_imports = &imports.resources;
    let type_imports = &imports.types;

    let resource_use = if resource_imports.is_empty() {
        quote! {}
    } else {
        quote! {
            use haste_fhir_model::#release::generated::resources::{
                #(#resource_imports),*
            };
        }
    };

    let type_use = if type_imports.is_empty() {
        quote! {}
    } else {
        quote! {
            use haste_fhir_model::#release::generated::types::{
                #(#type_imports),*
            };
        }
    };

    Ok(quote! {
        #operation_doc_attributes
        pub mod #name {
            #resource_use
            #type_use

            use haste_fhir_operation_error::OperationOutcomeError;
            use haste_fhir_ops::derive::{FromParameters, ToParameters};
            use std::sync::LazyLock;

            pub const CODE: &str = #op_code;

            // Its own const, so rustfmt can format around the long line.
            const OPERATION_DEFINITION_JSON: &str = #definition_json;

            #[doc = "The `OperationDefinition` this module was generated from."]
            pub static OPERATION_DEFINITION: LazyLock<OperationDefinition> =
                LazyLock::new(|| {
                    serde_json::from_str(OPERATION_DEFINITION_JSON)
                        .expect("Generated OperationDefinition JSON must deserialize.")
                });

            #(#generated_input)*
            #(#generated_output)*
        }
    })
}

/// Generates a module of typed `Input` and `Output` bindings for every
/// `OperationDefinition` in `operations`, in the order they were read.
///
/// `release` is the module of the model the bindings use (`r4`), and
/// `resource_types` that release's resource types, which decide whether a
/// parameter's type is imported as a resource or as a data type.
///
/// # Errors
///
/// Returns an error if an `OperationDefinition` cannot be read or its JSON
/// cannot be embedded.
pub fn generate_operation_definitions(
    release: &str,
    operations: &Definitions,
    resource_types: &ResourceTypes,
) -> Result<String, String> {
    let release = format_ident!("{release}");

    let mut generated_code = quote! {
        #![allow(non_snake_case)]
        #![doc = " @generated by `cargo codegen operations` - do not edit."]
    };

    for json in operations.json("OperationDefinition") {
        generated_code.extend(generate_operation_definition(
            &release,
            json,
            resource_types,
        )?);
    }

    Ok(generated_code.to_string())
}
