//! Runs FHIR `TestScript`s against a FHIR server and reports each run as a
//! `TestReport`. Both are resources each FHIR release defines in its own way,
//! so the runner reads a release's as a release-neutral [`TestScript`], which
//! [`run`] runs, and writes the [`TestReport`] it returns as that release's.

mod conversion;
pub mod r4;
#[cfg(feature = "r5")]
mod r5;
mod runner;
mod script;

pub use runner::{TestRunnerOptions, TestScriptError, run};
pub use script::{TestReport, TestScript};
