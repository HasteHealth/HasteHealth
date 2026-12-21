use std::sync::Arc;

use haste_fhir_model::{AnyResourceType, Resource};
use haste_fhir_operation_error::OperationOutcomeError;

pub trait CanonicalResolver {
    fn resolve(
        &self,
        resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send;
}
