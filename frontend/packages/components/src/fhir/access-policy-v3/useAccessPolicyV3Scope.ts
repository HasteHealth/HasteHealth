import { useMemo } from "react";

import type { FHIRPathScope } from "@haste-health/lang-fp";
import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION, R4 } from "@haste-health/fhir-types/versions";

import { fhirTypeProvider } from "../fhirpath/types";
import { AccessPolicyV3Site, accessPolicyV3Scope } from "./scopes";

/**
 * {@link accessPolicyV3Scope}, kept the same object until the policy's attributes or
 * the site change, so that an editor given it is reconfigured only then.
 */
export function useAccessPolicyV3Scope(
  policy: AccessPolicyV3 | undefined,
  site: AccessPolicyV3Site,
  fhirVersion: FHIR_VERSION = R4,
): FHIRPathScope {
  const attributes = JSON.stringify(policy?.attribute ?? []);
  const where = JSON.stringify(site);
  return useMemo(
    () =>
      accessPolicyV3Scope(
        policy,
        site,
        fhirTypeProvider(fhirVersion).resourceTypes?.() as readonly string[],
      ),
    // The policy is read only for its attributes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [attributes, where, fhirVersion],
  );
}
