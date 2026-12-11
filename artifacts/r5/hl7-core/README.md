# @haste-health/hl7.fhir.r5.core

The HL7 FHIR R5 (5.0.0) core definitions, repackaged for Haste Health: every StructureDefinition, SearchParameter, OperationDefinition, ValueSet, CodeSystem, ConceptMap, CompartmentDefinition and CapabilityStatement from the specification's definitions download, plus the `fhir.schema.json` JSON Schema. The upstream files are exactly as HL7 published them; next to each sits a `.min.json` build, and that is what consumers load.

It is laid out and built the same way as [@haste-health/hl7.fhir.r4.core](https://www.npmjs.com/package/@haste-health/hl7.fhir.r4.core). Nothing in Haste Health loads it yet: the server, Rust code generation and the TypeScript generators read the R4 package.

## Install

```bash
npm install @haste-health/hl7.fhir.r5.core
```

The package is about 99 MB unpacked because it ships the upstream bundles alongside the minimized ones.

## Usage

`.index.json` lists every `.min.json` file with the resource types it holds, so a loader never has to open the upstream copies:

```ts
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const require = createRequire(import.meta.url);
const root = path.dirname(require.resolve("@haste-health/hl7.fhir.r5.core/package.json"));
const index = JSON.parse(readFileSync(path.join(root, ".index.json"), "utf8"));

const searchParameters = index.files
  .filter((file) => file.resourceType === "SearchParameter")
  .flatMap((file) => JSON.parse(readFileSync(path.join(root, file.filename), "utf8")).entry)
  .map((entry) => entry.resource);
// 1239 SearchParameters
```

`loadArtifacts` from `@haste-health/artifacts` selects packages by FHIR version and does not know R5 yet.

## Contents

All files are in `definitions/hl7/`. Counts are for the `.min.json` builds:

| File                          | Contents                                                                                                     |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `profiles-resources.min.json` | 162 resource StructureDefinitions, 59 OperationDefinitions, 5 CompartmentDefinitions, 2 CapabilityStatements |
| `profiles-types.min.json`     | 71 data type StructureDefinitions                                                                            |
| `profiles-others.min.json`    | 62 profiles                                                                                                  |
| `dataelements.min.json`       | 308 data element StructureDefinitions                                                                        |
| `search-parameters.min.json`  | 1239 SearchParameters                                                                                        |
| `valuesets.min.json`          | 788 ValueSets, 448 CodeSystems                                                                               |
| `conceptmaps.min.json`        | 22 ConceptMaps                                                                                               |
| `fhir.schema.json`            | The R5 JSON Schema, not indexed                                                                              |

The R4 package also has `extension-definitions`, `v2-tables` and `v3-codesystems` bundles. The R5 definitions download has none of them.

### How the `.min.json` files are built

The upstream `.json` files are never edited, so an HL7 update can be dropped in and every local difference stays recorded in one place: `patches/`. `patches/manifest.toml` names the sources and the Rust rules to run, and every other JSON file in `patches/` is a set of RFC 6902 JSON Patch operations against one targeted resource. The `haste-artifact-patcher` crate applies the patches, runs the rules and minimizes each resource (StructureDefinitions keep only their identifying fields and snapshot). From `backend/`:

```bash
cargo run artifacts build ../artifacts/r5/hl7-core/patches/manifest.toml   # rebuild the .min.json files
cargo run artifacts diff ../artifacts/r5/hl7-core/patches/manifest.toml    # list every change to HL7's resources
```

Today there are no patch files. The `clippy-doc-markdown` rule rewrites descriptions so the Rust documentation generated from them passes lints. The [artifacts README](https://github.com/HasteHealth/HasteHealth/blob/main/artifacts/Readme.md) describes the pipeline in full.

The R4 package's three patches are not carried over:

- R5 already narrows the Bundle `composition` and `message` search parameters to their target types.
- R5's Patient compartment reaches devices through `DeviceAssociation`; `Device` no longer has a `patient` element to link.
- Adding Haste Health's own resource types to the resource type value sets waits for the R5 build of the Haste Health package. R5 also names those value sets differently (`defined-types` and `all-types` are gone).

### Regenerating the index

From `frontend/`, after the CLI is built:

```bash
pnpm --filter @haste-health/hl7.fhir.r5.core run generate-index
```

## Links

- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/artifacts/r5/hl7-core)
- Upstream: [HL7 FHIR R5](https://hl7.org/fhir/R5/), [downloads](https://hl7.org/fhir/R5/downloads.html) (`definitions.json.zip`)
- Related packages: [@haste-health/hl7.fhir.r4.core](https://www.npmjs.com/package/@haste-health/hl7.fhir.r4.core), [@haste-health/artifacts](https://www.npmjs.com/package/@haste-health/artifacts)

The FHIR definitions are HL7 International's, published under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The packaging and patches are part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
