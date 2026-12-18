use crate::Resource;
use crate::r4::generated::resources as r4;
#[cfg(feature = "r5")]
use crate::r5::generated::resources as r5;
use crate::shared::generated::{
    terminology::{BoundCode, SearchParamType},
    types::{FHIRCode, FHIRMarkdown, FHIRString, FHIRUri},
};

/// What a search engine reads of a `SearchParameter`, of any release: enough
/// to index a resource by it, search by it and describe it.
///
/// Built once when a parameter is loaded, so a search reads plain fields and
/// never asks which release the parameter is of.
#[derive(Clone, Debug)]
pub struct SearchParameterView {
    pub id: Option<String>,
    pub url: Box<FHIRUri>,
    pub name: Box<FHIRString>,
    pub code: Box<FHIRCode>,
    pub description: Box<FHIRMarkdown>,
    /// The resource types it applies to, by name. `Resource` and
    /// `DomainResource` are among them, which name every type.
    pub base: Vec<&'static str>,
    pub type_: BoundCode<SearchParamType>,
    pub expression: Option<Box<FHIRString>>,
    /// The resource types a reference parameter can point at, by name. Empty
    /// when it declares none.
    pub target: Vec<&'static str>,
}

impl SearchParameterView {
    /// The search parameters `resource` holds: itself, or each one among the
    /// entries of a `Bundle`. Any other resource holds none.
    #[must_use]
    pub fn all_in(resource: Resource) -> Vec<SearchParameterView> {
        match resource {
            Resource::R4(r4::Resource::SearchParameter(parameter)) => vec![parameter.into()],
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::SearchParameter(parameter)) => vec![parameter.into()],
            Resource::R4(r4::Resource::Bundle(bundle)) => bundle
                .entry
                .unwrap_or_default()
                .into_iter()
                .filter_map(|entry| match *entry.resource? {
                    r4::Resource::SearchParameter(parameter) => Some(parameter.into()),
                    _ => None,
                })
                .collect(),
            #[cfg(feature = "r5")]
            Resource::R5(r5::Resource::Bundle(bundle)) => bundle
                .entry
                .unwrap_or_default()
                .into_iter()
                .filter_map(|entry| match *entry.resource? {
                    r5::Resource::SearchParameter(parameter) => Some(parameter.into()),
                    _ => None,
                })
                .collect(),
            Resource::R4(_) => Vec::new(),
            #[cfg(feature = "r5")]
            Resource::R5(_) => Vec::new(),
        }
    }
}

/// The views of a release's `SearchParameter`, written once: each release names the elements
/// alike.
macro_rules! search_parameter_views {
    ($R:ident, $r:ident) => {
        const _: () = {
            impl From<$r::SearchParameter> for SearchParameterView {
                fn from(parameter: $r::SearchParameter) -> Self {
                    SearchParameterView {
                        id: parameter.id,
                        url: parameter.url,
                        name: parameter.name,
                        code: parameter.code,
                        description: parameter.description,
                        base: parameter
                            .base
                            .iter()
                            .filter_map(BoundCode::as_str)
                            .collect(),
                        type_: parameter.type_,
                        expression: parameter.expression,
                        target: parameter
                            .target
                            .iter()
                            .flatten()
                            .filter_map(BoundCode::as_str)
                            .collect(),
                    }
                }
            }
        };
    };
}

search_parameter_views!(R4, r4);
#[cfg(feature = "r5")]
search_parameter_views!(R5, r5);
