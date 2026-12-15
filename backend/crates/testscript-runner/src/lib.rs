//! Runs FHIR `TestScript`s against a FHIR server and reports each run as a
//! `TestReport`. Both are resources each FHIR release defines in its own way,
//! so a runner is a release's: [`r4`] runs R4's.

mod conversion;
pub mod r4;
