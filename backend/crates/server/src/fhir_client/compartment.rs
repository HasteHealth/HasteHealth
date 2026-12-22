use crate::fhir_client::ServerCTX;
use haste_fhir_client::{
    FHIRClient,
    request::{
        CompartmentRequest, FHIRRequest, FHIRResponse, FHIRSearchTypeResponse, SearchRequest,
        SearchResponse,
    },
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{
    AnyResourceType, Bundle, FHIRRelease, PerRelease, Resource,
    terminology::{BundleType, IssueType},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{indexing_conversion, memory::system_parameters};
use haste_fhirpath::FPEngine;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

static FP_ENGINE: LazyLock<FPEngine> = LazyLock::new(FPEngine::new);

static PATIENT_COMPARTMENT_EXPRESSIONS: PerRelease<HashMap<AnyResourceType, Vec<String>>> =
    PerRelease::new();

/// The Patient compartment's membership as FHIRPath: for each member type of
/// `release`, the expression of each parameter that places it there, so a
/// resource can be placed without the index.
fn patient_expressions(release: FHIRRelease) -> &'static HashMap<AnyResourceType, Vec<String>> {
    PATIENT_COMPARTMENT_EXPRESSIONS.get_or_init(release, || {
        let parameters = system_parameters(release).all_parameters();
        let expressions: HashMap<(&str, &str), &str> = parameters
            .iter()
            .flat_map(|parameter| {
                let parameter = &parameter.search_parameter;
                let code = parameter.code.value.as_deref();
                let expression = parameter
                    .expression
                    .as_ref()
                    .and_then(|e| e.value.as_deref());
                parameter
                    .base
                    .iter()
                    .filter_map(move |base| Some(((*base, code?), expression?)))
            })
            .collect();

        haste_artifacts::compartment(release, AnyResourceType::Patient)
            .into_iter()
            .flat_map(|compartment| &compartment.members)
            .filter(|(_, codes)| !codes.is_empty())
            .map(|(resource_type, codes)| {
                let found = codes
                    .iter()
                    .filter_map(|code| expressions.get(&(resource_type.as_ref(), code.as_str())))
                    .map(ToString::to_string)
                    .collect();
                (*resource_type, found)
            })
            .collect()
    })
}

/// The search parameters that place a `resource_type` in a Patient
/// compartment of `release`; `None` when the type is not a member.
#[must_use]
pub fn patient_compartment_parameters(
    release: FHIRRelease,
    resource_type: &AnyResourceType,
) -> Option<&'static [String]> {
    haste_artifacts::compartment(release, AnyResourceType::Patient)?
        .parameters(*resource_type)
        .filter(|parameters| !parameters.is_empty())
}

/// Whether `resource`, of `release`, is in `patient_id`'s compartment: the Patient itself, or
/// a resource one of its compartment parameters, evaluated as indexing does,
/// points at `Patient/{patient_id}`.
pub async fn in_patient_compartment(
    release: FHIRRelease,
    resource: &Resource,
    patient_id: &str,
) -> bool {
    let resource_type = resource.resource_type();
    if resource_type == AnyResourceType::Patient && resource.id().as_deref() == Some(patient_id) {
        return true;
    }

    let Some(expressions) = patient_expressions(release).get(&resource_type) else {
        return false;
    };
    for expression in expressions {
        match FP_ENGINE.evaluate(expression, vec![resource]).await {
            Ok(values) => {
                let references_patient = values
                    .iter()
                    .flat_map(|value| indexing_conversion::index_reference_values(release, value))
                    .any(|r| r.resource_type() == Some("Patient") && r.id() == Some(patient_id));
                if references_patient {
                    return true;
                }
            }
            Err(e) => tracing::warn!(
                "compartment: failed to evaluate '{expression}' for {}: {e}",
                resource_type.as_ref()
            ),
        }
    }
    false
}

/// See https://build.fhir.org/compartmentdefinition.html
/// Use CompartmentDefinition resource (only hl7 provided ones) to process compartment requests.
/// An example of a compartment request is /Patient/123/Observation which utilizes patient compartmentdefinition
/// To determine query parameters for pulling observations for patient 123.
pub async fn process_compartment_request<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError>,
>(
    fhir_client: &Client,
    ctx: Arc<ServerCTX<Client>>,
    compartment_request: &CompartmentRequest,
) -> Result<FHIRResponse, OperationOutcomeError> {
    let Some(compartment) = haste_artifacts::compartment(
        ctx.fhir_version.release(),
        compartment_request.resource_type,
    ) else {
        return Err(OperationOutcomeError::error(
            IssueType::not_found(),
            format!(
                "Compartment definition for resource type {:?} not found.",
                compartment_request.resource_type
            ),
        ));
    };

    match compartment_request.request.as_ref() {
        FHIRRequest::Search(SearchRequest::Type(type_search_request)) => {
            let Some(compartment_parameters) =
                compartment.parameters(type_search_request.resource_type)
            else {
                return Err(OperationOutcomeError::error(
                    IssueType::not_found(),
                    format!(
                        "Compartment definition for resource type '{}' does not include resource type '{}'.",
                        compartment_request.resource_type.as_ref(),
                        type_search_request.resource_type.as_ref()
                    ),
                ));
            };

            let parameters = compartment_parameters
                .iter()
                .map(|v| {
                    ParsedParameter::Resource(Parameter {
                        name: v.clone(),
                        value: vec![format!(
                            "{}/{}",
                            compartment_request.resource_type.as_ref(),
                            compartment_request.id
                        )],
                        modifier: None,
                        chains: Vec::new(),
                    })
                })
                .collect::<Vec<ParsedParameter>>();

            // A Bundle needs its type: a compartment search answers a searchset.
            let mut return_bundle = Bundle {
                type_: BundleType::searchset(),
                ..Default::default()
            };

            for search_param in parameters.into_iter() {
                let mut parameters = type_search_request.parameters.parameters().clone();
                parameters.extend(vec![search_param]);

                let bundle = fhir_client
                    .search_type(
                        ctx.clone(),
                        type_search_request.resource_type,
                        ParsedParameters::new(parameters),
                    )
                    .await?;

                let entries = bundle.entry.unwrap_or_default();
                return_bundle
                    .entry
                    .get_or_insert_with(Vec::new)
                    .extend(entries);
            }

            Ok(FHIRResponse::Search(SearchResponse::Type(
                FHIRSearchTypeResponse {
                    bundle: return_bundle,
                },
            )))
        }
        // FHIRRequest::Read(read_request) => Ok(()),
        _ => Err(OperationOutcomeError::error(
            IssueType::not_supported(),
            "Only type search requests and reads are supported in compartment processing."
                .to_string(),
        )),
    }
}
