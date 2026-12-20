//! `#[derive(OperationOutcomeError)]` for an error enum.
//!
//! An error is answered in any FHIR release, so an issue's code is one every
//! release has:
//!
//! ```
//! use haste_fhir_operation_error::derive::OperationOutcomeError;
//!
//! #[derive(Debug, OperationOutcomeError)]
//! enum Lookup {
//!     #[error(code = "not-found")]
//!     Missing,
//! }
//! ```
//!
//! R5 added `success`, which an R4 outcome cannot hold, so this does not
//! compile:
//!
//! ```compile_fail
//! use haste_fhir_operation_error::derive::OperationOutcomeError;
//!
//! #[derive(Debug, OperationOutcomeError)]
//! enum Lookup {
//!     #[information(code = "success")]
//!     Done,
//! }
//! ```

pub use haste_fhir_operation_error_derive::*;
