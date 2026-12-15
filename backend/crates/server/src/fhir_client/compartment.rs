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

/// A compartment of a release, from its `CompartmentDefinition`: the type
/// whose compartment it is, and each type it lists with the codes of the
/// search parameters that place a resource of that type in it.
struct Compartment {
    resource_type: AnyResourceType,
    members: Vec<(String, Vec<String>)>,
}

static COMPARTMENTS: PerRelease<Vec<Compartment>> = PerRelease::new();

/// The compartments the server is built with for `release`, from HL7's
/// `CompartmentDefinition`s.
fn compartments(release: FHIRRelease) -> &'static [Compartment] {
    COMPARTMENTS.get_or_init(release, || {
        haste_artifacts::resources(release)
            .iter()
            .filter_map(Resource::as_compartment_definition)
            .filter_map(|definition| {
                Some(Compartment {
                    resource_type: AnyResourceType::parse(release, definition.code()?).ok()?,
                    members: definition
                        .members()
                        .into_iter()
                        .map(|(member, parameters)| {
                            (
                                member.to_string(),
                                parameters.into_iter().map(str::to_string).collect(),
                            )
                        })
                        .collect(),
                })
            })
            .collect()
    })
}

static FP_ENGINE: LazyLock<FPEngine> = LazyLock::new(FPEngine::new);

static PATIENT_COMPARTMENT_PARAMETERS: PerRelease<HashMap<String, Vec<String>>> = PerRelease::new();

/// Each Patient compartment member type of `release` with the codes of the
/// search parameters that place a resource of that type in a patient's
/// compartment.
fn patient_parameters(release: FHIRRelease) -> &'static HashMap<String, Vec<String>> {
    PATIENT_COMPARTMENT_PARAMETERS.get_or_init(release, || {
        compartments(release)
            .iter()
            .find(|compartment| compartment.resource_type == AnyResourceType::Patient)
            .into_iter()
            .flat_map(|compartment| &compartment.members)
            .filter(|(_, parameters)| !parameters.is_empty())
            .cloned()
            .collect()
    })
}

static PATIENT_COMPARTMENT_EXPRESSIONS: PerRelease<HashMap<String, Vec<String>>> =
    PerRelease::new();

/// The same membership as FHIRPath: the expression of each parameter above,
/// so a resource can be placed without the index.
fn patient_expressions(release: FHIRRelease) -> &'static HashMap<String, Vec<String>> {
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

        patient_parameters(release)
            .iter()
            .map(|(resource_type, codes)| {
                let found = codes
                    .iter()
                    .filter_map(|code| expressions.get(&(resource_type.as_str(), code.as_str())))
                    .map(ToString::to_string)
                    .collect();
                (resource_type.clone(), found)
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
    patient_parameters(release)
        .get(resource_type.as_ref())
        .map(Vec::as_slice)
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

    let Some(expressions) = patient_expressions(release).get(resource_type.as_ref()) else {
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
    let Some(compartment) = compartments(ctx.fhir_version.release())
        .iter()
        .find(|compartment| compartment.resource_type == compartment_request.resource_type)
    else {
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
            let Some((_, compartment_parameters)) = compartment
                .members
                .iter()
                .find(|(member, _)| member.as_str() == type_search_request.resource_type.as_ref())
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
