# haste-fhir-serialization-json

FHIR JSON serialization for Rust structs. FHIR JSON differs from what a plain serde derive produces: a primitive's `id` and `extension` live in a sibling `_field` entry (with `null` placeholders inside arrays), choice elements are written as `valueString` or `valueQuantity` rather than a nested object, resources carry `resourceType`, bound codes are bare strings, and empty values are dropped. The `FHIRSerdeSerialize` and `FHIRSerdeDeserialize` derive macros (feature `derive`) implement serde's `Serialize` and `Deserialize` with those rules, and `errors::DeserializeError` names what went wrong.

[`haste-fhir-model`](https://crates.io/crates/haste-fhir-model) derives every generated type with these macros, so `serde_json::to_string(&patient)` already produces FHIR JSON and most users never depend on this crate directly. Reach for it when you declare your own FHIR shaped structs, or to match on the error variants.

## Install

```bash
cargo add haste-fhir-serialization-json --features derive
```

## Usage

This is how `haste-fhir-model` declares `Patient` (abridged). The attributes tell the macros how each field appears in JSON.

```rust
use haste_fhir_serialization_json::derive::{FHIRSerdeDeserialize, FHIRSerdeSerialize};

#[derive(Clone, Debug, Default, Reflect, FHIRSerdeSerialize, FHIRSerdeDeserialize)]
#[fhir_type = "Patient"]
#[fhir_serialize_type = "resource"]
pub struct Patient {
    pub id: Option<String>,
    #[primitive]
    pub active: Option<Box<FHIRBoolean>>,
    #[primitive]
    pub gender: Option<BoundCode<AdministrativeGender>>,
    #[type_choice_variants(complex = [], primitive = ["deceasedBoolean", "deceasedDateTime"])]
    pub deceased: Option<PatientDeceasedTypeChoice>,
    #[reference(targets = ["Organization"])]
    pub managingOrganization: Option<Box<Reference>>,
    // ...
}
```

With that in place serde round trips FHIR JSON, extensions included:

```rust
let patient: Patient = serde_json::from_str(
    r#"{ "resourceType": "Patient", "active": true, "_active": { "id": "a1" }, "deceasedBoolean": false }"#,
)?;
assert_eq!(patient.active.as_ref().unwrap().id.as_deref(), Some("a1"));
```

## Attributes

| Attribute                                        | Meaning                                                                                                                           |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------- |
| `fhir_serialize_type`                            | Which implementation to generate: `primitive`, `valueset`, `typechoice`, `complex`, `resource` or `enum-variant` (serialize only) |
| `primitive`                                      | The field is a FHIR primitive: its `id` and `extension` are written to and read from `_<field>`                                   |
| `type_choice_field_name`, `type_choice_variants` | A `value[x]` element: the enum's base name and the concrete `valueX` names it accepts                                             |
| `rename_field`                                   | The JSON name when the Rust name differs (`use_` for `use`)                                                                       |
| `cardinality`                                    | Minimum and maximum length of a repeating field, checked on read                                                                  |
| `reference`                                      | The resource types a `Reference` may point at, checked on read                                                                    |
| `fhir_resource_type`                             | The `resourceType` value when it is not the struct name                                                                           |
| `determine_by`                                   | How an enum variant is chosen while deserializing                                                                                 |
| `fhir_release`                                   | On a resource: the release it is parsed as. On a type choice variant: the release whose own type choice the variant holds         |

## Releases

Types that several FHIR releases share are one Rust type, and a few things about them still depend on the release: which values an extension can hold, which codes a value set has. The `release` module carries the release being parsed. A resource struct with `#[fhir_release(Release::R4)]` enters its release for as long as it is being read (`release::enter`), and what is read inside asks for it (`release::current`). The expression is cast to a `u8`: the release's number, oldest lowest. A resource inside another enters its own release and leaves its container's in place.

A type choice variant with `#[fhir_release(Release::R4)]` holds another type choice, boxed: the values only that release has. Its keys are read while that release is being parsed, and are an error otherwise.

Errors are reported as `DeserializeError` variants: `UnknownField`, `MissingRequiredField`, `InvalidType`, `InvalidResourceType`, `InvalidEnumVariant`, `InvalidTypeChoiceVariant`, `DuplicateTypeChoiceVariant`, `CardinalityViolation` and `ReferenceTargetValidationFailed`, alongside the underlying `serde_json::Error`.

A derived `complex` or `resource` type reads each object key through `FieldKey`, which borrows the key from the input when the deserializer can lend it (`serde_json::from_str` and `from_slice`) and owns it otherwise (a key written with an escape, `from_reader`, `from_value`). The generated code names it `haste_fhir_serialization_json::FieldKey`, so depend on this crate under its own name.

## Features

| Feature  | What it enables                                                                              |
| -------- | -------------------------------------------------------------------------------------------- |
| `derive` | The `derive` module, re-exporting the two macros from `haste-fhir-serialization-json-derive` |

## Links

- [API reference](https://rust.haste.health/haste_fhir_serialization_json/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/fhir-serialization-json)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust)
- Related crates: [haste-fhir-model](https://crates.io/crates/haste-fhir-model), [haste-fhir-serialization-json-derive](https://crates.io/crates/haste-fhir-serialization-json-derive)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
