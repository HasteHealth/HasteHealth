import { atom } from "jotai";

import {
  AllResourceTypes,
  FHIR_VERSION,
  Resource,
  releaseName,
} from "@haste-health/fhir-types/versions";
import * as ops from "@haste-health/generated-ops";

/**
 * The FHIR version of the project this console is signed in to. Set with the
 * client, once sign-in has finished, so nothing below the service setup reads
 * it unset.
 */
export const getFHIRVersion = atom<FHIR_VERSION>(
  undefined as unknown as FHIR_VERSION,
);

/** A resource of the project's FHIR version, whichever that is. */
export type ProjectResource<Type extends AllResourceTypes = AllResourceTypes> =
  Resource<FHIR_VERSION, Type>;

/** An entry of a Bundle of the project's FHIR version. */
export type ProjectBundleEntry = NonNullable<
  ProjectResource<"Bundle">["entry"]
>[number];

/** The generated operations of a FHIR version. */
export function operations(fhirVersion: FHIR_VERSION) {
  return ops[releaseName(fhirVersion)];
}
