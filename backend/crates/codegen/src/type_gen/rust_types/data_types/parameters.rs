//! The values of the open type, `Extension.value[x]`'s, and `Parameters` of
//! any release, whose values are of it: generated from the definitions, so no
//! list of value types or of releases is kept by hand.
//!
//! The shared module gets, for each shared value type, `ParameterValue` and
//! its arms in `FHIRRelease::parse_value` and
//! `ExtensionValueTypeChoice::assign_to`; the any-release `Parameters` and
//! `ParametersParameter`; and what picks a release. A release's module gets
//! the same for each value type it defines its own way, and the conversions
//! between its `Parameters` and the any-release one.

use std::collections::BTreeSet;

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use super::{
    Context, EXTENSION_VALUE, GenerationTarget, field_ident, get_struct_key_value,
    rust_resource_ident,
    shared::{self, Shared},
    shared_module,
};
use crate::definitions::{ElementDefinition, StructureDefinition};
use crate::utilities::{
    conditionals,
    conversion::{RustType, fhir_type_to_rust_type},
    extract, generate, load,
};

const PARAMETERS: &str = "Parameters";
const PARAMETER: &str = "Parameters.parameter";

/// A parameter's value. In the shared module it is of the open type.
pub(super) const PARAMETER_VALUE: &str = "Parameters.parameter.value[x]";

/// What an element of `Parameters` is, which decides how it converts between
/// a release's and the any-release one.
enum Kind {
    /// The value: a release's choice, or the open type.
    Value,
    /// A resource: a release's, or one of any release.
    Resource,
    /// Parameters: `Parameters.parameter`, and a parameter's parts.
    Parameters,
    /// Anything else, which is the same type in both.
    Moved,
}

fn kind(element: &ElementDefinition) -> Kind {
    if conditionals::is_typechoice(element) {
        Kind::Value
    } else if element.content_reference.is_some() || element.path.as_deref() == Some(PARAMETER) {
        Kind::Parameters
    } else if extract::field_types(element) == ["Resource"] {
        Kind::Resource
    } else {
        Kind::Moved
    }
}

/// The elements directly under `parent`, in the definition's order.
fn children<'a>(
    sd: &'a StructureDefinition,
    parent: &'a str,
) -> impl Iterator<Item = &'a ElementDefinition> {
    sd.snapshot
        .iter()
        .flat_map(|snapshot| &snapshot.element)
        .filter(move |element| {
            element
                .path
                .as_deref()
                .and_then(|path| path.strip_prefix(parent))
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|name| !name.contains('.'))
        })
}

fn definition<'a>(
    definitions: &'a [StructureDefinition],
    level: Option<&'static str>,
    id: &str,
) -> Option<&'a StructureDefinition> {
    load::at_level(definitions, level)
        .into_iter()
        .find(|sd| sd.id.as_deref() == Some(id))
}

/// `Extension.value[x]`, which the types of a value are read from.
fn extension_value<'a>(
    definitions: &'a [StructureDefinition],
    level: Option<&'static str>,
    shared: &Shared,
) -> Option<&'a ElementDefinition> {
    load::at_level(definitions, level)
        .into_iter()
        .filter(|sd| sd.id.as_deref() == Some("Extension") && shared.has(sd))
        .find_map(|sd| {
            sd.snapshot
                .as_ref()?
                .element
                .iter()
                .find(|element| element.path.as_deref() == Some(EXTENSION_VALUE))
        })
}

/// `ParameterValue` for the type of `fhir_type`, held in the open type as
/// `held`: the shared variant, or a release's.
fn parameter_value(
    element: &ElementDefinition,
    fhir_type: &str,
    held: impl Fn(TokenStream) -> TokenStream,
    ctx: Context,
) -> TokenStream {
    let rust_type = fhir_type_to_rust_type(element, fhir_type, ctx.inlined_terminology);
    let type_ = &rust_type.tokens;
    let module = shared_module();
    let open = quote! { #module::types::ExtensionValueTypeChoice };
    let (into, from) = if rust_type.boxed {
        (quote! { Box::new(self) }, quote! { *value })
    } else {
        (quote! { self }, quote! { value })
    };
    let pattern = held(quote! { value });
    let value = held(into);

    quote! {
        impl crate::ParameterValue for #type_ {
            #[inline]
            fn from_value(value: #open) -> Option<Self> {
                match value {
                    #pattern => Some(#from),
                    _ => None,
                }
            }

            #[inline]
            fn into_value(self) -> #open {
                #value
            }
        }
    }
}

/// What the shared module's `types.rs` adds: `ParameterValue` for each shared
/// value type, and the any-release `Parameters`. What a release's `types.rs`
/// adds: `ParameterValue` for each value type it defines its own way.
pub(super) fn values(
    definitions: &[StructureDefinition],
    level: Option<&'static str>,
    ctx: Context,
) -> TokenStream {
    let module = shared_module();
    let open = quote! { #module::types::ExtensionValueTypeChoice };

    match ctx.target {
        GenerationTarget::SharedAcrossReleases(shared) => {
            let values = extension_value(definitions, level, shared).map(|element| {
                let impls = shared.shared_extension_values().map(|fhir_type| {
                    let variant = rust_resource_ident(fhir_type);
                    let open = &open;
                    parameter_value(
                        element,
                        fhir_type,
                        |value| quote! { #open::#variant(#value) },
                        ctx,
                    )
                });
                quote! { #(#impls)* }
            });
            let open_values = extension_value(definitions, level, shared)
                .map(|element| shared_open_values(shared, element, ctx));
            let parameters =
                definition(definitions, level, PARAMETERS).map(|sd| any_release(sd, shared, ctx));

            quote! { #values #open_values #parameters }
        }
        GenerationTarget::OwnToRelease(shared) => {
            let own = shared.release_extension_values(ctx.release);
            let Some(element) = extension_value(definitions, level, shared).filter(|_| {
                shared
                    .generated_extension_values()
                    .any(|release| release == ctx.release)
            }) else {
                return quote! {};
            };
            let release = format_ident!("{}", shared::release_variant(ctx.release));
            let impls = own.iter().map(|fhir_type| {
                let variant = rust_resource_ident(fhir_type);
                let open = &open;
                let release = &release;
                parameter_value(
                    element,
                    fhir_type,
                    |value| quote! { #open::#release(ExtensionValue::#variant(#value)) },
                    ctx,
                )
            });
            let open_values = release_open_values(&own, element, ctx);

            quote! { #(#impls)* #open_values }
        }
        GenerationTarget::WholeModel => quote! {},
    }
}

/// The Rust type of `fhir_type`, and how a value of it is held in a variant.
fn held(element: &ElementDefinition, fhir_type: &str, ctx: Context) -> (TokenStream, TokenStream) {
    let rust_type = fhir_type_to_rust_type(element, fhir_type, ctx.inlined_terminology);
    let held = if rust_type.boxed {
        quote! { Box::new(value) }
    } else {
        quote! { value }
    };
    (rust_type.tokens, held)
}

/// `FHIRRelease::parse_value`, which reads a value of the open type by its
/// FHIR type's name, and `ExtensionValueTypeChoice::assign_to`, which copies
/// one into a value reached by reflection: the shared types' arms, then each
/// release's own, in its module.
fn shared_open_values(shared: &Shared, element: &ElementDefinition, ctx: Context) -> TokenStream {
    let module = shared_module();
    let (parse, assign): (Vec<_>, Vec<_>) = shared
        .shared_extension_values()
        .map(|fhir_type| {
            let variant = rust_resource_ident(fhir_type);
            let (type_, held) = held(element, fhir_type, ctx);
            (
                quote! {
                    #fhir_type => Some(serde_json::from_str::<#type_>(json).map(|value| {
                        ExtensionValueTypeChoice::#variant(#held)
                    }))
                },
                quote! {
                    ExtensionValueTypeChoice::#variant(value) => slot
                        .downcast_mut::<#type_>()
                        .map(|slot| slot.clone_from(value))
                        .is_some()
                },
            )
        })
        .unzip();
    let owners: Vec<_> = shared.generated_extension_values().collect();
    let variants: Vec<_> = owners
        .iter()
        .map(|release| format_ident!("{}", shared::release_variant(release)))
        .collect();
    let modules: Vec<_> = owners
        .iter()
        .map(|release| format_ident!("{release}"))
        .collect();
    let without: Vec<_> = shared
        .releases
        .iter()
        .filter(|release| !owners.contains(&release.as_str()))
        .map(|release| format_ident!("{}", shared::release_variant(release)))
        .collect();
    let without =
        (!without.is_empty()).then(|| quote! { #(#module::FHIRRelease::#without)|* => None, });

    quote! {
        impl #module::FHIRRelease {
            /// The value `json` holds, read as this release's type named
            /// `type_name` (`dateTime`, `HumanName`, `Dosage`), as a value of
            /// the open type. `None` if `type_name` is not a type `value[x]`
            /// allows in this release that the model has.
            ///
            /// # Errors
            ///
            /// Why `json` is not a value of the type.
            // Generated: an arm for each type a value can be.
            #[allow(clippy::too_many_lines)]
            #[must_use]
            pub fn parse_value(
                self,
                type_name: &str,
                json: &str,
            ) -> Option<Result<ExtensionValueTypeChoice, serde_json::Error>> {
                let _release = self.enter();
                match type_name {
                    #(#parse,)*
                    _ => match self {
                        #(#module::FHIRRelease::#variants => {
                            crate::#modules::generated::types::ExtensionValue::parse(type_name, json)
                                .map(|value| value.map(ExtensionValueTypeChoice::#variants))
                        })*
                        #without
                    },
                }
            }
        }

        impl ExtensionValueTypeChoice {
            /// Copies this value into `slot`, a value of its type reached by
            /// reflection. Whether `slot` is of its type.
            // Generated: an arm for each type a value can be.
            #[allow(clippy::too_many_lines)]
            pub fn assign_to(&self, slot: &mut dyn std::any::Any) -> bool {
                match self {
                    #(#assign,)*
                    #(ExtensionValueTypeChoice::#variants(value) => value.assign_to(slot),)*
                }
            }
        }
    }
}

/// A release's `ExtensionValue::parse` and `assign_to`: the arms of
/// `FHIRRelease::parse_value` and `ExtensionValueTypeChoice::assign_to` for the
/// value types it defines its own way.
fn release_open_values(own: &[&str], element: &ElementDefinition, ctx: Context) -> TokenStream {
    let (parse, assign): (Vec<_>, Vec<_>) = own
        .iter()
        .map(|fhir_type| {
            let variant = rust_resource_ident(fhir_type);
            let (type_, held) = held(element, fhir_type, ctx);
            (
                quote! {
                    #fhir_type => Some(serde_json::from_str::<#type_>(json).map(|value| {
                        ExtensionValue::#variant(#held)
                    }))
                },
                quote! {
                    ExtensionValue::#variant(value) => slot
                        .downcast_mut::<#type_>()
                        .map(|slot| slot.clone_from(value))
                        .is_some()
                },
            )
        })
        .unzip();

    quote! {
        impl ExtensionValue {
            /// The value `json` holds, read as this release's own type named
            /// `type_name`. `None` if the release defines no type of its own
            /// by that name. The caller enters the release.
            ///
            /// # Errors
            ///
            /// Why `json` is not a value of the type.
            // Generated: an arm for each type of the release's own.
            #[allow(clippy::too_many_lines)]
            #[must_use]
            pub fn parse(type_name: &str, json: &str) -> Option<Result<Self, serde_json::Error>> {
                match type_name {
                    #(#parse,)*
                    _ => None,
                }
            }

            /// Copies this value into `slot`, a value of its type reached by
            /// reflection. Whether `slot` is of its type.
            // Generated: an arm for each type of the release's own.
            #[allow(clippy::too_many_lines)]
            pub fn assign_to(&self, slot: &mut dyn std::any::Any) -> bool {
                match self {
                    #(#assign,)*
                }
            }
        }
    }
}

/// The any-release `Parameters` and `ParametersParameter`, from the oldest
/// release's definition: a value is of the open type, a resource of any
/// release. Then what reads a release's `Parameters` resource as them, and
/// writes them as one.
fn any_release(sd: &StructureDefinition, shared: &Shared, ctx: Context) -> TokenStream {
    let field = |element: &ElementDefinition| {
        let rust_type = match kind(element) {
            Kind::Value => RustType::of_model("ExtensionValueTypeChoice", false),
            Kind::Resource => RustType {
                tokens: quote! { crate::Resource },
                boxed: true,
                names: None,
            },
            Kind::Parameters => RustType::of_model("ParametersParameter", false),
            Kind::Moved => fhir_type_to_rust_type(
                element,
                extract::field_types(element)[0],
                ctx.inlined_terminology,
            ),
        };
        get_struct_key_value(element, rust_type, ctx).code
    };
    let parameters = children(sd, PARAMETERS).map(field);
    let parameter = children(sd, PARAMETER).map(field);
    let releases = release_choice(shared);

    quote! {
        /// `Parameters` of any release: what an operation is invoked with and
        /// answers. It has no release of its own: it is read as the release of
        /// whatever reads it.
        #[derive(
            Clone,
            Reflect,
            Debug,
            Default,
            haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
            haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
        )]
        #[fhir_type = "Parameters"]
        #[fhir_serialize_type = "resource"]
        pub struct Parameters {
            #(#parameters),*
        }

        /// A parameter of [`Parameters`]: a value of the open type, a resource
        /// of any release, or parts.
        #[derive(
            Clone,
            Reflect,
            Debug,
            Default,
            haste_fhir_serialization_json::derive::FHIRSerdeSerialize,
            haste_fhir_serialization_json::derive::FHIRSerdeDeserialize
        )]
        #[fhir_type = "BackboneElement"]
        #[fhir_serialize_type = "complex"]
        pub struct ParametersParameter {
            #(#parameter),*
        }

        #releases
    }
}

/// `TryFrom<Resource>` for the any-release `Parameters`, and
/// `FHIRRelease::parameters`: an arm for each release with a model.
fn release_choice(shared: &Shared) -> TokenStream {
    let module = shared_module();
    let (models, unmodeled): (Vec<_>, Vec<_>) = shared
        .releases
        .iter()
        .partition(|release| shared.has_model(release));
    let variants: Vec<_> = models
        .iter()
        .map(|release| format_ident!("{}", shared::release_variant(release)))
        .collect();
    let modules: Vec<_> = models
        .iter()
        .map(|release| format_ident!("{release}"))
        .collect();
    let unmodeled = (!unmodeled.is_empty()).then(|| {
        let variants = unmodeled
            .iter()
            .map(|release| format_ident!("{}", shared::release_variant(release)));
        quote! { #(#module::FHIRRelease::#variants)|* => None, }
    });
    // Every release's resource, named: a wildcard would match a release
    // `Resource` gains without the generator knowing it.
    let any_release = quote! { #(crate::Resource::#variants(_))|* };
    let any_release = if variants.len() == 1 {
        any_release
    } else {
        quote! { (#any_release) }
    };

    quote! {
        impl TryFrom<crate::Resource> for Parameters {
            type Error = crate::Resource;

            /// A release's `Parameters` resource as `Parameters` of any
            /// release, its values and resources moved, not copied. Any other
            /// resource is handed back.
            fn try_from(resource: crate::Resource) -> Result<Self, crate::Resource> {
                match resource {
                    #(crate::Resource::#variants(
                        crate::#modules::generated::resources::Resource::Parameters(parameters),
                    ) => Ok(Parameters::from(parameters)),)*
                    resource @ #any_release => Err(resource),
                }
            }
        }

        impl #module::FHIRRelease {
            /// `parameters` as this release's `Parameters` resource, their
            /// values and resources moved, not copied. `None` if the release
            /// has no model, or a value or resource `parameters` hold is of
            /// another release.
            #[must_use]
            pub fn parameters(self, parameters: Parameters) -> Option<crate::Resource> {
                match self {
                    #(#module::FHIRRelease::#variants => {
                        crate::#modules::generated::resources::Parameters::of_any_release(parameters)
                            .map(|parameters| crate::Resource::#variants(
                                crate::#modules::generated::resources::Resource::Parameters(parameters),
                            ))
                    })*
                    #unmodeled
                }
            }
        }
    }
}

/// What the conversions of a release's `Parameters` name.
struct Names {
    /// The shared module's types, where the any-release ones are.
    any: TokenStream,
    /// The release's variant: `R4`.
    release: Ident,
    /// The release's choice of a parameter's value.
    choice: Ident,
    /// The variants of the other releases with a model.
    others: Vec<Ident>,
}

/// What a release's `resources.rs` adds: its `Parameters`, its parameters and
/// their values to and from the any-release ones.
///
/// # Errors
///
/// When the release's parameter value can be a type an extension's cannot,
/// which the open type has no variant for.
pub(super) fn conversions(
    definitions: &[StructureDefinition],
    level: Option<&'static str>,
    ctx: Context,
) -> Result<TokenStream, String> {
    let GenerationTarget::OwnToRelease(shared) = ctx.target else {
        return Ok(quote! {});
    };
    let Some(sd) = definition(definitions, level, PARAMETERS) else {
        return Ok(quote! {});
    };
    let Some(value) = children(sd, PARAMETER).find(|element| conditionals::is_typechoice(element))
    else {
        return Err(format!("{}: {PARAMETER} has no value", ctx.release));
    };

    let module = shared_module();
    let names = Names {
        any: quote! { #module::types },
        release: format_ident!("{}", shared::release_variant(ctx.release)),
        choice: format_ident!("{}", generate::type_choice_name(sd, value)),
        others: shared
            .releases
            .iter()
            .filter(|other| *other != ctx.release && shared.has_model(other))
            .map(|other| format_ident!("{}", shared::release_variant(other)))
            .collect(),
    };
    let values = value_conversions(&names, shared, ctx.release, &extract::field_types(value))?;
    let structs = struct_conversions(&names, sd, ctx.release);

    Ok(quote! { #values #structs })
}

/// The release's value to the open type, and back: `None` for a value of
/// another release, or of a type the release's parameter cannot be.
fn value_conversions(
    names: &Names,
    shared: &Shared,
    release_name: &str,
    types: &[&str],
) -> Result<TokenStream, String> {
    let Names {
        any,
        release,
        choice,
        ..
    } = names;
    let shared_values: BTreeSet<&str> = shared.shared_extension_values().collect();
    let own = shared.release_extension_values(release_name);
    let has_own = shared
        .generated_extension_values()
        .any(|generated| generated == release_name);

    let to_open = types
        .iter()
        .map(|fhir_type| {
            let variant = rust_resource_ident(fhir_type);
            if shared_values.contains(fhir_type) {
                Ok(quote! { #choice::#variant(value) => Self::#variant(value) })
            } else if has_own && own.contains(fhir_type) {
                Ok(quote! { #choice::#variant(value) => Self::#release(ExtensionValue::#variant(value)) })
            } else {
                Err(format!(
                    "{release_name}: {PARAMETER_VALUE} can be {fhir_type}, which {EXTENSION_VALUE} cannot"
                ))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;

    let shared_arms = shared.shared_extension_values().map(|fhir_type| {
        let variant = rust_resource_ident(fhir_type);
        if types.contains(&fhir_type) {
            quote! { #any::ExtensionValueTypeChoice::#variant(value) => Some(Self::#variant(value)) }
        } else {
            quote! { #any::ExtensionValueTypeChoice::#variant(_) => None }
        }
    });
    let own_arm = has_own.then(|| {
        let arms = own.iter().map(|fhir_type| {
            let variant = rust_resource_ident(fhir_type);
            if types.contains(fhir_type) {
                quote! { ExtensionValue::#variant(value) => Some(Self::#variant(value)) }
            } else {
                quote! { ExtensionValue::#variant(_) => None }
            }
        });
        quote! { #any::ExtensionValueTypeChoice::#release(value) => match value { #(#arms),* } }
    });
    let other_arms = shared
        .generated_extension_values()
        .filter(|generated| *generated != release_name)
        .map(|other| {
            let other = format_ident!("{}", shared::release_variant(other));
            quote! { #any::ExtensionValueTypeChoice::#other(_) => None }
        });
    let from_open = shared_arms.chain(own_arm).chain(other_arms);

    Ok(quote! {
        impl From<#choice> for #any::ExtensionValueTypeChoice {
            #[inline]
            fn from(value: #choice) -> Self {
                match value {
                    #(#to_open),*
                }
            }
        }

        impl #choice {
            /// `value` as this release's, or `None` if it is of another
            /// release or of a type a parameter of this release cannot be.
            #[must_use]
            pub fn of_any_release(value: #any::ExtensionValueTypeChoice) -> Option<Self> {
                match value {
                    #(#from_open),*
                }
            }
        }
    })
}

/// A field of the release's `from` as the any-release one's.
fn field_to_any(names: &Names, element: &ElementDefinition, from: &TokenStream) -> TokenStream {
    let release = &names.release;
    let field = field_ident(&extract::field_name(&extract::path(element)));
    let value = quote! { #from.#field };
    let converted = match (kind(element), extract::cardinality(element).0 == 0) {
        (Kind::Moved, _) => value,
        (Kind::Value, true) => quote! { #value.map(Into::into) },
        (Kind::Value, false) => quote! { #value.into() },
        (Kind::Resource, true) => {
            quote! { #value.map(|resource| Box::new(crate::Resource::#release(*resource))) }
        }
        (Kind::Resource, false) => quote! { Box::new(crate::Resource::#release(*#value)) },
        (Kind::Parameters, true) => {
            quote! { #value.map(|parameters| parameters.into_iter().map(Into::into).collect()) }
        }
        (Kind::Parameters, false) => quote! { #value.into_iter().map(Into::into).collect() },
    };
    quote! { #field: #converted }
}

/// A resource of any release, boxed in `value`, as this release's: in
/// `of_any_release`, which answers `None` for one of another release.
fn resource_of_any(names: &Names, value: &TokenStream, optional: bool) -> TokenStream {
    let Names {
        release, others, ..
    } = names;
    let unwrap = if others.is_empty() {
        quote! {{
            let crate::Resource::#release(resource) = *resource;
            resource
        }}
    } else {
        quote! {
            match *resource {
                crate::Resource::#release(resource) => resource,
                #(crate::Resource::#others(_))|* => return None,
            }
        }
    };

    match (optional, others.is_empty()) {
        (true, true) => quote! { #value.map(|resource| Box::new(#unwrap)) },
        (true, false) => quote! {
            match #value {
                Some(resource) => Some(Box::new(#unwrap)),
                None => None,
            }
        },
        (false, _) => quote! {{
            let resource = #value;
            Box::new(#unwrap)
        }},
    }
}

/// A field of the any-release `from` as the release's, in `of_any_release`.
fn field_of_any(names: &Names, element: &ElementDefinition, from: &TokenStream) -> TokenStream {
    let choice = &names.choice;
    let field = field_ident(&extract::field_name(&extract::path(element)));
    let value = quote! { #from.#field };
    let converted = match (kind(element), extract::cardinality(element).0 == 0) {
        (Kind::Moved, _) => value,
        (Kind::Value, true) => quote! {
            match #value {
                Some(value) => Some(#choice::of_any_release(value)?),
                None => None,
            }
        },
        (Kind::Value, false) => quote! { #choice::of_any_release(#value)? },
        (Kind::Resource, optional) => resource_of_any(names, &value, optional),
        (Kind::Parameters, true) => quote! {
            match #value {
                Some(parameters) => Some(
                    parameters
                        .into_iter()
                        .map(ParametersParameter::of_any_release)
                        .collect::<Option<Vec<_>>>()?,
                ),
                None => None,
            }
        },
        (Kind::Parameters, false) => quote! {
            #value
                .into_iter()
                .map(ParametersParameter::of_any_release)
                .collect::<Option<Vec<_>>>()?
        },
    };
    quote! { #field: #converted }
}

/// The release's `Parameters` and `ParametersParameter` to the any-release
/// ones, and back.
fn struct_conversions(names: &Names, sd: &StructureDefinition, release_name: &str) -> TokenStream {
    let any = &names.any;
    let whole = quote! { parameters };
    let part = quote! { parameter };
    let whole_to_any = children(sd, PARAMETERS).map(|element| field_to_any(names, element, &whole));
    let part_to_any = children(sd, PARAMETER).map(|element| field_to_any(names, element, &part));
    let whole_of_any = children(sd, PARAMETERS).map(|element| field_of_any(names, element, &whole));
    let part_of_any = children(sd, PARAMETER).map(|element| field_of_any(names, element, &part));
    let whole_doc =
        format!(" {release_name}'s `Parameters`, its values and resources moved, not copied.");
    let part_doc =
        format!(" {release_name}'s parameter, its values and resources moved, not copied.");

    quote! {
        impl From<Parameters> for #any::Parameters {
            #[doc = #whole_doc]
            fn from(parameters: Parameters) -> Self {
                #any::Parameters {
                    #(#whole_to_any),*
                }
            }
        }

        impl From<ParametersParameter> for #any::ParametersParameter {
            #[doc = #part_doc]
            fn from(parameter: ParametersParameter) -> Self {
                #any::ParametersParameter {
                    #(#part_to_any),*
                }
            }
        }

        impl Parameters {
            /// `parameters` as this release's, their values and resources
            /// moved, not copied. `None` if a value or resource they hold is
            /// of another release.
            #[must_use]
            pub fn of_any_release(parameters: #any::Parameters) -> Option<Self> {
                Some(Parameters {
                    #(#whole_of_any),*
                })
            }
        }

        impl ParametersParameter {
            /// `parameter` as this release's, its values and resources moved,
            /// not copied. `None` if a value or resource it holds is of
            /// another release.
            #[must_use]
            pub fn of_any_release(parameter: #any::ParametersParameter) -> Option<Self> {
                Some(ParametersParameter {
                    #(#part_of_any),*
                })
            }
        }
    }
}
