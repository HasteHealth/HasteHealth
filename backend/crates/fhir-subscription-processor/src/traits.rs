use haste_fhir_model::Resource;
use haste_fhir_operation_error::OperationOutcomeError;

pub trait SubscriptionFilter {
    fn matches(
        &self,
        resource: &Resource,
    ) -> impl Future<Output = Result<bool, OperationOutcomeError>>;
}
