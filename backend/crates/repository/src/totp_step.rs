//! A TOTP code is accepted once (RFC 6238, section 5.2): a credential
//! remembers the latest time step it accepted a code of.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;

/// Keeps a TOTP code from being accepted twice.
///
/// A code is derived from the credential's secret and one time step, the
/// number of the interval it was made for, so the step a valid code matches
/// identifies that code. The credential stores the latest step it accepted, and
/// a code is accepted only when its step is later than that one: the same code
/// presented again matches the same step and is refused, as is any earlier
/// code.
///
/// An implementation compares the step and stores it in one statement, so of
/// the requests that present one code at the same moment the store lets one
/// through. Reading the stored step and writing it back separately would let
/// all of them pass.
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
