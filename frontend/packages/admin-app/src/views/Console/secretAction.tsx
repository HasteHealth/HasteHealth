/**
 * What the console adds beside a secret field of the generated form: for a
 * stored ClientApplication, a button that has the server generate its secret.
 */
import { useAtomValue } from "jotai";
import React, { useMemo } from "react";

import { SecretAction, secretSetAt } from "@haste-health/components";
import { ClientApplication, id } from "@haste-health/fhir-types/r4/types";
import * as r4 from "@haste-health/fhir-types/r4/types";

import { GenerateSecret } from "../../components/GenerateSecret";
import { getClient } from "../../db/client";
import { getFHIRVersion, operations } from "../../db/fhirVersion";

type Resource = r4.Resource;

export function useSecretAction({
  resourceType,
  resourceId,
  dirty,
  onChange,
  onStored,
}: Readonly<{
  resourceType: string;
  resourceId: string;
  /** The draft holds edits that are not saved. */
  dirty: boolean;
  /** Omitted where the resource cannot be written, such as a past version. */
  onChange?: React.Dispatch<React.SetStateAction<Resource | undefined>>;
  /** Tells the host what the server holds once the secret is generated. */
  onStored: (resource: Resource) => void;
}>): SecretAction | undefined {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);

  return useMemo(() => {
    if (resourceType !== "ClientApplication" || !onChange) return undefined;

    /** The secret the server generates. The host is shown the client it left. */
    const generate = async () => {
      const { secret } = await client.invoke_instance(
        operations(fhirVersion).HasteHealthRotateSecret.Op,
        {},
        fhirVersion,
        "ClientApplication",
        resourceId as id,
        {},
      );
      const stored = (await client.read(
        {},
        fhirVersion,
        "ClientApplication",
        resourceId as id,
      )) as ClientApplication | undefined;
      if (stored) {
        onStored(stored);
        onChange((draft) => {
          if (!dirty || !draft) return stored;
          // Edits not yet saved are kept: only what the operation changed is
          // taken, and a secret typed in the field no longer replaces it.
          const kept = {
            ...(draft as ClientApplication),
            meta: stored.meta,
            _secret: stored._secret,
          };
          delete kept.secret;
          return kept;
        });
      }

      return secret;
    };

    return ({ element }) => (
      <GenerateSecret
        isSet={secretSetAt(element) !== undefined}
        generate={generate}
      />
    );
  }, [
    client,
    fhirVersion,
    resourceType,
    resourceId,
    dirty,
    onChange,
    onStored,
  ]);
}
