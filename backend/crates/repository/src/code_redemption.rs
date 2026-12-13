//! Spending a single-use code (an authorization code, a refresh token): of
//! the requests that present one, exactly one may be answered with tokens.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};

pub trait CodeRedemptionProvider {
    /// Removes `code`. `Ok(true)` when this call removed it; `Ok(false)` when
    /// it was already gone, spent by another request since the caller read
    /// it: the caller refuses the grant.
    fn redeem_code(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        code: &str,
    ) -> impl std::future::Future<Output = Result<bool, OperationOutcomeError>> + Send;
}
