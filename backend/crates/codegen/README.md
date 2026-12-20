# haste-codegen

The code generators behind Haste Health's FHIR model. From FHIR `StructureDefinition`, `ValueSet`, `CodeSystem`, `OperationDefinition` and `SearchParameter` resources it produces the Rust types in [`haste-fhir-model`](https://crates.io/crates/haste-fhir-model), the typed operation bindings in [`haste-fhir-generated-ops`](https://crates.io/crates/haste-fhir-generated-ops) and the single-valued search parameter table the server's search index relies on. Rust output is a `proc_macro2::TokenStream`; generated doc comments are rewritten so they pass clippy's `doc_markdown` lint under `-Dclippy::pedantic`.

The generators read definitions through their own types (`definitions`), which hold only the fields they use and ignore the rest. They do not depend on the model they generate, so the same code reads the definitions of any FHIR release, builds in seconds and still runs when the generated model does not compile.

## Running it

What is generated is listed per FHIR release in a manifest: the `[workspace.metadata.codegen]` table of a `Cargo.toml`, a table Cargo leaves to tools. In this repository that is `backend/Cargo.toml`. From `backend/`:

```bash
cargo codegen types                      # resources, data types and bound code types
cargo codegen operations                 # typed operation bindings
cargo codegen search-param-cardinality   # the table of single-valued search parameters
cargo codegen all                        # the three above
cargo codegen types --release r4         # one release only
```

`cargo codegen` is an alias for `cargo run --package haste-codegen --`. Output is formatted with the `rustfmt` on `PATH`.

### The manifest

```toml
# `r4` is the release's module in haste-fhir-model: generated code refers to
# `haste_fhir_model::r4`.
[workspace.metadata.codegen.release.r4.types]
# StructureDefinition, ValueSet and CodeSystem files or directories.
inputs = ["../artifacts/r4/hl7-core/definitions/hl7/profiles-types.min.json"]
# Directory for resources.rs, types.rs, terminology.rs and mod.rs.
output = "crates/fhir-model/src/r4/generated"

[workspace.metadata.codegen.release.r4.operations]
# OperationDefinition files or directories. The release's resource types are
# read from its `types` inputs.
inputs = ["../artifacts/r4/hl7-core/definitions/hl7/profiles-resources.min.json"]
output = "crates/fhir-generated-ops/src/r4.rs"

[workspace.metadata.codegen.release.r4.search_param_cardinality]
definitions = ["../artifacts/r4/hl7-core/definitions/hl7/profiles-resources.min.json"]
parameters = ["../artifacts/r4/hl7-core/definitions/hl7/search-parameters.min.json"]
output = "crates/fhir-search/src/search_parameter_cardinality/r4.rs"
```

Paths are relative to the `Cargo.toml`. A directory is read recursively, files by name; a `Bundle` contributes its entries. Input order is output order. A generator with no table is skipped for that release, and adding a release is adding `release.<name>` tables. `--manifest <path>` reads another `Cargo.toml`.

### Types shared between releases

Most FHIR data types are the same from one release to the next. A `shared` table has them generated once, and each release's module re-exports them, so `r4::generated::types::Coding` and the R5 path name one Rust type:

```toml
[workspace.metadata.codegen.shared]
# The releases whose `types` inputs are compared, oldest first.
releases = ["r4", "r5"]
# Directory for types.rs, terminology.rs, mod.rs and shared-types.json.
output = "crates/fhir-model/src/shared/generated"

# Operations that belong to no release, generated once with the shared data
# types (read from shared-types.json, so run `types` first).
[workspace.metadata.codegen.shared.operations]
inputs = ["../artifacts/haste/hastehealth-core/definitions/haste-health/operation"]
output = "crates/fhir-generated-ops/src/shared.rs"

# A release can be compared before it has a model: leave `output` out.
[workspace.metadata.codegen.release.r5.types]
inputs = ["../artifacts/r5/hl7-core/definitions/hl7/profiles-types.min.json"]
```

A data type is shared when every release generates the same code for it, documentation aside, and it names only shared types.

`Extension` is shared although the types of its value differ between releases, since every type has extensions. Its value is a shared type, or one variant per release with a model (`R4`) that holds that release's `ExtensionValue`: the types the release defines its own way. `Extension` may differ between releases in nothing but those types.

A value set a shared type binds may gain codes in a later release. Its bound code type lists the codes of every release, and `ValueSetDef::ADDED` says which release added a code. A value set that loses a code is not shared, nor is a type that binds it.

`AnyResourceType` is generated in the shared module from the resources of every release listed: the oldest release's types in its order, then the ones each later release adds. Each type records the releases that define it, so a release that is only compared still needs its resource definitions in its `types.inputs`. A release with an `output` also gets its own `ResourceType`, with its types only, and the conversions between the two: to `AnyResourceType` always succeeds, and from it fails for a type the release lacks.

The shared module also gets `FHIRRelease`, the releases oldest first. A resource of a release that shares types is generated with `#[fhir_release(FHIRRelease::R4)]`, so it is parsed as its release, and an extension value or an added code inside it is read by that release.

A release with a model is in every build unless its table names a cargo feature. This is for a release still being written, whose model the builds that ship should not have to compile:

```toml
[workspace.metadata.codegen.release.r6]
feature = "r6"
```

What is generated outside the release's own files and names it (its arm of a shared resource's conversions, its variant of the shared `Extension`'s value) is then written behind `#[cfg(feature = "r6")]`, and a build without the feature answers that it has no such resource. The feature itself, and the `#[cfg]` on the release's module and on its variant of `Resource`, are written by hand in the model.

`shared-types.json` is the review surface when a release is added: it lists the shared types, the added codes, the extension values each release has of its own, the resource types some release lacks, and for every other data type the first element that differs.

## Install

```bash
cargo add haste-codegen
```

## Usage

Generate everything a manifest lists, without writing it:

```rust
use haste_codegen::release::{Generator, Manifest};

let manifest = Manifest::load("Cargo.toml".as_ref())?;

for output in manifest.generate(Generator::Types { level: None }, None)? {
    println!("{}: {} bytes", output.path.display(), output.contents.len());
    output.write()?;
}
```

Generate the Rust types for a set of definition files or directories:

```rust
use haste_codegen::{definitions::Definitions, type_gen::rust_types};

let definitions = Definitions::load(&[
    "../artifacts/r4/hl7-core/definitions/hl7/profiles-types.min.json",
    "../artifacts/r4/hl7-core/definitions/hl7/profiles-resources.min.json",
    "../artifacts/r4/hl7-core/definitions/hl7/valuesets.min.json",
])?;

// `None` generates every tier; "primitive-type", "complex-type" or "resource" restricts it.
let generated = rust_types::generate("r4", &definitions, None)?;

std::fs::write("resources.rs", generated.resources.to_string())?;
std::fs::write("types.rs", generated.types.to_string())?;
std::fs::write("terminology.rs", generated.terminology.to_string())?;
```

Walk a StructureDefinition snapshot bottom-up, children before their parent:

```rust
use haste_codegen::{definitions::StructureDefinition, traversal::traversal};

let structure_definitions: Vec<StructureDefinition> = definitions.of_type()?;

let element_count = traversal(&structure_definitions[0], &mut |_element, child_counts: Vec<usize>, _index| {
    child_counts.iter().sum::<usize>() + 1
})?;
```

## API

| Module                            | What it does                                                                                                                                                               |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `release`                         | `Manifest::load` and `Manifest::generate`: the releases manifest and the generators it configures, returning each generated file as an `Output`.                           |
| `definitions`                     | The definition types the generators read, `Definitions::load` for files and directories of them, and `ResourceTypes`, the resource types a release defines.               |
| `type_gen::rust_types`            | `generate(release, definitions, level)`: structs and enums for resources, data types and terminology, as `GeneratedTypes`.                                                 |
| `type_gen::operation_definitions` | `generate_operation_definitions(release, operations, resource_types)`: typed `Input` and `Output` bindings for each `OperationDefinition`.                                 |
| `search_param_cardinality`        | Resolves each `SearchParameter` expression against the snapshots to decide whether it can yield more than one value; `generate_lookup` emits a release's table, which fhir-search's `is_single_valued` reads. |
| `traversal`                       | `traversal` and `ele_index_to_child_indices` for walking snapshot elements.                                                                                                |
| `utilities`                       | FHIR to Rust name and type conversion and element extraction.                                                                                                              |

A bound code type is generated for each value set that expands, from the definitions alone, to between 1 and 399 codes. The expansion follows the server's `$expand`: the codes a value set lists, every concept of a code system it includes, and the expansion of each value set it includes. A value set that needs a code system the definitions do not carry gets no type.

TestScripts are generated from example resources by [`haste-testscript-runner`](https://crates.io/crates/haste-testscript-runner) (`generate`), which needs the model.

## Links

- [API reference](https://rust.haste.health/haste_codegen/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/codegen)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust)
- TypeScript equivalent: [@haste-health/codegen](https://www.npmjs.com/package/@haste-health/codegen)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
