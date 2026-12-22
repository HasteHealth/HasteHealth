# haste-fhir-generated-ops

Typed Rust bindings for every FHIR operation Haste Health ships: one module per `OperationDefinition` with an `Input` struct, an `Output` struct and the definition itself. `shared` holds the operations that belong to no release, generated once: Haste Health's own (`HasteHealthEvaluatePolicy`, `HasteHealthSmartLaunch`, `Hl7v2Parse`, `HasteHealthListScopes`, ...) and SQL on FHIR's (`ViewDefinitionRun`). Each release's module holds the operations its specification defines: `r4` has the FHIR R4 core operations (`ValueSetExpand`, `ValueSetValidateCode`, `CodeSystemLookup`, `PatientEverything`, `ResourceValidate`, `ConceptMapTranslate`, `ObservationLastn`, ...) and the R5 Subscriptions backport (`BackportSubscriptionStatus`, `BackportSubscriptionEvents`, ...).

The server implements its operations against these types, [`haste-fhir-terminology`](https://crates.io/crates/haste-fhir-terminology) speaks `ValueSetExpand::Input` and `Output`, and the TypeScript package [`@haste-health/generated-ops`](https://www.npmjs.com/package/@haste-health/generated-ops) is generated from the same definitions.

## Install

```bash
cargo add haste-fhir-generated-ops
```

## Usage

Each module exposes `CODE` (the operation's `$code`), `OPERATION_DEFINITION` (a `haste_fhir_ops::Definition`, its JSON read once as each release that asks, and only as its own release for a release's operation) and the two structs, and each file `DEFINITIONS`, every definition in it. `Input` converts both ways between the parameters of `Parameters` of any release; `Output` parses from them and converts into the `OperationOutput` the operation answers with, which for a single `return` parameter is that resource itself:

```rust
use haste_fhir_generated_ops::r4::ResourceValidate;
use haste_fhir_model::{Parameters, types::FHIRUri};

// Build the Parameters body for POST [base]/Patient/$validate.
let input = ResourceValidate::Input {
    resource: Some(patient),
    mode: None,
    profile: Some(FHIRUri {
        value: Some("http://hl7.org/fhir/us/core/StructureDefinition/us-core-patient".to_string()),
        ..Default::default()
    }),
};
let body = Parameters::from(input);

// Parse the Parameters a client sent into the typed input.
let input = ResourceValidate::Input::try_from(parameters.parameter.unwrap_or_default())?;
```

A parameter that is a resource is the any-release `Resource`, checked to be of the type the definition names. A value is of a shared data type; in `shared`, one a release defines its own way (tenant customization's `logo`, an `Attachment`) is the open type, `ExtensionValueTypeChoice`.

To implement an operation on a server, pair a module with `OperationExecutor` from [`haste-fhir-ops`](https://crates.io/crates/haste-fhir-ops), which parses the input, runs your function and converts the output.

Field names follow the `OperationDefinition`, so they are camelCase (`valueSet`, `includeDesignations`); names that are not valid Rust identifiers carry `#[parameter_rename]`, as `return_` for `return` and `type_` for `_type`. Nested parts become `Output...` structs (`OutputMatch` on `PatientMatch`, `OutputErrors` on `HasteHealthIndexingErrors`).

## Generated code

`src/shared.rs` and `src/r4.rs` are written by `cargo codegen operations` from `backend/`, as `[workspace.metadata.codegen]` in `backend/Cargo.toml` lists: `shared.operations` reads Haste Health's and SQL on FHIR's definitions in `artifacts/haste`, and `release.r4.operations` the R5 subscriptions backport and the HL7 core `profiles-resources` bundle. Do not edit them by hand: change the artifact and regenerate.

## Links

- [API reference](https://rust.haste.health/haste_fhir_generated_ops/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/fhir-generated-ops)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust) and [invoking operations](https://haste.health/docs/api/rest_api/fhir/endpoints/invoke-type) over the REST API
- Related: [haste-fhir-ops](https://crates.io/crates/haste-fhir-ops), [haste-fhir-model](https://crates.io/crates/haste-fhir-model)
- TypeScript equivalent: [@haste-health/generated-ops](https://www.npmjs.com/package/@haste-health/generated-ops)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
