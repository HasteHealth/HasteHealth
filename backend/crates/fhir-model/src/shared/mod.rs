//! The data types every FHIR version this crate is generated from defines the
//! same way: the primitives, and complex types such as `Coding`, `Reference`
//! and `Meta`. Each version's module re-exports them, so
//! `r4::generated::types::Coding` is this module's `Coding`.
//!
//! `generated/shared-types.json` lists what is shared, and why every other
//! data type is not.
//!
//! `ResourceType` is shared as well, and is the resource types of every
//! version: R4's, the ones R5 adds, and Haste Health's own. Each type answers
//! which versions define it (`ResourceType::defined_in`), and a name is read
//! for a version with `ResourceType::parse`.
//!
//! Two things about a shared type depend on the version of the resource it is
//! in, and are read by that version while the resource is parsed (see
//! [`generated::Release`]):
//!
//! - The value of an `Extension`. It is one of the shared types, or a type the
//!   version defines its own way (`Dosage`, `Attachment`), held in the
//!   version's variant: `ExtensionValueTypeChoice::R4`.
//! - The codes a later version added to a value set a shared type binds,
//!   which `ValueSetDef::ADDED` lists.
//!
//! Outside a resource there is no version, and only what every version has is
//! read: a shared extension value, a code every version has.

pub mod generated;
