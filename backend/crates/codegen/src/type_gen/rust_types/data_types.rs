use std::collections::HashMap;

use super::GenerationTarget;
use super::shared::{self, ReleaseNames, Shared, shared_module};
use crate::definitions::{ElementDefinition, ResourceTypes, StructureDefinition};
use crate::documentation::{format_documentation, generate_doc_attributes};
use crate::{
    traversal,
    utilities::{
        RUST_KEYWORDS, conditionals,
        conversion::{Dependency, RustType, fhir_type_to_rust_type},
        extract,
        generate::{self, field_typename},
        load,
    },
};
use indexmap::IndexMap;
use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

mod parameters;

/// One generated type: a struct, or the enum of a choice element.
pub(super) struct GeneratedType {
    pub(super) code: TokenStream,
    /// The types and value sets of the model its code names, in the order of
    /// its fields or variants. Recorded where each one's type is chosen.
    pub(super) depends_on: Vec<Dependency>,
}

/// The types generated from one definition, by name.
pub(super) type NestedTypes = IndexMap<String, GeneratedType>;

/// A field of a struct, and what its type names: a dependency of the struct
/// that holds the field.
struct Field {
    code: TokenStream,
    names: Option<Dependency>,
}

/// What generating one definition needs to know about the rest of its release.
#[derive(Clone, Copy)]
struct Context<'a> {
    /// The module of the model the definition is of (`r4`).
    release: &'a str,
    /// What this run of the generator writes.
    target: GenerationTarget<'a>,
    /// Canonical of each value set generated as a bound code type, to that
    /// type's name.
    inlined_terminology: &'a HashMap<String, String>,
    resource_types: &'a ResourceTypes,
}

/// The element whose types are the values an extension can hold.
const EXTENSION_VALUE: &str = "Extension.value[x]";

impl<'a> Context<'a> {
    /// The shared set, when `element` is the value of the shared `Extension`.
    /// Its values are the shared types, and one variant per release for the
    /// types that release defines its own way.
    fn extension_values(self, element: &ElementDefinition) -> Option<&'a Shared> {
        match self.target {
            GenerationTarget::SharedAcrossReleases(shared)
                if element.path.as_deref() == Some(EXTENSION_VALUE) =>
            {
                Some(shared)
            }
            _ => None,
        }
    }

    /// The FHIR types a choice element's keys are read for. For the value of
    /// the shared `Extension`, and of the any-release `Parameters`' parameter,
    /// that is every type of every generated release.
    fn choice_types(self, element: &'a ElementDefinition) -> Vec<&'a str> {
        match self.target {
            GenerationTarget::SharedAcrossReleases(shared)
                if matches!(
                    element.path.as_deref(),
                    Some(EXTENSION_VALUE | parameters::PARAMETER_VALUE)
                ) =>
            {
                shared.extension_value_types().collect()
            }
            _ => extract::field_types(element),
        }
    }

    /// `#[fhir_release(...)]` for a resource of a release that shares types:
    /// what is parsed inside it is parsed as that release.
    fn resource_release(self) -> TokenStream {
        match self.target {
            GenerationTarget::OwnToRelease(_) => {
                let release = release_path(self.release);

                quote! { #[fhir_release(#release)] }
            }
            GenerationTarget::WholeModel | GenerationTarget::SharedAcrossReleases(_) => quote! {},
        }
    }
}

/// The path of a release in the shared module's `FHIRRelease`.
fn release_path(release: &str) -> TokenStream {
    let module = shared_module();
    let variant = format_ident!("{}", shared::release_variant(release));

    quote! { #module::FHIRRelease::#variant }
}

fn type_ident(name: &str) -> Ident {
    format_ident!("{name}")
}

fn rust_resource_ident(name: &str) -> Ident {
    format_ident!("{}", generate::capitalize(name))
}

fn field_ident(field_name: &str) -> Ident {
    if RUST_KEYWORDS.contains(&field_name) {
        format_ident!("{field_name}_")
    } else {
        format_ident!("{field_name}")
    }
}

fn min_max_attribute(element: &ElementDefinition) -> TokenStream {
    let (min, max) = extract::cardinality(element);

    match max {
        extract::Max::Unlimited if min > 0 => quote! { #[cardinality(min = #min)] },
        // `Fixed(1)` means it's a singular value.
        extract::Max::Unlimited | extract::Max::Fixed(1) => quote! {},
        extract::Max::Fixed(max) if min > 0 => quote! { #[cardinality(min = #min, max = #max)] },
        extract::Max::Fixed(max) => quote! { #[cardinality(max = #max)] },
    }
}

/// Elements directly under the resource root (e.g. `Patient.status`) count as
/// top-level; deeper elements (e.g. `Patient.name.given`) are part of a complex
/// element and are kept or dropped as a whole along with it.
fn get_top_level_elements(sd: &StructureDefinition) -> Vec<&ElementDefinition> {
    let Some(resource_type) = sd.type_.as_ref() else {
        return vec![];
    };

    let prefix = format!("{resource_type}.");

    sd.snapshot
        .as_ref()
        .map(|snapshot| {
            snapshot
                .element
                .iter()
                .filter(|element| {
                    element
                        .path
                        .as_ref()
                        .and_then(|path| path.strip_prefix(&prefix))
                        .is_some_and(|rest| !rest.contains('.'))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn get_top_level_required_fields(sd: &StructureDefinition) -> Vec<String> {
    get_top_level_elements(sd)
        .into_iter()
        .filter(|element| element.min.unwrap_or(0) > 0)
        .map(|element| extract::field_name(&extract::path(element)))
        .collect()
}

fn get_top_level_fields(sd: &StructureDefinition) -> Vec<String> {
    get_top_level_elements(sd)
        .into_iter()
        .map(|element| extract::field_name(&extract::path(element)))
        .collect()
}

/// `id`, `meta`, and any element with `min >= 1` are always returned regardless
/// of what a client asked to subset down to, per the `_elements`/`_summary`
/// rules. `id`/`meta` are forced in explicitly since they're min=0 in the base
/// resource but still mandatory under those rules.
fn get_mandatory_fields(sd: &StructureDefinition, all_fields: &[String]) -> Vec<String> {
    let mut mandatory = vec!["id".to_string(), "meta".to_string()];
    mandatory.extend(get_top_level_required_fields(sd));
    mandatory.retain(|field| all_fields.contains(field));
    mandatory
}

/// Generates the `impl <Resource>::filter` used to implement `_elements`
/// <https://hl7.org/fhir/R4/search.html#elements>: `id`/`meta`, any element
/// with `min >= 1`, and any element the caller explicitly requested are kept,
/// every other element is dropped. `_elements` only addresses top-level
/// elements, so this never recurses into complex-type substructure. Unknown
/// field names are rejected.
fn generate_filter_impl(sd: &StructureDefinition, struct_ident: &Ident) -> TokenStream {
    let resource_type = sd.type_.clone().unwrap_or_default();

    let all_fields = get_top_level_fields(sd);
    let mandatory_fields = get_mandatory_fields(sd, &all_fields);

    let field_values = all_fields.iter().map(|field| {
        let ident = field_ident(field);
        if mandatory_fields.contains(field) {
            quote! { #ident: self.#ident }
        } else {
            // An element with `min = 0` is always an `Option`.
            quote! { #ident: self.#ident.filter(|_| fields.contains(&#field)) }
        }
    });

    quote! {
        impl #struct_ident {
            /// Keeps `id`, `meta`, the mandatory elements and the elements named in `fields`.
            ///
            /// # Errors
            ///
            /// Returns [`FilterFieldsError::UnknownField`] if `fields` names an element
            /// this resource does not have.
            pub fn filter(self, fields: &[&str]) -> Result<Self, FilterFieldsError> {
                const FIELDS: &[&str] = &[#(#all_fields),*];

                if let Some(field) = fields.iter().find(|field| !FIELDS.contains(field)) {
                    return Err(FilterFieldsError::UnknownField(
                        (*field).to_string(),
                        #resource_type.to_string(),
                    ));
                }

                Ok(Self {
                    #(#field_values),*
                })
            }
        }
    }
}

fn wrap_if_vec(
    element: &ElementDefinition,
    field_value: &TokenStream,
    should_box: bool,
) -> TokenStream {
    match extract::cardinality(element).1 {
        extract::Max::Fixed(1) if should_box => quote! { Box<#field_value> },
        extract::Max::Fixed(1) => field_value.clone(),
        extract::Max::Unlimited | extract::Max::Fixed(_) => quote! { Vec<#field_value> },
    }
}

fn wrap_cardinality_and_optionality(
    element: &ElementDefinition,
    field_value: &TokenStream,
    should_box: bool,
) -> TokenStream {
    let field_value = wrap_if_vec(element, field_value, should_box);

    if extract::cardinality(element).0 == 0 {
        quote! { Option<#field_value> }
    } else {
        field_value
    }
}

fn get_reference_target_attribute(element: &ElementDefinition) -> TokenStream {
    let Some(reference_type) = element
        .type_
        .iter()
        .find(|ty| ty.code.as_deref() == Some("Reference"))
    else {
        return quote! {};
    };

    if reference_type.target_profile.is_empty() {
        return quote! {};
    }

    let profiles = reference_type
        .target_profile
        .iter()
        .filter_map(|target| target.rsplit('/').next());

    quote! {
        #[reference(targets = [#(#profiles),*])]
    }
}

fn get_struct_key_value(element: &ElementDefinition, rust_type: RustType, ctx: Context) -> Field {
    let description = extract::element_description(element);
    let formatted_description = format_documentation(&description, ctx.resource_types);
    let doc_attributes = generate_doc_attributes(&formatted_description);

    let field_name = extract::field_name(&extract::path(element));
    let field_name_ident = field_ident(&field_name);

    let reflect_attribute = if RUST_KEYWORDS.contains(&field_name.as_str()) {
        quote! {
            #[rename_field = #field_name]
        }
    } else {
        quote! {}
    };

    let type_choice_variants = if conditionals::is_typechoice(element) {
        let (primitive_variants, complex_variants): (Vec<_>, Vec<_>) = ctx
            .choice_types(element)
            .into_iter()
            .partition(|fhir_type| conditionals::is_primitive_type(fhir_type));
        let variant_names = |types: Vec<&str>| -> Vec<String> {
            types
                .into_iter()
                .map(|fhir_type| generate::type_choice_variant_name(element, fhir_type))
                .collect()
        };
        let (primitive_variants, complex_variants) = (
            variant_names(primitive_variants),
            variant_names(complex_variants),
        );

        quote! {
            #[type_choice_variants(
                complex = [#(#complex_variants),*],
                primitive = [#(#primitive_variants),*]
            )]
        }
    } else {
        quote! {}
    };

    let primitive_attribute = if conditionals::is_primitive_element(element) {
        quote! {
            #[primitive]
        }
    } else {
        quote! {}
    };

    let target_types = if conditionals::is_typechoice(element) {
        quote! {}
    } else {
        get_reference_target_attribute(element)
    };

    let cardinality_attribute = min_max_attribute(element);

    let field_type = wrap_cardinality_and_optionality(element, &rust_type.tokens, rust_type.boxed);

    Field {
        code: quote! {
            #type_choice_variants
            #reflect_attribute
            #primitive_attribute
            #cardinality_attribute
            #target_types
            #doc_attributes
            pub #field_name_ident: #field_type
        },
        names: rust_type.names,
    }
}

fn resolve_content_reference<'a>(
    sd: &'a StructureDefinition,
    element: &ElementDefinition,
) -> &'a ElementDefinition {
    let content_reference_id = &element
        .content_reference
        .as_deref()
        .expect("element has no contentReference")[1..];

    let content_reference_element = sd
        .snapshot
        .as_ref()
        .expect("StructureDefinition has no snapshot")
        .element
        .iter()
        .filter(|element| element.id.as_deref() == Some(content_reference_id))
        .collect::<Vec<_>>();

    assert_eq!(
        content_reference_element.len(),
        1,
        "Content reference element not found {content_reference_id}",
    );

    content_reference_element[0]
}

fn create_type_choice(
    sd: &StructureDefinition,
    element: &ElementDefinition,
    ctx: Context,
) -> GeneratedType {
    let name = generate::type_choice_name(sd, element);

    match ctx.extension_values(element) {
        Some(shared) => {
            let release_values = shared.generated_extension_values().map(|release| {
                let names = shared.names(release);
                let gate = names.gate();
                let ReleaseNames {
                    variant, module, ..
                } = names;
                let release = release_path(release);

                // Not boxed: each value of a release is boxed already, so a
                // box around them would be a second allocation for every one,
                // and they are no larger than the shared values without it.
                quote! {
                    #gate
                    #[fhir_release(#release)]
                    #variant(crate::#module::generated::types::ExtensionValue)
                }
            });

            type_choice_enum(
                &name,
                element,
                &shared.shared_extension_values().collect::<Vec<_>>(),
                release_values,
                ctx,
            )
        }
        None => type_choice_enum(
            &name,
            element,
            &extract::field_types(element),
            std::iter::empty(),
            ctx,
        ),
    }
}

/// The enum of a choice element: a variant for each of `types`, then
/// `more_variants`. `element` is where the types' reference targets and
/// bindings are read from. It depends on what `types` name: `more_variants`
/// are a release's own, which no comparison between releases reads.
fn type_choice_enum(
    name: &str,
    element: &ElementDefinition,
    types: &[&str],
    more_variants: impl Iterator<Item = TokenStream>,
    ctx: Context,
) -> GeneratedType {
    let field_name = extract::field_name(&extract::path(element));
    let type_name = type_ident(name);

    let rust_types: Vec<RustType> = types
        .iter()
        .map(|fhir_type| fhir_type_to_rust_type(element, fhir_type, ctx.inlined_terminology))
        .collect();

    let enum_variants = types.iter().zip(&rust_types).map(|(fhir_type, rust_type)| {
        let enum_name = rust_resource_ident(fhir_type);

        let rust_type = wrap_if_vec(element, &rust_type.tokens, rust_type.boxed);

        let target_types = if *fhir_type == "Reference" {
            get_reference_target_attribute(element)
        } else {
            quote! {}
        };

        let primitive_attribute = if conditionals::is_primitive_type(fhir_type) {
            quote! {
                #[primitive]
            }
        } else {
            quote! {}
        };

        quote! {
            #primitive_attribute
            #target_types
            #enum_name(#rust_type)
        }
    });
    let enum_variants = enum_variants.chain(more_variants);

    let default_enum = rust_resource_ident(types[0]);

    let default_impl = if conditionals::should_be_boxed(types[0]) {
        quote! {
            impl Default for #type_name {
                fn default() -> Self {
                    #type_name::#default_enum(Box::default())
                }
            }
        }
    } else {
        quote! {
            impl Default for #type_name {
                fn default() -> Self {
                    #type_name::#default_enum(Default::default())
                }
            }
        }
    };

    let code = quote! {
        #[derive(
            Clone,
            Reflect,
            Debug,
            haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
            haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
        )]
        #[fhir_serialize_type = "typechoice"]
        #[type_choice_field_name = #field_name]
        pub enum #type_name {
            #(#enum_variants),*
        }

        #default_impl
    };

    GeneratedType {
        code,
        depends_on: rust_types
            .into_iter()
            .filter_map(|rust_type| rust_type.names)
            .collect(),
    }
}

fn process_leaf(
    sd: &StructureDefinition,
    element: &ElementDefinition,
    types: &mut NestedTypes,
    ctx: Context,
) -> Field {
    if element.content_reference.is_some() {
        let content_reference_element = resolve_content_reference(sd, element);

        let field_type_name =
            field_typename(sd, content_reference_element, ctx.inlined_terminology);

        return get_struct_key_value(element, field_type_name, ctx);
    }

    if conditionals::is_typechoice(element) {
        let type_choice = field_typename(sd, element, ctx.inlined_terminology);

        types
            .entry(type_choice.tokens.to_string())
            .or_insert_with(|| create_type_choice(sd, element, ctx));

        return get_struct_key_value(element, type_choice, ctx);
    }

    let Some(&fhir_type) = extract::field_types(element).first() else {
        panic!(
            "{}: element '{}' has no type",
            sd.id.as_deref().unwrap_or("?"),
            element.path.as_deref().unwrap_or("?")
        );
    };

    let rust_type = fhir_type_to_rust_type(element, fhir_type, ctx.inlined_terminology);

    get_struct_key_value(element, rust_type, ctx)
}

fn from_rust_type_to_fhir_primitive(
    sd_ident: &Ident,
    sd: &StructureDefinition,
    ctx: Context,
) -> TokenStream {
    let value_element = sd
        .snapshot
        .as_ref()
        .map(|snapshot| &snapshot.element)
        .and_then(|elements| {
            elements.iter().find(|element| {
                #[allow(clippy::case_sensitive_file_extension_comparisons)]
                element
                    .path
                    .as_ref()
                    .is_some_and(|path| path.ends_with(".value"))
            })
        });

    let Some(value_element) = value_element else {
        return quote! {};
    };

    let field_types = extract::field_types(value_element);

    let Some(fhir_type) = field_types.first() else {
        return quote! {};
    };

    let value_type =
        fhir_type_to_rust_type(value_element, fhir_type, ctx.inlined_terminology).tokens;

    let required = value_element.min.unwrap_or(0) > 0;

    if required {
        quote! {
            impl From<#value_type> for #sd_ident {
                fn from(value: #value_type) -> Self {
                    Self {
                        value,
                        ..Default::default()
                    }
                }
            }
        }
    } else {
        quote! {
            impl From<#value_type> for #sd_ident {
                fn from(value: #value_type) -> Self {
                    Self {
                        value: Some(value),
                        ..Default::default()
                    }
                }
            }
        }
    }
}

fn create_complex_struct(
    sd: &StructureDefinition,
    element: &ElementDefinition,
    children: Vec<Field>,
    types: &mut NestedTypes,
    ctx: Context,
) -> Field {
    let struct_name = generate::struct_name(sd, element);
    let fhir_type = extract::fhir_type(sd, element);
    let struct_ident = type_ident(&struct_name);

    let description = extract::element_description(element);
    let formatted_description = format_documentation(&description, ctx.resource_types);
    let doc_attributes = generate_doc_attributes(&formatted_description);

    let (derive, additional_impls) =
        if conditionals::is_root(sd, element) && conditionals::is_primitive_sd(sd) {
            let from_impl = from_rust_type_to_fhir_primitive(&struct_ident, sd, ctx);

            let impls = quote! {
                impl #struct_ident {
                    pub fn extension_mut(&mut self) -> &mut Option<Vec<Extension>> {
                        &mut self.extension
                    }
                    pub fn id_mut(&mut self) -> &mut Option<String> {
                        &mut self.id
                    }
                }
                #from_impl
            };

            let derive = quote! {
                #[derive(
                    Clone,
                    Reflect,
                    Debug,
                    Default,
                    haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
                    haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
                )]
                #[fhir_type = #fhir_type]
                #[fhir_serialize_type = "primitive"]
            };

            (derive, impls)
        } else if conditionals::is_root(sd, element) && conditionals::is_resource_sd(sd) {
            let resource_type = sd
                .type_
                .as_ref()
                .expect("resource StructureDefinition has no type");

            let resource_type_attribute = if *resource_type == struct_name {
                quote! {}
            } else {
                quote! {
                    #[fhir_resource_type = #resource_type]
                }
            };

            let filter_impl = generate_filter_impl(sd, &struct_ident);
            let release_attribute = ctx.resource_release();

            let derive = quote! {
                #[derive(
                    Clone,
                    Reflect,
                    Debug,
                    Default,
                    haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
                    haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
                )]
                #[fhir_type = #fhir_type]
                #resource_type_attribute
                #[fhir_serialize_type = "resource"]
                #release_attribute
            };

            (derive, filter_impl)
        } else {
            let derive = quote! {
                #[derive(
                    Clone,
                    Reflect,
                    Debug,
                    Default,
                    haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
                    haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
                )]
                #[fhir_type = #fhir_type]
                #[fhir_serialize_type = "complex"]
            };

            (derive, quote! {})
        };

    let depends_on = children
        .iter()
        .filter_map(|field| field.names.clone())
        .collect();
    let fields = children.into_iter().map(|field| field.code);

    let code = quote! {
        #derive
        #doc_attributes
        pub struct #struct_ident {
            #(#fields),*
        }

        #additional_impls
    };

    // The struct that holds this one names it.
    let named = RustType::of_model(&struct_name, false);

    types.insert(struct_name, GeneratedType { code, depends_on });

    get_struct_key_value(element, named, ctx)
}

/// The Rust types of one definition, by name: its struct, and a struct or
/// enum for each backbone and choice element in it.
pub(super) struct DefinitionTypes(pub(super) NestedTypes);

/// Generates the types of one definition: its struct, and a struct or enum for
/// each backbone and choice element in it.
pub(super) fn generate_definition(
    sd: &StructureDefinition,
    inlined_terminology: &HashMap<String, String>,
    resource_types: &ResourceTypes,
) -> Result<DefinitionTypes, String> {
    generate_from_structure_definition(
        sd,
        Context {
            release: "",
            target: GenerationTarget::WholeModel,
            inlined_terminology,
            resource_types,
        },
    )
}

fn generate_from_structure_definition(
    sd: &StructureDefinition,
    ctx: Context,
) -> Result<DefinitionTypes, String> {
    let mut nested_types = NestedTypes::new();

    let mut visitor = |element: &ElementDefinition, children: Vec<Field>, _index: usize| -> Field {
        if children.is_empty() {
            process_leaf(sd, element, &mut nested_types, ctx)
        } else {
            create_complex_struct(sd, element, children, &mut nested_types, ctx)
        }
    };

    traversal::traversal(sd, &mut visitor)?;

    Ok(DefinitionTypes(nested_types))
}

struct GeneratedTypes {
    resources: Vec<TokenStream>,
    types: Vec<TokenStream>,
    resource_types: Vec<ResourceTypeInfo>,
}

struct ResourceTypeInfo {
    resource_type: String,
    rust_type_name: String,
}

fn generate_fhir_types(
    definitions: &[StructureDefinition],
    level: Option<&'static str>,
    ctx: Context,
) -> Result<GeneratedTypes, String> {
    let mut resources = vec![];
    let mut types = vec![];
    let mut resource_types = vec![];

    for sd in load::at_level(definitions, level)
        .into_iter()
        .filter(|sd| sd.is_generated())
    {
        let is_resource = conditionals::is_resource_sd(sd);

        // A data type is shared whole. Of a resource, the types generated
        // inside it can be.
        let whole = match ctx.target {
            GenerationTarget::WholeModel => true,
            GenerationTarget::SharedAcrossReleases(shared) if is_resource => {
                shared.has_types_from(sd)
            }
            GenerationTarget::SharedAcrossReleases(shared) => shared.has(sd),
            GenerationTarget::OwnToRelease(shared) => !shared.has(sd),
        };
        if !whole {
            continue;
        }

        let generated: TokenStream = generate_from_structure_definition(sd, ctx)?
            .0
            .into_iter()
            .filter(|(name, _)| match ctx.target {
                GenerationTarget::SharedAcrossReleases(shared) => {
                    !is_resource || shared.has_type_from_resource(name)
                }
                GenerationTarget::OwnToRelease(shared) => {
                    !(is_resource && shared.has_type_from_resource(name))
                }
                GenerationTarget::WholeModel => true,
            })
            .map(|(_, generated)| generated.code)
            .collect();

        if is_resource {
            resource_types.push(ResourceTypeInfo {
                resource_type: sd.type_.clone().expect("resource has no type"),
                rust_type_name: sd.id.clone().expect("resource has no id"),
            });
            resources.push(generated);
        } else {
            types.push(generated);
        }
    }

    Ok(GeneratedTypes {
        resources,
        types,
        resource_types,
    })
}

/// The resource types of every release, in the shared module. A release's own
/// are its `ResourceType`.
const ANY_RESOURCE_TYPE: &str = "AnyResourceType";

/// How a resource type enum reads one of its types from a name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// By `TryFrom`: the types are one release's, so the name says enough.
    OneRelease,
    /// By `named`, which [`resource_type_releases`] builds `parse` and
    /// `parse_any_release` on: the types are every release's, so whoever reads
    /// a name says for which release.
    EveryRelease,
}

/// An enum of `resource_types` named `name`, their names, and reading one from
/// its name as `named` says. `error` defines `ResourceTypeError` beside it: a
/// release's `ResourceType` uses the shared module's.
fn resource_type_definition(
    name: &Ident,
    resource_types: &[ResourceTypeInfo],
    error: bool,
    named: Named,
) -> TokenStream {
    let enum_variants = resource_types.iter().map(|resource_type_info| {
        let variant = rust_resource_ident(&resource_type_info.rust_type_name);
        let type_name = &resource_type_info.resource_type;

        if resource_type_info.rust_type_name == resource_type_info.resource_type {
            quote! { #variant }
        } else {
            quote! {
                #[serde(rename = #type_name)]
                #variant
            }
        }
    });

    let resource_names = resource_types
        .iter()
        .map(|resource_type_info| &resource_type_info.resource_type);

    let to_str_arms = resource_types.iter().map(|resource_type_info| {
        let variant = rust_resource_ident(&resource_type_info.rust_type_name);
        let resource_name = &resource_type_info.resource_type;

        quote! { #name::#variant => #resource_name }
    });

    // Each name a type is read from, and the type.
    let readers = resource_types.iter().map(|resource_type_info| {
        let rust_type_name = &resource_type_info.rust_type_name;
        let resource_name = &resource_type_info.resource_type;
        let variant = rust_resource_ident(rust_type_name);
        let pattern = if rust_type_name == resource_name {
            quote! { #resource_name }
        } else {
            quote! { #rust_type_name | #resource_name }
        };

        (pattern, quote! { #name::#variant })
    });
    let from_name = match named {
        Named::OneRelease => {
            let arms = readers.map(|(pattern, variant)| quote! { #pattern => Ok(#variant) });

            quote! {
                impl TryFrom<String> for #name {
                    type Error = ResourceTypeError;

                    fn try_from(s: String) -> Result<Self, Self::Error> {
                        Self::try_from(s.as_str())
                    }
                }

                impl TryFrom<&str> for #name {
                    type Error = ResourceTypeError;

                    fn try_from(s: &str) -> Result<Self, Self::Error> {
                        match s {
                            #(#arms),*,
                            _ => Err(ResourceTypeError::Invalid(s.to_string())),
                        }
                    }
                }
            }
        }
        Named::EveryRelease => {
            let arms = readers.map(|(pattern, variant)| quote! { #pattern => Some(#variant) });

            quote! {
                impl #name {
                    /// The resource type named `name`, whichever release defines it.
                    fn named(name: &str) -> Option<Self> {
                        match name {
                            #(#arms),*,
                            _ => None,
                        }
                    }
                }
            }
        }
    };

    let error = error.then(|| {
        quote! {
            #[derive(Error, Debug)]
            pub enum ResourceTypeError {
                #[error("Invalid resource type: {0}")]
                Invalid(String),
            }
        }
    });

    quote! {
        #error

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize, PartialOrd, Ord)]
        pub enum #name {
            #(#enum_variants),*
        }

        impl #name {
            /// The FHIR name of every resource type, as `as_ref` returns it.
            pub const NAMES: &'static [&'static str] = &[#(#resource_names),*];
        }

        impl AsRef<str> for #name {
            fn as_ref(&self) -> &str {
                match self {
                    #(#to_str_arms),*
                }
            }
        }

        #from_name
    }
}

/// What `AnyResourceType` answers about the releases: it is the types of
/// every release, and each knows which releases define it.
fn resource_type_releases(shared: &Shared) -> TokenStream {
    let name = format_ident!("{ANY_RESOURCE_TYPE}");
    let variants = shared
        .resource_types()
        .map(|resource_type| rust_resource_ident(resource_type.rust_type_name));
    let releases = shared
        .resource_types()
        .map(|resource_type| resource_type.releases);
    let release_variants = shared
        .releases
        .iter()
        .map(|release| format_ident!("{}", shared::release_variant(release)));
    // The types of each release: the ones with the release's bit.
    let release_types = (0..shared.releases.len()).map(|number| {
        shared
            .resource_types()
            .filter(move |resource_type| resource_type.releases & (1 << number) != 0)
            .map(|resource_type| rust_resource_ident(resource_type.rust_type_name))
            .collect::<Vec<_>>()
    });

    quote! {
        impl #name {
            /// Every resource type, of any release, in the order of the enum.
            pub const ALL: &'static [#name] = &[#(#name::#variants),*];

            /// The releases that define each type of [`AnyResourceType::ALL`]:
            /// a bit for each release, at its number.
            const RELEASES: &'static [u8] = &[#(#releases),*];

            /// Whether `release` defines this resource type.
            #[must_use]
            pub const fn defined_in(self, release: FHIRRelease) -> bool {
                Self::RELEASES[self as usize] & (1 << release as u8) != 0
            }

            /// The resource types `release` defines, in the order of the enum.
            #[must_use]
            pub const fn of(release: FHIRRelease) -> &'static [#name] {
                match release {
                    #(FHIRRelease::#release_variants => &[#(#name::#release_types),*]),*
                }
            }

            /// The resource type named `name`, when `release` defines it.
            ///
            /// # Errors
            ///
            /// Returns [`ResourceTypeError::Invalid`] if `name` is no resource
            /// type, or one `release` does not define.
            pub fn parse(release: FHIRRelease, name: &str) -> Result<Self, ResourceTypeError> {
                Self::named(name)
                    .filter(|resource_type| resource_type.defined_in(release))
                    .ok_or_else(|| ResourceTypeError::Invalid(name.to_string()))
            }

            /// The resource type named `name` in any release, for what belongs
            /// to no one project: a scope, a stored job, a tool's arguments.
            /// What serves a project reads a name with [`Self::parse`], as a
            /// type of the project's release.
            ///
            /// # Errors
            ///
            /// Returns [`ResourceTypeError::Invalid`] if `name` is no resource
            /// type of any release.
            pub fn parse_any_release(name: &str) -> Result<Self, ResourceTypeError> {
                Self::named(name).ok_or_else(|| ResourceTypeError::Invalid(name.to_string()))
            }
        }
    }
}

/// The shared module's `resources.rs`: `AnyResourceType`, for every release.
fn shared_resources(shared: &Shared) -> TokenStream {
    let resource_types: Vec<_> = shared
        .resource_types()
        .map(|resource_type| ResourceTypeInfo {
            resource_type: resource_type.resource_type.to_string(),
            rust_type_name: resource_type.rust_type_name.to_string(),
        })
        .collect();

    let definition = resource_type_definition(
        &format_ident!("{ANY_RESOURCE_TYPE}"),
        &resource_types,
        true,
        Named::EveryRelease,
    );
    let releases = resource_type_releases(shared);

    // What the shared types generated from resources name.
    let imports = shared.type_from_resource_names().next().map(|_| {
        quote! {
            use super::types::*;
            use super::terminology;
            use haste_reflect::{MetaValue, derive::Reflect};
            use haste_fhir_serialization_json;
        }
    });
    // A shared resource filters its own elements, so the error is shared.
    let filter_fields_error = generate_filter_fields_error();
    let version_agnostic = version_agnostic_resources(shared);

    // Generated code: a match on a resource type has an arm for each of them.
    quote! {
        #![allow(non_snake_case, clippy::too_many_lines, clippy::wildcard_imports)]
        #![doc = " @generated by `cargo codegen types` - do not edit."]
        use super::FHIRRelease;
        use thiserror::Error;
        #imports

        #definition
        #releases
        #filter_fields_error
        #version_agnostic
    }
}

/// The arms that give `body` for a resource of any release with a model.
/// `pattern` is what matches one release's, and `bound` binds the whole
/// resource as `resource`. The releases every build compiles share one arm.
/// A release behind a feature has its own, compiled with its model: an
/// alternative of a pattern takes no attribute.
fn resource_arms(
    releases: &[ReleaseNames],
    bound: bool,
    pattern: impl Fn(&ReleaseNames) -> TokenStream,
    body: &TokenStream,
) -> TokenStream {
    let binding = bound.then(|| quote! { resource @ });
    let (gated, always): (Vec<_>, Vec<_>) = releases
        .iter()
        .partition(|release| release.gate().is_some());
    let always = match always
        .iter()
        .map(|release| pattern(release))
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => quote! {},
        [only] => quote! { #binding #only => #body, },
        several if bound => quote! { #binding (#(#several)|*) => #body, },
        several => quote! { #(#several)|* => #body, },
    };
    let gated = gated.iter().map(|release| {
        let (gate, pattern) = (release.gate(), pattern(release));
        quote! { #gate #binding #pattern => #body, }
    });

    quote! { #always #(#gated)* }
}

/// The arms that answer `None` for each release whose model a build may
/// leave out: what stands in for the release's own arm in a build without
/// its feature.
fn not_compiled(releases: &[ReleaseNames], release: &TokenStream) -> TokenStream {
    releases
        .iter()
        .filter_map(|names| {
            let (variant, gate_off) = (&names.variant, names.gate_off()?);
            Some(quote! { #gate_off #release::#variant => None, })
        })
        .collect()
}

/// `VersionAgnosticResource` and `TryFrom<Resource>` for each shared resource:
/// the variant of its name in the `Resource` of each release with a model.
pub(super) fn version_agnostic_resources(shared: &Shared) -> TokenStream {
    // An arm for each release with a model.
    let releases = shared.modeled();
    let not_compiled = not_compiled(&releases, &quote! { FHIRRelease });
    let unmodeled = shared.unmodeled();
    let unmodeled =
        (!unmodeled.is_empty()).then(|| quote! { #(FHIRRelease::#unmodeled)|* => None, });
    // Every release's resource, named: a wildcard would match a release
    // `Resource` gains without the generator knowing it.
    let other = |ReleaseNames {
                     variant: release, ..
                 }: &ReleaseNames| quote! { crate::Resource::#release(_) };
    let none = resource_arms(&releases, false, other, &quote! { None });
    let handed_back = resource_arms(&releases, true, other, &quote! { Err(resource) });

    let impls = shared.resources().map(|name| {
        let resource = type_ident(name);
        // The resource's variant of each release's `Resource`.
        let resource_variant = rust_resource_ident(name);
        // The resource is one type in every release.
        let held = |ReleaseNames { variant: release, module, .. }: &ReleaseNames| quote! {
            crate::Resource::#release(crate::#module::generated::resources::Resource::#resource_variant(resource))
        };
        let some = resource_arms(&releases, false, held, &quote! { Some(resource) });
        let ok = resource_arms(&releases, false, held, &quote! { Ok(resource) });
        let into_release: TokenStream = releases
            .iter()
            .map(|names| {
                let gate = names.gate();
                let ReleaseNames { variant: release, module, .. } = names;

                quote! {
                    #gate FHIRRelease::#release => Some(crate::Resource::#release(
                        crate::#module::generated::resources::Resource::#resource_variant(self),
                    )),
                }
            })
            .collect();

        quote! {
            impl crate::VersionAgnosticResource for #resource {
                #[inline]
                fn of(resource: &crate::Resource) -> Option<&Self> {
                    match resource {
                        #some
                        #none
                    }
                }

                #[inline]
                fn of_mut(resource: &mut crate::Resource) -> Option<&mut Self> {
                    match resource {
                        #some
                        #none
                    }
                }

                #[inline]
                fn into_release(self, release: FHIRRelease) -> Option<crate::Resource> {
                    match release {
                        #into_release
                        #not_compiled
                        #unmodeled
                    }
                }
            }

            impl TryFrom<crate::Resource> for #resource {
                type Error = crate::Resource;

                /// The resource `resource` holds. A resource of any other type
                /// is handed back.
                #[inline]
                fn try_from(resource: crate::Resource) -> Result<Self, crate::Resource> {
                    match resource {
                        #ok
                        #handed_back
                    }
                }
            }
        }
    });

    quote! { #(#impls)* }
}

/// A release's `ResourceType` to and from `AnyResourceType`. Every type of a
/// release is one of every release's, so that way always succeeds. The other
/// way is where a type is asked whether the release defines it: once, and what
/// holds the release's `ResourceType` afterwards need not ask again.
///
/// `every` says the release defines every type of `AnyResourceType`, and then
/// both ways always succeed.
fn resource_type_conversions(resource_types: &[ResourceTypeInfo], every: bool) -> TokenStream {
    let any = format_ident!("{ANY_RESOURCE_TYPE}");
    let variants: Vec<_> = resource_types
        .iter()
        .map(|resource_type_info| rust_resource_ident(&resource_type_info.rust_type_name))
        .collect();

    // A match that names every type has no other arm.
    let not_defined = (!every).then(|| {
        quote! { other => Err(ResourceTypeError::Invalid(other.as_ref().to_string())), }
    });

    quote! {
        impl From<ResourceType> for #any {
            fn from(resource_type: ResourceType) -> Self {
                match resource_type {
                    #(ResourceType::#variants => #any::#variants),*
                }
            }
        }

        impl TryFrom<#any> for ResourceType {
            type Error = ResourceTypeError;

            /// # Errors
            ///
            /// Returns [`ResourceTypeError::Invalid`] if this release does not
            /// define the type.
            fn try_from(resource_type: #any) -> Result<Self, Self::Error> {
                match resource_type {
                    #(#any::#variants => Ok(ResourceType::#variants),)*
                    #not_defined
                }
            }
        }
    }
}

/// Reading a resource of a release by its `ResourceType`, and an empty one.
/// A release has a resource for each of its types, so both always answer.
/// `ResourceType::deserialize` and `default_resource`. `release` is the
/// release's path and what it shares, when it shares types: a shared
/// resource has no release of its own, so it is read inside this one.
fn resource_type_resources(
    resource_types: &[ResourceTypeInfo],
    release: Option<(&TokenStream, &Shared)>,
) -> TokenStream {
    let deserialize_arms = resource_types.iter().map(|resource_type_info| {
        let variant = rust_resource_ident(&resource_type_info.rust_type_name);
        let scope = release
            .filter(|(_, shared)| shared.has_resource(&resource_type_info.rust_type_name))
            .map(|(release, _)| {
                quote! {
                    let _release = haste_fhir_serialization_json::release::enter(#release as u8);
                }
            });

        quote! {
            ResourceType::#variant => {
                #scope
                Ok(Resource::#variant(serde_json::from_str::<#variant>(
                    haste_fhir_serialization_json::json_text(data)?,
                )?))
            }
        }
    });

    let variants = resource_types
        .iter()
        .map(|resource_type_info| rust_resource_ident(&resource_type_info.rust_type_name));

    quote! {
        impl ResourceType {
            /// Deserializes `data` as a resource of this type.
            ///
            /// Not generic, so the readers of every resource type are compiled
            /// here once: a generic function is compiled again by each crate
            /// that calls it.
            ///
            /// # Errors
            ///
            /// Returns a `DeserializeError` if `data` is not a valid resource of this type.
            pub fn deserialize(self, data: &[u8]) -> Result<Resource, haste_fhir_serialization_json::errors::DeserializeError> {
                match self {
                    #(#deserialize_arms)*
                }
            }

            /// A resource of this type with nothing set, as `Default` gives it.
            ///
            /// It stands in for a resource in memory. Its required elements are
            /// empty too and are left out when it is written as JSON, so what it
            /// serializes to does not read back as the type.
            #[must_use]
            pub fn default_resource(self) -> Resource {
                match self {
                    #(ResourceType::#variants => Resource::#variants(#variants::default())),*
                }
            }
        }
    }
}

fn generate_filter_fields_error() -> TokenStream {
    quote! {
        #[derive(Error, Debug)]
        pub enum FilterFieldsError {
            #[error("Unknown or unsupported _elements field '{0}' for resource type '{1}'")]
            UnknownField(String, String),
        }
    }
}

pub struct GeneratedCode {
    pub resources: TokenStream,
    pub types: TokenStream,
}

/*
 * 067  public static final String FP_String = "http://hl7.org/fhirpath/System.String";
 * 068  public static final String FP_Boolean = "http://hl7.org/fhirpath/System.Boolean";
 * 069  public static final String FP_Integer = "http://hl7.org/fhirpath/System.Integer";
 * 070  public static final String FP_Decimal = "http://hl7.org/fhirpath/System.Decimal";
 * 071  public static final String FP_Quantity = "http://hl7.org/fhirpath/System.Quantity";
 * 072  public static final String FP_DateTime = "http://hl7.org/fhirpath/System.DateTime";
 * "http://hl7.org/fhirpath/System.Date"
 * 073  public static final String FP_Time = "http://hl7.org/fhirpath/System.Time";
 */
#[allow(dead_code)]
static PRIMITIVE_TYPES: &[&str] = &[
    "http://hl7.org/fhirpath/System.String",
    "http://hl7.org/fhirpath/System.Boolean",
    "http://hl7.org/fhirpath/System.Integer",
    "http://hl7.org/fhirpath/System.Decimal",
    "http://hl7.org/fhirpath/System.Quantity",
    "http://hl7.org/fhirpath/System.DateTime",
    "http://hl7.org/fhirpath/System.Date",
    "http://hl7.org/fhirpath/System.Time",
];

/// Generates the resource and data type structs of `target` for `definitions`,
/// in the order they are given. `release` is the module of the model the
/// definitions are of (`r4`). The shared target has no resources, only the
/// types generated inside them.
pub fn generate(
    release: &str,
    definitions: &[StructureDefinition],
    level: Option<&'static str>,
    inlined_terminology: &HashMap<String, String>,
    resource_types: &ResourceTypes,
    target: GenerationTarget,
) -> Result<GeneratedCode, String> {
    let (mut resource_code, mut type_code) = generate_headers(target);

    let ctx = Context {
        release,
        target,
        inlined_terminology,
        resource_types,
    };

    let generated = generate_fhir_types(definitions, level, ctx)?;

    type_code.extend(generated.types);
    type_code.extend(release_extension_values(definitions, level, ctx));
    type_code.extend(parameters::values(definitions, level, ctx));

    if let GenerationTarget::SharedAcrossReleases(shared) = target {
        let mut resources = shared_resources(shared);
        resources.extend(generated.resources);

        return Ok(GeneratedCode {
            resources,
            types: type_code,
        });
    }

    resource_code.extend(generated.resources);
    resource_code.extend(parameters::conversions(definitions, level, ctx)?);

    // A release that shares types reads its `Resource` as itself: a shared
    // resource has no release of its own.
    let release_of_shared = match target {
        GenerationTarget::OwnToRelease(_) => Some(release_path(release)),
        GenerationTarget::WholeModel | GenerationTarget::SharedAcrossReleases(_) => None,
    };

    resource_code.extend(generate_resource_enum(
        &generated.resource_types,
        release_of_shared.as_ref(),
    ));
    resource_code.extend(match target {
        // `ResourceType` is the shared one, which may have types of other
        // releases.
        GenerationTarget::OwnToRelease(shared) => {
            let module = shared_module();
            let any = format_ident!("{ANY_RESOURCE_TYPE}");
            let names = shared
                .type_from_resource_names()
                .map(|name| format_ident!("{name}"));
            let reexports = quote! { pub use #module::resources::{#(#names),*}; };
            let definition = resource_type_definition(
                &format_ident!("ResourceType"),
                &generated.resource_types,
                false,
                Named::OneRelease,
            );
            let conversions = resource_type_conversions(
                &generated.resource_types,
                shared.resource_types().count() == generated.resource_types.len(),
            );
            let resources = resource_type_resources(
                &generated.resource_types,
                release_of_shared.as_ref().map(|release| (release, shared)),
            );

            quote! {
                pub use #module::resources::{#any, FilterFieldsError, ResourceTypeError};
                #reexports
                #definition
                #conversions
                #resources
            }
        }
        GenerationTarget::WholeModel | GenerationTarget::SharedAcrossReleases(_) => {
            let definition = resource_type_definition(
                &format_ident!("ResourceType"),
                &generated.resource_types,
                true,
                Named::OneRelease,
            );
            let resources = resource_type_resources(&generated.resource_types, None);
            let filter_fields_error = generate_filter_fields_error();

            quote! {
                #definition
                #resources
                #filter_fields_error
            }
        }
    });

    Ok(GeneratedCode {
        resources: resource_code,
        types: type_code,
    })
}

/// `ExtensionValue`: the values of an extension that this release defines its
/// own way, which the shared `Extension` holds in the release's variant.
fn release_extension_values(
    definitions: &[StructureDefinition],
    level: Option<&'static str>,
    ctx: Context,
) -> Option<TokenStream> {
    let GenerationTarget::OwnToRelease(shared) = ctx.target else {
        return None;
    };
    let types = shared.release_extension_values(ctx.release);

    let element = load::at_level(definitions, level)
        .into_iter()
        .filter(|sd| sd.id.as_deref() == Some("Extension") && shared.has(sd))
        .find_map(|sd| {
            sd.snapshot
                .as_ref()?
                .element
                .iter()
                .find(|element| element.path.as_deref() == Some(EXTENSION_VALUE))
        })?;

    (!types.is_empty())
        .then(|| type_choice_enum("ExtensionValue", element, &types, std::iter::empty(), ctx).code)
}

fn generate_headers(target: GenerationTarget) -> (TokenStream, TokenStream) {
    // Generated code: every resource match covers all ~150 resource types, so
    // long function bodies are expected.
    // A release that shares types takes its errors from the shared module.
    let error = match target {
        GenerationTarget::OwnToRelease(_) => None,
        GenerationTarget::WholeModel | GenerationTarget::SharedAcrossReleases(_) => {
            Some(quote! { use thiserror::Error; })
        }
    };
    let resource_code = quote! {
        #![allow(non_snake_case, clippy::too_many_lines, clippy::wildcard_imports)]
        #![doc = " @generated by `cargo codegen types` - do not edit."]
        use self::super::types::*;
        use self::super::terminology;
        use haste_reflect::{MetaValue, derive::Reflect};
        use haste_fhir_serialization_json;
        #error
    };

    let type_code = match target {
        GenerationTarget::WholeModel => quote! {
            #![allow(non_snake_case)]
            #![doc = " @generated by `cargo codegen types` - do not edit."]
            use self::super::resources::Resource;
            use self::super::terminology;
            use haste_reflect::{MetaValue, derive::Reflect};
            use haste_fhir_serialization_json;
        },
        GenerationTarget::OwnToRelease(shared) => {
            let module = shared_module();
            let names = shared.type_names().map(|name| format_ident!("{name}"));

            quote! {
                #![allow(non_snake_case)]
                #![doc = " @generated by `cargo codegen types` - do not edit."]
                // R4's own types hold a resource; another release's may not.
                #[allow(unused_imports)]
                use self::super::resources::Resource;
                use self::super::terminology;
                use haste_reflect::{MetaValue, derive::Reflect};
                use haste_fhir_serialization_json;
                pub use #module::types::{#(#names),*};
            }
        }
        GenerationTarget::SharedAcrossReleases(_) => quote! {
            #![allow(non_snake_case)]
            #![doc = " @generated by `cargo codegen types` - do not edit."]
            use self::super::terminology;
            use haste_reflect::{MetaValue, derive::Reflect};
            use haste_fhir_serialization_json;
        },
    };

    (resource_code, type_code)
}

/// The definition of a release's `Resource` enum, and how it is read from
/// JSON. `release` is the release's path when it shares types: reading the
/// enum then enters the release, so a shared resource, which enters none
/// itself, is read as this one.
fn resource_enum_definition(
    resource_types: &[ResourceTypeInfo],
    release: Option<&TokenStream>,
) -> TokenStream {
    // Each variant as serde reads it: by its `resourceType`.
    let tagged_variants = resource_types.iter().map(|resource_type_info| {
        let rust_struct_name = &resource_type_info.rust_type_name;
        let resource_type_name = &resource_type_info.resource_type;

        let variant = rust_resource_ident(rust_struct_name);

        if rust_struct_name == resource_type_name {
            quote! {
                #variant(#variant)
            }
        } else {
            quote! {
                #[serde(rename = #resource_type_name)]
                #variant(#variant)
            }
        }
    });

    let Some(release) = release else {
        return quote! {
            #[derive(
                Clone,
                Reflect,
                Debug,
                haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
                serde::Deserialize,
            )]
            #[fhir_serialize_type = "enum-variant"]
            #[serde(tag = "resourceType")]
            pub enum Resource {
                #(#tagged_variants),*
            }
        };
    };

    let variants = resource_types
        .iter()
        .map(|resource_type_info| rust_resource_ident(&resource_type_info.rust_type_name));

    // serde reads `Resource` through a copy of its variants, so that reading
    // can be wrapped in the release.
    quote! {
        #[derive(
            Clone,
            Reflect,
            Debug,
            haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
        )]
        #[fhir_serialize_type = "enum-variant"]
        pub enum Resource {
            #(#variants(#variants)),*
        }

        #[derive(serde::Deserialize)]
        #[serde(remote = "Resource", tag = "resourceType")]
        enum TaggedResource {
            #(#tagged_variants),*
        }

        impl<'de> serde::Deserialize<'de> for Resource {
            fn deserialize<D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Self, D::Error> {
                let _release =
                    haste_fhir_serialization_json::release::enter(#release as u8);

                TaggedResource::deserialize(deserializer)
            }
        }
    }
}

/// The `Resource` enum of a release: see [`resource_enum_definition`] for
/// `release`.
fn generate_resource_enum(
    resource_types: &[ResourceTypeInfo],
    release: Option<&TokenStream>,
) -> TokenStream {
    let definition = resource_enum_definition(resource_types, release);

    let resource_to_resource_type_match_arms = resource_types.iter().map(|resource_type_info| {
        let resource_type_ident = format_ident!("{}", &resource_type_info.rust_type_name);

        quote! {
            Resource::#resource_type_ident(_) => ResourceType::#resource_type_ident
        }
    });

    let resource_to_id_match_arms = resource_types.iter().map(|resource_type_info| {
        let resource_type_ident = format_ident!("{}", &resource_type_info.rust_type_name);

        quote! {
            Resource::#resource_type_ident(r) => &r.id
        }
    });

    let filter_fields = resource_types.iter().map(|resource_type_info| {
        let resource_type_ident = format_ident!("{}", &resource_type_info.rust_type_name);

        quote! {
            Resource::#resource_type_ident(r) => r.filter(fields).map(Resource::#resource_type_ident)
        }
    });

    quote! {
        #definition

        impl Resource {
            /// Returns true if the resource is empty, false otherwise.
            pub fn empty(&self) -> bool {
                false
            }

            /// Keeps `id`, `meta`, the mandatory elements and the elements named in `fields`.
            ///
            /// # Errors
            ///
            /// Returns [`FilterFieldsError::UnknownField`] if `fields` names an element
            /// this resource does not have.
            pub fn filter(self, fields: &[&str]) -> Result<Resource, FilterFieldsError> {
                match self {
                    #(#filter_fields),*
                }
            }

            pub fn resource_type(&self) -> ResourceType {
                match self {
                    #(#resource_to_resource_type_match_arms),*
                }
            }

            pub fn id(&self) -> &Option<String> {
                match self {
                    #(#resource_to_id_match_arms),*
                }
            }
        }
    }
}
