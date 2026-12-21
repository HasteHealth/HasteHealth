use std::sync::Arc;

use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_model::{Resource, types::FHIRCode};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};

pub mod client;

#[derive(OperationOutcomeError, Debug)]
pub enum TerminologyError {
    #[error(code = "processing", diagnostic = "Failed to expand value set")]
    ExpansionError,
    #[error(code = "processing", diagnostic = "Failed to validate code")]
    ValidationError,
    #[error(code = "processing", diagnostic = "Failed to lookup code system")]
    LookupError,
}

/// The value set an operation is about.
#[derive(Clone, Debug)]
pub enum ValueSetSource {
    /// Given whole: in the request, or as the instance the operation is
    /// invoked on. A resource of the project's release.
    Given(Arc<Resource>),
    /// Named by its canonical, which the resolver resolves.
    Canonical(String),
}

impl ValueSetSource {
    /// The value set an operation's parameters name: the one `given`, which
    /// wins, or the one at the canonical `url`. `None` when they name neither.
    #[must_use]
    pub fn of(given: Option<Resource>, url: Option<String>) -> Option<Self> {
        given
            .map(|value_set| ValueSetSource::Given(Arc::new(value_set)))
            .or_else(|| url.map(ValueSetSource::Canonical))
    }
}

/// Whether a code is in a value set, and the message that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeValidation {
    pub result: bool,
    pub message: String,
}

/// Expands value sets and checks codes against them, for a project of any
/// release. Value sets and code systems are read as the release they are of,
/// and an expansion is that release's `ValueSet`.
pub trait FHIRTerminology {
    /// The value set `value_set` names, with its expansion.
    ///
    /// `None` names no value set, and is refused as one that is not found.
    fn expand<Resolver: CanonicalResolver + Sync + Send + Clone + 'static>(
        &self,
        resolver: Resolver,
        value_set: Option<ValueSetSource>,
    ) -> impl Future<Output = Result<Resource, OperationOutcomeError>> + Send;

    /// Whether `code` is one of the codes `value_set` expands to.
    ///
    /// A missing `code` is refused.
    fn validate<Resolver: CanonicalResolver + Sync + Send + Clone + 'static>(
        &self,
        resolver: Resolver,
        value_set: Option<ValueSetSource>,
        code: Option<FHIRCode>,
    ) -> impl Future<Output = Result<CodeValidation, OperationOutcomeError>> + Send;
}
