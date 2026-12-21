use proc_macro::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Expr, Field, Lit, Meta, parse_macro_input};

fn get_attribute_rename(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        Meta::NameValue(name_value) => {
            if name_value.path.is_ident("rename_field") {
                match &name_value.value {
                    Expr::Lit(lit) => match &lit.lit {
                        Lit::Str(lit) => Some(lit.value()),
                        _ => panic!("Expected a string literal"),
                    },
                    _ => panic!("Expected a string literal"),
                }
            } else {
                None
            }
        }
        _ => None,
    })
}

fn is_optional(field: &Field) -> bool {
    if let syn::Type::Path(type_path) = &field.ty
        && let Some(segment) = type_path.path.segments.first()
    {
        return segment.ident == "Option";
    }
    false
}

fn get_attribute_fhir_type(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        Meta::NameValue(name_value) => {
            if name_value.path.is_ident("fhir_type") {
                match &name_value.value {
                    Expr::Lit(lit) => match &lit.lit {
                        Lit::Str(lit) => Some(lit.value()),
                        _ => panic!("Expected a string literal"),
                    },
                    _ => panic!("Expected a string literal"),
                }
            } else {
                None
            }
        }
        _ => None,
    })
}

/// The name a field goes by: its `rename_field`, or else its identifier.
/// `fields` lists it and `get_field` and `get_field_mut` answer to it, so every
/// name a value lists is one it can be asked for.
fn field_name(field: &Field) -> String {
    get_attribute_rename(&field.attrs).unwrap_or_else(|| field.ident.as_ref().unwrap().to_string())
}

fn expand_struct(input: &DeriveInput, data: &syn::DataStruct) -> TokenStream {
    let fhir_type = get_attribute_fhir_type(&input.attrs);
    let all_fields = data.fields.iter().map(field_name);

    let name = &input.ident;

    let accessors = data.fields.iter().map(|field| {
        let name = field_name(field);

        let accessor = field.ident.clone().unwrap();

        if is_optional(field) {
            quote! {
                #name => if let Some(v) = self.#accessor.as_ref() {
                    Some(v)
                } else {
                    None
                }
            }
        } else {
            quote! {
                #name => Some(&self.#accessor)
            }
        }
    });

    let mutable_accessor = data.fields.iter().map(|field| {
        let name = field_name(field);

        let accessor = field.ident.clone().unwrap();

        quote! {
            #name => Some(&mut self.#accessor)
        }
    });

    quote! {
        impl haste_reflect::MetaValue for #name {
            fn fields(&self) -> &'static [&'static str] {
                &[#(#all_fields),*]
            }

            fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
                match field {
                    #(#accessors),*,
                    _ => None,
                }
            }

            fn get_field_mut<'a>(&'a mut self, field: &str) -> Option<&'a mut dyn MetaValue> {
                match field {
                    #(#mutable_accessor),*,
                    _ => None,
                }
            }

            fn get_index_mut<'a>(&'a mut self, _index: usize) -> Option<&'a mut dyn MetaValue> {
                None
            }

            fn get_index<'a>(&'a self, _index: usize) -> Option<&'a dyn MetaValue> {
                None
            }

            fn fhir_type(&self) -> &'static str {
                #fhir_type
            }

            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }

            fn flatten(&self) -> Vec<&dyn MetaValue> {
                vec![self]
            }

            fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
                out.push(self);
            }

            fn is_many(&self) -> bool {
                false
            }
        }
    }
    .into()
}

/// One match arm per variant, each making `call` on the value the variant
/// holds.
fn delegate(data: &syn::DataEnum, call: impl quote::ToTokens) -> Vec<impl quote::ToTokens> {
    data.variants
        .iter()
        .map(|variant| {
            let name = &variant.ident;
            quote! { Self::#name(k) => k.#call }
        })
        .collect()
}

fn expand_enum(input: &DeriveInput, data: &syn::DataEnum) -> TokenStream {
    let enum_name = &input.ident;

    let variants_fields = delegate(data, quote! { fields() });
    let variants_get_field = delegate(data, quote! { get_field(field) });
    let variants_get_index = delegate(data, quote! { get_index(field) });
    let variants_get_field_mut = delegate(data, quote! { get_field_mut(field) });
    let variants_get_index_mut = delegate(data, quote! { get_index_mut(index) });
    let variants_as_any = delegate(data, quote! { as_any() });
    let variants_as_any_mut = delegate(data, quote! { as_any_mut() });
    let variants_clear = delegate(data, quote! { clear() });
    let variants_retain = delegate(data, quote! { retain(keep) });
    let variants_flatten = delegate(data, quote! { flatten() });
    let variants_flatten_into = delegate(data, quote! { flatten_into(out) });
    let variants_fhir_type = delegate(data, quote! { fhir_type() });

    quote! {
        impl haste_reflect::MetaValue for #enum_name {
            fn fields(&self) -> &'static [&'static str] {
                match self {
                    #(#variants_fields),*
                }
            }

            fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
                match self {
                    #(#variants_get_field),*
                }
            }

            fn get_index<'a>(&'a self, field: usize) -> Option<&'a dyn MetaValue> {
                match self {
                    #(#variants_get_index),*
                }
            }

            fn get_field_mut<'a>(&'a mut self, field: &str) -> Option<&'a mut dyn MetaValue> {
                match self {
                    #(#variants_get_field_mut),*
                }
            }

            fn get_index_mut<'a>(&'a mut self, index: usize) -> Option<&'a mut dyn MetaValue> {
                match self {
                    #(#variants_get_index_mut),*
                }
            }

            fn fhir_type(&self) -> &'static str {
                match self {
                    #(#variants_fhir_type),*
                }
            }

            fn as_any(&self) -> &dyn std::any::Any {
                match self {
                    #(#variants_as_any),*
                }
            }

            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                match self {
                    #(#variants_as_any_mut),*
                }
            }

            fn clear(&mut self) -> bool {
                match self {
                    #(#variants_clear),*
                }
            }

            fn retain(&mut self, keep: &mut dyn FnMut(&mut dyn MetaValue) -> bool) {
                match self {
                    #(#variants_retain),*
                }
            }

            fn flatten(&self) -> Vec<&dyn MetaValue> {
                match self {
                    #(#variants_flatten),*
                }
            }

            fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
                match self {
                    #(#variants_flatten_into),*
                }
            }

            fn is_many(&self) -> bool {
                false
            }
        }
    }
    .into()
}

#[proc_macro_derive(Reflect, attributes(rename_field, fhir_type))]
pub fn haste_reflect(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match input.data {
        Data::Struct(ref data) => expand_struct(&input, data),
        Data::Enum(ref data) => expand_enum(&input, data),
        Data::Union(_) => todo!("Union not supported"),
    }
}
