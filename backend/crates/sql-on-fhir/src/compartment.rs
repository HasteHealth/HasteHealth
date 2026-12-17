use haste_fhir_model::{AnyResourceType, FHIRRelease, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;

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

    let parameters: Vec<String> = haste_artifacts::compartment(release, AnyResourceType::Patient)
        .and_then(|compartment| compartment.parameters(resource_type))
        .unwrap_or_default()
        .to_vec();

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
