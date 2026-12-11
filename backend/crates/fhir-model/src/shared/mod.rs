//! The data types every FHIR version this crate is generated from defines the
//! same way: the primitives, and complex types such as `Coding`, `Reference`
//! and `Meta`. Each version's module re-exports them, so
//! `r4::generated::types::Coding` is this module's `Coding`.
//!
//! `generated/shared-types.json` lists what is shared, and why every other
//! data type is not. A value set a shared type binds lists the codes of every
//! version: see `ValueSetDef::ADDED` for the ones a later version added.
//!
//! `Extension` is not shared, since the values it holds differ between
//! versions. The shared types hold R4's.

pub mod generated;
