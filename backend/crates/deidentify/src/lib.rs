//! De-identification of FHIR resources by policy.
//!
//! A `DeidentificationPolicy` says, by element path, by datatype and by
//! extension url, what becomes of the elements of a resource: kept, redacted,
//! substituted or generalized. [`CompiledPolicy::compile`] checks a policy
//! against the [`Schema`] of the resources and datatypes, and resolves each
//! rule to the elements it covers. [`CompiledPolicy::apply`] then walks a
//! resource once, reading at each element the action compiled for it.
//!
//! A rule is chosen for an element in the order path, extension, type, and an
//! element none matches gets the policy's default. With the default `redact`
//! that is what makes a policy fail closed: an element, an extension or free
//! text that no rule speaks of is removed.

mod compile;
mod engine;
mod policy;
mod schema;
mod transform;

pub use compile::{CompiledPolicy, Source};
pub use engine::{Decision, ElementPath, Observer, Segment, Trace, UnknownResourceType};
pub use policy::{PolicyError, TargetKey, merge, sort_rules, target_key};
pub use schema::Schema;
