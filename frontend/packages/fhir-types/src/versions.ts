import type * as r4 from "./generated/r4/types.js";
import type * as r5 from "./generated/r5/types.js";

export type R4 = "4.0";
export type R5 = "5.0";

export const R4: R4 = "4.0";
export const R5: R5 = "5.0";

// [VERSIONS]
// ------------------------------------------------------------------------------------------------

/**
 * Every supported FHIR version, with the names of its resources and of all its data types.
 * A version is an entry here, an entry in `RELEASE_NAMES` and a branch of `Resource` and of
 * `Data`.
 */
type Versions = {
  [R4]: { resourceType: r4.ResourceType; dataType: r4.DataType };
  [R5]: { resourceType: r5.ResourceType; dataType: r5.DataType };
};

export type FHIR_VERSION = keyof Versions;

/**
 * Each version's release name, oldest first: the code `Project.fhirVersion` holds for it and
 * the folder of its generated module.
 */
const RELEASE_NAMES = {
  [R4]: "r4",
  [R5]: "r5",
} as const satisfies Record<FHIR_VERSION, string>;

export const FHIR_VERSIONS_SUPPORTED = Object.keys(
  RELEASE_NAMES
) as FHIR_VERSION[];

/** A version's release name, which is the code `Project.fhirVersion` holds for it. */
export function releaseName<Version extends FHIR_VERSION>(
  version: Version
): (typeof RELEASE_NAMES)[Version] {
  return RELEASE_NAMES[version];
}

/** The version a release name such as a `Project.fhirVersion` stands for. */
export function fhirVersion(releaseName: string): FHIR_VERSION | undefined {
  return FHIR_VERSIONS_SUPPORTED.find(
    (version) => RELEASE_NAMES[version] === releaseName
  );
}

// [RESOURCES]
// ------------------------------------------------------------------------------------------------

export type ResourceType<Version extends FHIR_VERSION> =
  Versions[Version]["resourceType"];

export type AllResourceTypes = ResourceType<FHIR_VERSION>;

// `Resource` and `Data` are a chain with a branch for each version, not a lookup in `Versions`:
// TypeScript relates two uses of a chain whichever way their versions relate, and code that is
// generic over the version relies on it.
export type Resource<
  Version extends FHIR_VERSION,
  Type extends AllResourceTypes,
> = Version extends R4
  ? Type extends r4.ResourceType
    ? r4.AResource<Type>
    : never
  : Version extends R5
    ? Type extends r5.ResourceType
      ? r5.AResource<Type>
      : never
    : never;

// [DATA TYPES]
// ------------------------------------------------------------------------------------------------

export type DataType<Version extends FHIR_VERSION> =
  Versions[Version]["dataType"];

export type AllDataTypes = DataType<FHIR_VERSION>;

export type Data<
  Version extends FHIR_VERSION,
  Type extends AllDataTypes,
> = Version extends R4
  ? Type extends r4.DataType
    ? r4.AData<Type>
    : never
  : Version extends R5
    ? Type extends r5.DataType
      ? r5.AData<Type>
      : never
    : never;

// ------------------------------------------------------------------------------------------------
