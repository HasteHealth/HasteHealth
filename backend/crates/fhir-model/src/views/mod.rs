//! What an engine reads of a resource every release defines, without naming
//! the release.
//!
//! A release's resources are its own types: R4's `SearchParameter` is not
//! R5's. An engine that reads a few named elements of one reads them through
//! a view here, which each release's resource is turned into, so the engine
//! is written once and names no release.

mod search_parameter;

pub use search_parameter::SearchParameterView;
