import { atom } from "jotai";

import { getClient } from "./client";
import { getFHIRVersion, operations } from "./fhirVersion";

export const getEndpointMetadata = atom((get) => {
  const client = get(getClient);
  const fhirVersion = get(getFHIRVersion);
  const endpointMetadata = client.invoke_system(
    operations(fhirVersion).TenantEndpointInformation.Op,
    {},
    fhirVersion,
    {},
  );
  return endpointMetadata;
});
