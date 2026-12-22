import {
  canonical,
  uri,
} from "@haste-health/fhir-types/lib/generated/r4/types";
import { FHIR_VERSION, R4, R5 } from "@haste-health/fhir-types/versions";

import r4TypeToCanonical from "./v2/generated/type-canonical/r4.js";
import r5TypeToCanonical from "./v2/generated/type-canonical/r5.js";

export function resolveTypeToCanonical(
  version: FHIR_VERSION,
  type: uri
): canonical | undefined {
  switch (version) {
    case R4:
      return r4TypeToCanonical[type] as canonical | undefined;
    case R5:
      return r5TypeToCanonical[type] as canonical | undefined;
    default:
      throw new Error(`Unsupported FHIR version: ${version}`);
  }
}
