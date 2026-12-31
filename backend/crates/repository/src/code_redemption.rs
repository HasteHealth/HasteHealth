//! Spending a single-use code (an authorization code, a refresh token): of
//! the requests that present one, exactly one may be answered with tokens.
//! And taking codes back, such as a user's refresh tokens.

use crate::types::authorization_code::AuthorizationCodeSearchClaims;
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

    /// Removes every code `clauses` match, in `project` or, given none, in
    /// every project of `tenant`, and says how many that was. A stored code
    /// cannot be named by its value, which only its holder has: this is how
    /// the codes a search would find are removed.
    fn remove_codes(
        &self,
        tenant: &TenantId,
        project: Option<&ProjectId>,
        clauses: &AuthorizationCodeSearchClaims,
    ) -> impl std::future::Future<Output = Result<u64, OperationOutcomeError>> + Send;
}
