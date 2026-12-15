//! The data types every FHIR version this crate is generated from defines the
//! same way: the primitives, and complex types such as `Coding`, `Reference`
//! and `Meta`. Each version's module re-exports them, so
//! `r4::generated::types::Coding` is this module's `Coding`.
//!
//! The value sets no version takes a code from are here too, whatever binds
//! them: `IssueType`, which only `OperationOutcome` binds, is this module's.
//! Code outside the model imports them, with `BoundCode` and `ValueSetDef`,
//! from `haste_fhir_model::terminology`: a version's own terminology module
//! has only the value sets that version defines its own way.
//!
//! What is generated from a resource is shared by the rule of a data type: a
//! backbone element, the choice of a `value[x]`, or the resource's own struct,
//! that every version defines the same way from shared types. An
//! `OperationOutcomeIssue` is this module's, so an error is one list of issues
//! whatever version answers it.
//!
//! A resource's own struct is this module's when it holds no resource, which
//! would be its version's: Haste Health's own resources (`Membership`,
//! `Project`, `AccessPolicyV3`), which belong to no version, and `Binary`.
//! Such a resource has no version of its own. A version's `Resource` and
//! `ResourceType`, and [`generated::FHIRRelease`], read it as that version;
//! read directly as its struct, it is of no version unless the caller
//! enters one (`FHIRRelease::enter`).
//!
//! `generated/shared-types.json` lists what is shared, and why every other
//! data type, value set, resource and type generated inside a resource is
//! not.
//!
//! `AnyResourceType` is here as well: the resource types of every version
//! together, R4's, the ones R5 adds, and Haste Health's own. Each answers which
//! versions define it (`AnyResourceType::defined_in`). A version's own
//! `ResourceType` (`r4::generated::resources::ResourceType`) has only that
//! version's types, converts to `AnyResourceType` without fail, and is made
//! from one with `TryFrom`, which fails for a type the version lacks.
//!
//! Two things about a shared type depend on the version of the resource it is
//! in, and are read by that version while the resource is parsed (see
//! [`generated::FHIRRelease`]):
//!
//! - The value of an `Extension`. It is one of the shared types, or a type the
//!   version defines its own way (`Dosage`, `Attachment`), held in the
//!   version's variant: `ExtensionValueTypeChoice::R4`.
//! - The codes a later version added to a shared value set, which
//!   `ValueSetDef::ADDED` lists.
//!
//! Outside a resource there is no version, and only what every version has is
//! read: a shared extension value, a code every version has.

pub mod generated;
