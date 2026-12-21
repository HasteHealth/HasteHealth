import * as r4 from "@haste-health/fhir-types/r4/sets";
import * as r5 from "@haste-health/fhir-types/r5/sets";
import { FHIR_VERSION, R4, R5 } from "@haste-health/fhir-types/versions";

/** Each FHIR version's names of resource, complex and primitive types. */
export const SETS = {
  [R4]: r4,
  [R5]: r5,
} satisfies Record<FHIR_VERSION, unknown>;
