use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
    utilities::is_search_match,
};
use haste_fhir_client::{
    request::{FHIRRequest, FHIRResponse, SearchRequest, SearchResponse},
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::{
    resources::Bundle,
    types::{Coding, FHIRUri, Meta, Narrative},
};
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_reflect::MetaValue;
use std::sync::Arc;

/// Element Filtering (should occur after access control checks).
pub struct ElementFiltering;

fn find_element_summary_parameter(parameters: &ParsedParameters) -> Option<Vec<&ParsedParameter>> {
    let matched: Vec<&ParsedParameter> = parameters
        .parameters()
        .iter()
        .filter(|p| match p {
            ParsedParameter::Result(result_param) => {
                matches!(result_param.name.as_str(), "_elements" | "_summary")
            }
            ParsedParameter::Resource(_) => false,
        })
        .collect();

    if matched.is_empty() {
        None
    } else {
        Some(matched)
    }
}

pub fn get_summary_element_parameter(request: &FHIRRequest) -> Option<Vec<&ParsedParameter>> {
    match request {
        FHIRRequest::Search(search_request) => match search_request {
            SearchRequest::System(system_search_request) => {
                find_element_summary_parameter(&system_search_request.parameters)
            }
            SearchRequest::Type(type_search_request) => {
                find_element_summary_parameter(&type_search_request.parameters)
            }
        },
        _ => None,
    }
}

/// `_elements` is a comma-separated list of top-level element names and may be repeated.
/// See the following for more information <https://hl7.org/fhir/R4/search.html#elements>.
fn requested_elements(parameters: &[&ParsedParameter]) -> Vec<String> {
    parameters
        .iter()
        .filter_map(|p| match p {
            ParsedParameter::Result(param) if param.name == "_elements" => Some(param),
            _ => None,
        })
        .flat_map(|param| param.value.iter().cloned())
        .collect()
}

/// See <https://hl7.org/fhir/R4/search.html#summary>. `Data` is a denylist
/// (everything except `text`), so it is applied separately from `kept_fields`.
enum SummaryMode {
    True,
    Text,
    Data,
    Count,
    False,
}

impl From<&str> for SummaryMode {
    fn from(value: &str) -> Self {
        match value {
            "true" => SummaryMode::True,
            "text" => SummaryMode::Text,
            "data" => SummaryMode::Data,
            "count" => SummaryMode::Count,
            _ => SummaryMode::False,
        }
    }
}

/// What the caller asked to keep of each match. Owned, since it is decided
/// from the request and applied to the response once the request is gone.
enum Subsetting {
    Elements(Vec<String>),
    Summary(SummaryMode),
}

/// `_elements` takes precedence over `_summary` when both are present; the
/// spec doesn't define combined semantics for using both at once.
fn subsetting(parameters: &[&ParsedParameter]) -> Option<Subsetting> {
    let elements = requested_elements(parameters);

    if !elements.is_empty() {
        return Some(Subsetting::Elements(elements));
    }

    parameters.iter().find_map(|p| match p {
        ParsedParameter::Result(param) if param.name == "_summary" => param
            .value
            .first()
            .map(|value| Subsetting::Summary(SummaryMode::from(value.as_str()))),
        _ => None,
    })
}

/// The top-level elements each match is cut down to, or `None` when matches
/// pass through whole.
fn kept_fields(subsetting: &Subsetting) -> Option<Vec<&str>> {
    match subsetting {
        Subsetting::Elements(fields) => Some(fields.iter().map(String::as_str).collect()),
        // Do not have access yet to fields outside of minimum required yet.
        // Will need to mark fields in generated structs with #[summary] or something else.
        Subsetting::Summary(SummaryMode::True) => Some(Vec::new()),
        Subsetting::Summary(SummaryMode::Text) => Some(vec!["text"]),
        // Count is handled at the bundle level (no entries at all) and Data
        // drops `text` instead of keeping fields.
        Subsetting::Summary(SummaryMode::Data | SummaryMode::Count | SummaryMode::False) => None,
    }
}

/// Whether the response to `request` keeps the top-level `element` of each
/// match once `_elements` and `_summary` are applied. True for a request
/// without them.
#[must_use]
pub fn keeps_element(request: &FHIRRequest, element: &str) -> bool {
    let Some(subsetting) =
        get_summary_element_parameter(request).and_then(|parameters| subsetting(&parameters))
    else {
        return true;
    };
    if matches!(subsetting, Subsetting::Summary(SummaryMode::Count)) {
        return false;
    }
    kept_fields(&subsetting).is_none_or(|fields| fields.contains(&element))
}

const SUBSETTED_SYSTEM: &str = "http://terminology.hl7.org/CodeSystem/v3-ObservationValue";
const SUBSETTED_CODE: &str = "SUBSETTED";

/// Marks a resource as partial with `meta.tag` `SUBSETTED`.
fn tag_subsetted(resource: &mut r4::Resource) {
    let Some(meta) = resource.get_field_mut("meta") else {
        return;
    };
    let meta: &mut dyn std::any::Any = meta;
    let Some(meta) = meta.downcast_mut::<Option<Box<Meta>>>() else {
        return;
    };

    let tags = meta.get_or_insert_default().tag.get_or_insert_default();
    tags.push(Coding {
        system: Some(Box::new(FHIRUri::from(SUBSETTED_SYSTEM.to_string()))),
        code: Some(Box::new(SUBSETTED_CODE.to_string().into())),
        ..Default::default()
    });
}

/// `_summary=data`: everything except `text`. Resources without one (Bundle,
/// Binary, Parameters) pass through.
fn omit_text(mut resource: r4::Resource) -> r4::Resource {
    if let Some(text) = resource.get_field_mut("text") {
        let text: &mut dyn std::any::Any = text;
        if let Some(text) = text.downcast_mut::<Option<Box<Narrative>>>() {
            *text = None;
        }
    }
    resource
}

fn filter_bundle(
    mut bundle: Bundle,
    subsetting: &Subsetting,
) -> Result<Bundle, OperationOutcomeError> {
    if matches!(subsetting, Subsetting::Summary(SummaryMode::Count)) {
        bundle.entry = None;
        return Ok(bundle);
    }

    let drop_text = matches!(subsetting, Subsetting::Summary(SummaryMode::Data));
    let fields = kept_fields(subsetting);
    if fields.is_none() && !drop_text {
        return Ok(bundle);
    }
    let Some(entries) = bundle.entry.take() else {
        return Ok(bundle);
    };

    let filtered_entries = entries
        .into_iter()
        .map(|mut entry| {
            if is_search_match(&entry)
                && let Some(resource) = entry.resource.take()
            {
                let mut filtered = match &fields {
                    Some(fields) => resource.filter(fields).map_err(|e| {
                        OperationOutcomeError::error(IssueType::invalid(), e.to_string())
                    })?,
                    None => omit_text(*resource),
                };
                tag_subsetted(&mut filtered);
                entry.resource = Some(Box::new(filtered));
            }
            Ok(entry)
        })
        .collect::<Result<Vec<_>, OperationOutcomeError>>()?;

    bundle.entry = Some(filtered_entries);
    Ok(bundle)
}

fn filter_response(
    response: FHIRResponse,
    subsetting: &Subsetting,
) -> Result<FHIRResponse, OperationOutcomeError> {
    match response {
        FHIRResponse::Search(SearchResponse::Type(mut type_response)) => {
            type_response.bundle = filter_bundle(type_response.bundle, subsetting)?;
            Ok(FHIRResponse::Search(SearchResponse::Type(type_response)))
        }
        FHIRResponse::Search(SearchResponse::System(mut system_response)) => {
            system_response.bundle = filter_bundle(system_response.bundle, subsetting)?;
            Ok(FHIRResponse::Search(SearchResponse::System(
                system_response,
            )))
        }
        other => Ok(other),
    }
}

impl<B: Backend> Middleware<B> for ElementFiltering {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        // Decided before the request moves on: the response alone does not
        // say what was asked for.
        let Some(subsetting) =
            get_summary_element_parameter(&request).and_then(|parameters| subsetting(&parameters))
        else {
            return next.run(state, ctx, request);
        };

        Box::pin(async move {
            let response = next.run(state, ctx, request).await?;
            filter_response(response, &subsetting)
        })
    }
}
