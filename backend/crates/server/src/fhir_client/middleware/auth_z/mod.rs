use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;

pub mod access_control;
pub(crate) mod access_filters;
pub mod granular_scope;
pub mod patient_scope;
pub mod policy_cache;
pub mod scope_check;

/// A refusal the caller's authorization explains: HTTP 403.
pub(crate) fn forbidden(message: impl Into<String>) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::forbidden(), message.into())
}
