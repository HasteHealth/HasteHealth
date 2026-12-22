# @haste-health/fhir-types

TypeScript types for every FHIR R4 (4.0.1) and R5 (5.0.0) resource, complex type and primitive, generated from the FHIR StructureDefinitions in the Haste Health [artifacts](https://github.com/HasteHealth/HasteHealth/tree/main/artifacts) packages. The same generation covers Haste Health's own resources, so `User`, `Membership`, `Project`, `ClientApplication`, `AccessPolicyV3`, `IdentityProvider` and `ViewDefinition` are typed alongside `Patient` and `Observation` in every release.

The package is almost entirely types. The runtime exports are the version constants and three `Set`s of type names. Every other Haste Health TypeScript package builds on it, from [`@haste-health/client`](https://www.npmjs.com/package/@haste-health/client) to the React components.

## Install

```bash
npm install @haste-health/fhir-types
```

## Usage

```ts
import type { Patient, date, id } from "@haste-health/fhir-types/r4/types";
import {
  R4,
  type Resource,
  type ResourceType,
} from "@haste-health/fhir-types/versions";

const patient: Patient = {
  resourceType: "Patient",
  id: "123" as id,
  name: [{ family: "Williams", given: ["Eve"] }],
  birthDate: "1973-05-31" as date,
};

// Version-generic code: Resource<Version, Type> is the matching interface.
function summarize<T extends ResourceType<R4>>(
  type: T,
  resource: Resource<R4, T>,
) {
  return `${type}/${resource.id}`;
}
```

FHIR primitives other than `string` and `boolean` are branded types (`id`, `code`, `date`, `uri`, `decimal` and so on), so a `uri` is not accepted where a `code` is expected and literals need an `as code` style cast. Primitive extensions live in the `_field` companion properties, as in FHIR JSON.

## Modules

| Import                                         | Contents                                                                                                                                                     |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `@haste-health/fhir-types/r4/types`            | R4 interfaces and primitives, `ResourceType`, `AResource<T>`, `Resource`, `DataType`, `AData<T>`                                                             |
| `@haste-health/fhir-types/r5/types`            | The same for R5                                                                                                                                              |
| `@haste-health/fhir-types/shared/types`        | What every release declares alike: Haste Health's resources and `Binary`, with the primitives and data types every release has (`Reference`, `Coding`, ...) |
| `@haste-health/fhir-types/r4/sets`, `/r5/sets` | Runtime `Set<string>`s: `resourceTypes`, `complexTypes`, `primitiveTypes`                                                                                    |
| `@haste-health/fhir-types/versions`            | `R4` (`"4.0"`), `R5` (`"5.0"`), `FHIR_VERSION`, `releaseName`, `fhirVersion`, and version-generic `Resource<V, T>`, `ResourceType<V>`, `Data<V, T>`        |

## Releases and the shared module

A Haste Health resource belongs to no FHIR release, so it is one type in all of them: `Resource<R4, "Project">` and `Resource<R5, "Project">` are the same interface, declared once in the shared module and exported by every release's module.

Each release's module declares all of its own data types, and its `Extension` holds every value type of that release. The shared module declares the data types that are the same in every release a second time, with an `Extension` that holds the values every release has. A shared type and a release's own type of the same name are assignable to each other in both directions, so a `Reference` read from a `Membership` fits an R4 `Patient` and an R5 one. Two releases' own types are not: an R5 `Reference` is not an R4 `Reference`.

`FHIR_VERSION` is every supported version. `releaseName` gives a version's release name (`r4`, `r5`), the code `Project.fhirVersion` holds, and `fhirVersion` reads one back.

The generated files carry a `@generated` header. Regenerate them from the `frontend/` workspace with `pnpm --filter @haste-health/fhir-types run generate` after changing the artifacts. It writes every release and the shared module together, and fails if a Haste Health resource would not come out the same in every release.

## Links

- [API reference](https://typescript.haste.health/modules/_haste-health_fhir-types.html)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/frontend/packages/fhir-types)
- [TypeScript SDK overview](https://haste.health/docs/api/sdks/typescript)
- [FHIR R4 model reference](https://haste.health/docs/reference/fhir/model/resources/Patient) and [FHIR R5 model reference](https://haste.health/docs/reference/fhir/r5/model/resources/Patient) on haste.health, one page per resource
- Rust equivalent: [haste-fhir-model](https://crates.io/crates/haste-fhir-model)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).
