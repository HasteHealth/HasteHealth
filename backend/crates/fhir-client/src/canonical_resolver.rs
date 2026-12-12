use std::sync::Arc;

use haste_fhir_model::AnyResourceType;
use haste_fhir_model::r4::generated::resources::Resource;
use haste_fhir_operation_error::OperationOutcomeError;

pub trait CanonicalResolver {
    fn resolve(
        &self,
        resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send;
}
