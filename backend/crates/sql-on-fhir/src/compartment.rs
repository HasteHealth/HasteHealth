use haste_fhir_model::{
    AnyResourceType, FHIRRelease, PerRelease, Resource, terminology::IssueType,
    views::CompartmentDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;

static PATIENT_COMPARTMENT: PerRelease<Option<&'static dyn CompartmentDefinitionView>> =
    PerRelease::new();

/// The Patient compartment of `release`, from HL7's `CompartmentDefinition`.
fn patient_compartment(release: FHIRRelease) -> Option<&'static dyn CompartmentDefinitionView> {
    *PATIENT_COMPARTMENT.get_or_init(release, || {
        haste_artifacts::resources(release)
            .iter()
            .filter_map(Resource::as_compartment_definition)
            .find(|compartment| compartment.code() == Some(AnyResourceType::Patient.as_ref()))
    })
}

/// The search parameters that link a resource of `resource_type` to a patient, from the
/// Patient compartment. A Patient is found by its own `_id`. A type outside the compartment
/// can't be limited to patients, so it is refused.
pub(crate) fn patient_search_parameters(
    release: FHIRRelease,
    resource_type: AnyResourceType,
) -> Result<Vec<String>, OperationOutcomeError> {
    if resource_type == AnyResourceType::Patient {
        return Ok(vec!["_id".to_string()]);
    }

    let parameters: Vec<String> = patient_compartment(release)
        .into_iter()
        .flat_map(|compartment| compartment.members())
        .filter(|(member, _)| *member == resource_type.as_ref())
        .flat_map(|(_, parameters)| parameters)
        .map(str::to_string)
        .collect();

    if parameters.is_empty() {
        return Err(OperationOutcomeError::error(
            IssueType::not_supported(),
            format!(
                "Resource type '{}' is not part of the Patient compartment, so it can't be scoped by 'patient' or 'group'.",
                resource_type.as_ref()
            ),
        ));
    }

    Ok(parameters)
}
