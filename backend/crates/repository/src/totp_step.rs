//! A TOTP code is accepted once (RFC 6238, section 5.2): a credential
//! remembers the latest time step it accepted a code of.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;

pub trait TotpStepProvider {
    /// Records that the credential accepted the code of time step `step`.
    ///
    /// `Ok(true)` when `step` is later than every step it accepted before.
    /// `Ok(false)` when that step or a later one was accepted already, by
    /// this request's rivals included: the caller refuses the code.
    fn accept_totp_step(
        &self,
        tenant: &TenantId,
        credential_id: &str,
        step: u64,
    ) -> impl std::future::Future<Output = Result<bool, OperationOutcomeError>> + Send;
}
