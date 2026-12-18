use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput};

use crate::{
    DeserializeComplexType,
    utilities::{
        TypeInformation, get_attribute_value, is_attribute_present, is_number_written_as_string,
        is_optional_field, is_type_string, process_field, type_as_turbofish_tokens,
    },
};

fn extension_derive() -> proc_macro2::TokenStream {
    quote! {
         struct Companion<'a, Ext: serde::Serialize> {
            id: &'a Option<String>,
            extension: &'a Option<Vec<Ext>>,
        }

        impl<'a, Ext: serde::Serialize> serde::Serialize for Companion<'a, Ext> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeMap;
                let mut m = serializer.serialize_map(None)?;
                if let Some(id) = self.id {
                    m.serialize_entry("id", id)?;
                }
                if let Some(ext) = self.extension {
                    m.serialize_entry("extension", ext)?;
                }
                m.end()
            }
        }

        // The key of a primitive's id and extensions: its value's key after
        // `_`, written without a `String` of the two.
        struct ElementKey<'a>(&'a str);

        impl serde::Serialize for ElementKey<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(&format_args!("_{}", self.0))
            }
        }
    }
}

/// How a primitive's value is written: the items to declare first, then the
/// value of `self` and of an `item` of a list, to serialize. A number written
/// as a string (R5's `integer64`) goes through a shim that writes it as JSON
/// text; every other value is written as it is.
fn value_writer(
    attrs: &[syn::Attribute],
) -> (
    proc_macro2::TokenStream,
    proc_macro2::TokenStream,
    proc_macro2::TokenStream,
) {
    if !is_number_written_as_string(attrs) {
        return (quote! {}, quote! { &self.value }, quote! { &item.value });
    }
    (
        quote! {
            struct NumberAsString<'a, T>(&'a Option<T>);

            impl<T: std::fmt::Display> serde::Serialize for NumberAsString<'_, T> {
                fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                    match self.0 {
                        Some(value) => serializer.collect_str(value),
                        None => serializer.serialize_none(),
                    }
                }
            }
        },
        quote! { &NumberAsString(&self.value) },
        quote! { NumberAsString(&item.value) },
    )
}

pub fn fhir_primitive_serialization(input: DeriveInput) -> TokenStream {
    let name = input.ident;

    let extension_derive = extension_derive();
    let (value_shim, self_value, item_value) = value_writer(&input.attrs);

    match input.data {
        Data::Struct(data) => {
            let value_field = data
                .fields
                .iter()
                .find(|f| f.ident.as_ref().unwrap() == "value")
                .unwrap();
            // Value could be optional or not depending on SD.
            let function_to_check_empty = if is_optional_field(value_field) {
                // Special handling for string types: empty string is considered empty even if the field is present.
                if is_type_string(&value_field.ty) {
                    quote! {
                        as_ref().map(|s| s.is_empty()).unwrap_or(true)
                    }
                } else {
                    quote! {
                        is_none()
                    }
                }
            // Markdown has a non-optional value field, but empty string is considered empty.
            // Should only be string that hits this.
            } else {
                quote! {
                    is_empty()
                }
            };

            let serialize = quote! {
                impl serde::Serialize for #name {
                    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                        where
                            S: serde::Serializer,
                        {
                        #value_shim
                        serde::Serialize::serialize(#self_value, serializer)
                    }
                }

                impl #name {
                    pub fn serialize_as_field<M: serde::ser::SerializeMap>(&self, field_name: &str, serializer: &mut M) -> Result<(), M::Error> {
                        #value_shim
                        if !self.value.#function_to_check_empty {
                            serializer.serialize_entry(field_name, #self_value)?;
                        }

                        if self.extension.is_some() || self.id.is_some() {
                            // Inline companion serializer so we don't depend on Element type here.
                            #extension_derive

                            serializer.serialize_entry(
                                &ElementKey(field_name),
                                &Companion { id: &self.id, extension: &self.extension },
                            )?;
                        }

                        Ok(())
                    }

                    pub fn serialize_as_vector<M: serde::ser::SerializeMap>(field_name: &str, values: &[Self], serializer: &mut M) -> Result<(), M::Error> {
                        // Inline companion serializer so we don't depend on Element type here.
                        #extension_derive

                        // The id and extensions of each item that has either, `null` for the others.
                        struct Companions<'a>(&'a [#name]);

                        impl serde::Serialize for Companions<'_> {
                            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                                serializer.collect_seq(self.0.iter().map(|item| {
                                    (item.extension.is_some() || item.id.is_some())
                                        .then_some(Companion { id: &item.id, extension: &item.extension })
                                }))
                            }
                        }

                        // The value of each item, written from the items themselves.
                        struct Values<'a>(&'a [#name]);

                        impl serde::Serialize for Values<'_> {
                            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                                #value_shim
                                serializer.collect_seq(self.0.iter().map(|item| #item_value))
                            }
                        }

                        if values.iter().any(|item| item.extension.is_some() || item.id.is_some()) {
                            serializer.serialize_entry(&ElementKey(field_name), &Companions(values))?;
                        }

                        if values.iter().any(|item| !item.value.#function_to_check_empty) {
                            serializer.serialize_entry(field_name, &Values(values))?;
                        }

                        Ok(())
                    }
                }
            };

            serialize.into()
        }
        _ => panic!("FHIR primitives must be structs with a single value field."),
    }
}

pub fn complex_serialization(
    input: DeriveInput,
    deserialize_complex_type: DeserializeComplexType,
) -> TokenStream {
    let name = input.ident;
    let resource_type =
        get_attribute_value(&input.attrs, "fhir_resource_type").unwrap_or(name.to_string());

    match input.data {
        Data::Struct(data) => {
            let field_information = data.fields.iter().map(process_field).collect::<Vec<_>>();
            let map_serializer = format_ident!("___serializer");

            let serialize_resourcetype =
                if deserialize_complex_type == DeserializeComplexType::Resource {
                    quote! {
                        #map_serializer.serialize_entry("resourceType", #resource_type)?;
                    }
                } else {
                    quote! {}
                };

            let instantiation_serialize = field_information.iter().map(|field| {
                let field_ident = &field.ident;
                let field_name = &field.field_name;
                let field_type = &field.field_type;
                let field_type_turbofish = type_as_turbofish_tokens(field_type);

                let serialize_field = match field.type_info {
                    TypeInformation::Primitive => {
                        if field.is_vector {
                            quote!{
                                #field_type_turbofish::serialize_as_vector(#field_name, #field_ident.as_slice(), &mut #map_serializer)?;
                            }
                        } else {
                            quote!{
                                #field_ident.serialize_as_field(#field_name, &mut #map_serializer)?;
                            }
                        }
                    }
                    TypeInformation::Complex => {
                        quote! {
                            #map_serializer.serialize_entry(#field_name, #field_ident)?;
                        }
                    }
                    TypeInformation::TypeChoice(_) => {
                        quote! {
                            #field_ident.serialize_as_field(#field_name, &mut #map_serializer)?;
                        }
                    }
                };

                if field.is_optional {
                    quote! {
                        if let Some(#field_ident) = &self.#field_ident {
                            #serialize_field
                        }
                    }
                } else {
                    quote! {
                        let #field_ident = &self.#field_ident;
                        #serialize_field
                    }
                }
            });

            let serialize = quote! {
                impl serde::Serialize for #name {
                    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                    where
                        S: serde::Serializer,
                    {
                        use serde::ser::SerializeMap;
                        let mut #map_serializer = serializer.serialize_map(None)?;
                        #serialize_resourcetype
                        #(#instantiation_serialize)*
                        #map_serializer.end()
                    }
                }
            };

            // if name.to_string() == "ClientApplication" {
            //     println!("{}", serialize.to_string());
            // }

            serialize.into()
        }
        _ => panic!("Complex types must be structs."),
    }
}

pub fn valueset_serialization(input: DeriveInput) -> TokenStream {
    let name = input.ident;
    match input.data {
        Data::Enum(_data) => {
            // let serialize_field_variants = data.variants.iter().map(|v| {
            //     let variant_name = &v.ident;
            // });

            let serialize = quote! {
                impl serde::Serialize for #name {
                    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                    where
                        S: serde::Serializer,
                    {
                        let s: Option<String> = self.into();
                        s.serialize(serializer)
                    }
                }

                impl #name {
                    pub fn serialize_as_field<M: serde::ser::SerializeMap>(&self, field_name: &str, serializer: &mut M) -> Result<(), M::Error> {
                        let s: Option<String> = self.into();
                        let element = self.element();

                        if let Some(value) = s {
                            serializer.serialize_entry(field_name, &value)?;
                        }

                        if let Some(element) = element {
                            let element_key = format!("_{}", field_name);
                            serializer.serialize_entry(&element_key, element)?;
                        }

                        Ok(())
                    }

                    pub fn serialize_as_vector<M: serde::ser::SerializeMap>(field_name: &str, values: &[Self], serializer: &mut M) -> Result<(), M::Error> {
                        let value_array: Vec<Option<String>> = values.iter().map(|v| v.into()).collect();
                        let element_array: Vec<Option<_>> = values.iter().map(|v| v.element()).collect();

                        if value_array.iter().any(|v| v.is_some()) {
                            serializer.serialize_entry(field_name, &value_array)?;
                        }

                        if element_array.iter().any(|e| e.is_some()) {
                            let element_key = format!("_{}", field_name);
                            let element_array: Vec<Option<_>> = values.iter().map(|v| v.element()).collect();
                            serializer.serialize_entry(&element_key, &element_array)?;
                        }

                        Ok(())
                    }
                }
            };

            serialize.into()
        }
        _ => panic!("ValueSets must be enums."),
    }
}

pub fn typechoice_serialization(input: DeriveInput) -> TokenStream {
    let name = input.ident;
    match input.data {
        Data::Enum(data) => {
            let typechoice_name =
                get_attribute_value(&input.attrs, "type_choice_field_name").unwrap();

            let serialize_field_variants = data.variants.iter().map(|v| {
                let variant_name = &v.ident;
                let variant_name_str = variant_name.to_string();
                let is_primitive = is_attribute_present(&v.attrs, "primitive");
                let variant_name_str = typechoice_name.clone() + &variant_name_str;

                // A release's own values are a type choice themselves, which
                // writes its own key.
                if is_attribute_present(&v.attrs, "fhir_release") {
                    quote! {
                        #name::#variant_name(value) => value.serialize_as_field(field_name, serializer)?,
                    }
                } else if is_primitive {
                    quote! {
                        #name::#variant_name(value) => value.serialize_as_field(#variant_name_str, serializer)?,
                    }
                } else {
                    quote!{
                        #name::#variant_name(value) => serializer.serialize_entry(#variant_name_str, value)?,
                    }
                }
            });

            let variants_serialize = data.variants.iter().map(|v| {
                let variant_name = &v.ident;
                quote! {
                    Self::#variant_name(value) => value.serialize(serializer),
                }
            });

            let serialize = quote! {
                impl serde::Serialize for #name {
                    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                        where
                            S: serde::Serializer,
                        {
                        match self {
                            #(#variants_serialize)*
                        }
                    }
                }

                impl #name {
                    pub fn serialize_as_field<M: serde::ser::SerializeMap>(&self, field_name: &str, serializer: &mut M) -> Result<(), M::Error> {
                        match self {
                            #(#serialize_field_variants)*
                        }
                        Ok(())
                    }
                }
            };

            serialize.into()
        }
        _ => panic!("Typechoice must be enums."),
    }
}

pub fn enum_variant_serialization(input: DeriveInput) -> TokenStream {
    let name = input.ident;
    match input.data {
        Data::Enum(data) => {
            let serialize_field_variants = data.variants.iter().map(|v| {
                let variant_name = &v.ident;
                quote! {
                    #name::#variant_name(v) => v.serialize(serializer),
                }
            });

            let serialize = quote! {
                impl serde::Serialize for #name {
                    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                    where
                        S: serde::Serializer,
                    {
                        match self {
                            #(#serialize_field_variants)*
                        }
                    }
                }
            };

            serialize.into()
        }
        _ => panic!("Enum variants must be enums."),
    }
}
