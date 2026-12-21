# haste-fhir-model

The FHIR R4 data model Haste Health is built on: a Rust struct for every R4 resource, data type and backbone element, a bound code type for every required value set, and the `Resource` and `ResourceType` enums that tie them together. The types are generated from the HL7 R4 StructureDefinitions in the repository's `artifacts/` directory (`cargo codegen types` from `backend/`, never edited by hand), so field names, cardinalities, choice types, reference targets and documentation follow the specification. Next to the standard resources it defines the resources the Haste Health server manages: `User`, `Membership`, `Project`, `ClientApplication`, `IdentityProvider`, `AccessPolicyV2` and the SQL on FHIR `ViewDefinition`.

Every other Haste Health crate, from the FHIR client and the FHIRPath engine to the repository and the server, builds on this one. JSON serialization follows the FHIR rules rather than plain serde (see [`haste-fhir-serialization-json`](https://crates.io/crates/haste-fhir-serialization-json)), and every type implements `MetaValue` from [`haste-reflect`](https://crates.io/crates/haste-reflect) so it can be walked without knowing its concrete type.

## Install

```bash
cargo add haste-fhir-model
```

## Usage

```rust
use haste_fhir_model::r4::generated::{
    resources::{Patient, Resource},
    terminology::AdministrativeGender,
    types::{FHIRString, HumanName},
};

// Every field is optional and primitives carry id and extension next to
// their value, so `..Default::default()` keeps construction short.
let patient = Patient {
    id: Some("example".to_string()),
    gender: Some(AdministrativeGender::male()),
    name: Some(vec![HumanName {
        family: Some(Box::new(FHIRString {
            value: Some("Doe".to_string()),
            ..Default::default()
        })),
        ..Default::default()
    }]),
    ..Default::default()
};

// FHIR JSON in and out; `resourceType` picks the struct.
let json = serde_json::to_string(&patient)?;
let resource: Resource = serde_json::from_str(&json)?;
assert!(matches!(resource, Resource::Patient(_)));
```

Deserialization validates as it parses. Unknown fields, malformed `_field` extension entries, out of range primitives (a negative `positiveInt`), cardinality violations and references to a type the element does not allow are all errors.

## Modules

| Module                       | Contents                                                                                                                                                               |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `r4::generated::resources`   | One struct per resource and backbone element, the `Resource` and `ResourceType` enums, and a `*TypeChoice` enum for every `value[x]` element                           |
| `r4::generated::types`       | Primitives (`FHIRString`, `FHIRDate`, `FHIRDecimal`, ...) with `id`, `extension` and `value`, and the complex types (`HumanName`, `CodeableConcept`, `Reference`, ...) |
| `r4::generated::terminology` | R4's own value sets, those R5 changes: one `ValueSetDef` type per value set, with a constructor per code, such as `EncounterStatus::arrived()`                           |
| `shared::generated`          | The `types` and `terminology` every FHIR version defines the same way: the primitives, `Coding`, `Reference`, `Meta` and the like. `r4::generated::types` re-exports the types, which are also the crate root's `types`; the terminology, with `BoundCode<VS>` for required bindings and value sets such as `AdministrativeGender`, is the crate root's `terminology` |
| `views`                      | What an engine reads of a resource every version defines, without naming the version: `SearchParameterView` holds the elements of a `SearchParameter` a search reads, and is built from any version's; `StructureDefinitionView`, `ElementDefinitionView`, `ValueSetView`, `CodeSystemView`, `OperationDefinitionView`, `CompartmentDefinitionView` and `ImplementationGuideView` are traits each version's resource implements, read in place (`Resource::as_structure_definition`, `Resource::as_value_set`, `Resource::as_code_system`, `Resource::as_operation_definition`, or owned with `Resource::into_operation_definition`, `Resource::as_compartment_definition`, `Resource::as_implementation_guide`); `ValueSetView::expanded` builds the version's `ValueSet` from an expansion of release-neutral `ExpansionConcept`s; `ViewDefinitionView` and `GroupView` are what SQL on FHIR reads of a view and of a Group (`Resource::as_view_definition`, `Resource::as_group`) |
| `datetime`                   | `Date`, `DateTime`, `Instant` and `Time` that keep FHIR's partial precision (`Year`, `YearMonth`, `YearMonthDay`, full ISO 8601), their parsers, and chrono conversion |
| `conversion`                 | Downcasts from a `MetaValue` to `bool`, `String`, `f64` or a datetime string, and the sets of FHIR type names each one covers                                          |
| `sqlx`                       | `FHIRJson<T>` and `FHIRJsonRef<T>`, which read and write any model type as a PostgreSQL `jsonb` column, and `ResourceType` and `AnyResourceType` as column types (feature `sqlx`)         |
| `strategies`                 | `proptest` generators for FHIR primitives (feature `testing`)                                                                                                          |

The last six are the same in every FHIR version. The four hand-written ones are also re-exported under `r4::`, where they used to live.

### Shared types

`shared/generated/shared-types.json` lists the shared data types, value sets, resources and types generated inside resources and, for every other one, what differs between versions. A data type, and a type generated inside a resource, keeps its `r4::generated` path either way; a shared data type is also `haste_fhir_model::types::<Type>`, which names no version. A value set is imported from `haste_fhir_model::terminology` when it is shared, and from `r4::generated::terminology` when it is not.

A value set is shared when every version gives it a bound code type of the same name and no version takes a code from it, whatever binds it: `IssueType`, which only `OperationOutcome` binds, is shared.

The types generated from a resource are shared by the rule of a data type: a backbone element, the choice of a `value[x]` or the resource's own struct that every version defines the same way from shared types. `OperationOutcomeIssue` and `BundleEntryRequest` are shared; `BundleEntry` is not, because it holds a resource. They are in `shared::generated::resources`, next to `AnyResourceType`. A resource's own struct is shared when it holds no resource: Haste Health's own resources (`Membership`, `Project`, `AccessPolicyV3` and the rest) and `Binary`. A shared resource has no version of its own: a version's `Resource` and `ResourceType`, and `FHIRRelease`, read it as that version, and read directly as its struct it holds only what every version has unless the caller enters a version (`FHIRRelease::enter`). Code that serves every version takes one out of a resource of any version (`Resource::as_version_agnostic::<User>()`, `User::try_from(resource)`) and puts one in as a version (`FHIRRelease::resource(user)`): each is a `VersionAgnosticResource`.

Two things about a shared type depend on the version of the resource it is in. A resource is parsed as its version (`shared::generated::Release`), and both are read by it:

- **The value of an `Extension`.** It is a shared type (`ExtensionValueTypeChoice::String`, `::Coding`), or a type the version defines its own way, held in the version's variant: `ExtensionValueTypeChoice::R4(ExtensionValue::Dosage(..))`. Reflection sees the value itself, not the variant that holds it.
- **The codes of a shared value set.** `QuantityComparator` lists R5's `ad` next to R4's codes, and `ValueSetDef::ADDED` and `BoundCode::added_in` say R5 added it. It is read in an R5 resource and refused in an R4 one. Its constructor (`QuantityComparator::ad()`) does not check: code that builds a value for any version uses the codes every version has.

An operation's parameter value is any type `ParameterValue` implements: the shared types, each version's own types in its variant, and the open type itself. Generated operations read and write their values through it, so they name no version. `Parameters` and `ParametersParameter` of any version are generated in `shared::generated::types` from the oldest version's definition, a value of the open type and a resource of any version, with the `ParameterValue` impls (each version's own in its module) and `FHIRRelease::parameters`. Each version's `Parameters` converts to them (`From`) and back (`Parameters::of_any_release`, `None` for a value or resource of another version).

Outside a resource there is no version: a bare `Extension` or `Quantity` is read with what every version has, and `BoundCode::new` accepts the codes every version has. `Release::R4.enter()` parses a data type on its own as a version.

Each version has its own `ResourceType`: `r4::generated::resources::ResourceType` is R4's resource types and no others, so `ResourceType::try_from("DeviceAssociation")`, a type only R5 defines, is an error, and `deserialize` and `default_resource` always have a resource to answer with. `AnyResourceType`, in the shared module, is the resource types of every version together: R4's, the ones R5 adds and Haste Health's own. It is what names a type where the version is not fixed. `AnyResourceType::from(resource_type)` always succeeds, and `ResourceType::try_from(any)` is where a type is asked whether the version defines it: once, and code that holds a version's `ResourceType` afterwards does not ask again. `AnyResourceType::defined_in(Release::R4)` answers the same without converting, and `AnyResourceType::of(Release::R4)` lists R4's.

What is built once from a release's definitions, such as its compartments, is kept in a `PerRelease<T>`: a value for each release, made the first time that release asks for it.

## Features

| Feature   | What it enables                                                                                   |
| --------- | ------------------------------------------------------------------------------------------------- |
| `r5`      | The `r5` module, R5's own model, and R5 in `Resource` and every release dispatch: R5's resources are read and written as R5 |
| `sqlx`    | The `sqlx` module: PostgreSQL `jsonb` encode and decode for the model types                       |
| `testing` | The `strategies` module, so other crates can use the primitive generators in dev-dependencies     |

R4's model is always compiled. Without `r5`, `FHIRRelease::R5` still exists, but reads nothing: no type is defined in it. With `r5`, an `Extension` holds R5's own values in `ExtensionValueTypeChoice::R5`, which costs every extension value 8 bytes (24 instead of 16).

## Links

- [API reference](https://rust.haste.health/haste_fhir_model/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/fhir-model)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust), the [data model](https://haste.health/docs/core_concepts/data_model) and the per resource reference, for example [Patient](https://haste.health/docs/reference/fhir/model/resources/Patient)
- Related crates: [haste-fhir-serialization-json](https://crates.io/crates/haste-fhir-serialization-json), [haste-reflect](https://crates.io/crates/haste-reflect), [haste-fhirpath](https://crates.io/crates/haste-fhirpath)
- TypeScript equivalent: [@haste-health/fhir-types](https://www.npmjs.com/package/@haste-health/fhir-types)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
