/**
 * A ClientApplication's secret: when it was set, and a button that has the
 * server generate a new one, shown once.
 */
import { useAtomValue } from "jotai";

import { ClientApplication, id } from "@haste-health/fhir-types/r4/types";

import {
  GenerateSecret,
  SecretSection,
  SecretSetOn,
} from "../../../components/SecretPanel";
import { secretSetAt } from "../../../components/secretSetAt";
import { getClient } from "../../../db/client";
import { getFHIRVersion, operations } from "../../../db/fhirVersion";
import { ResourceViewContext, registerResourceViews } from "../registry";

function Secret({
  resource,
  resourceId,
  dirty,
  onChange,
  onStored,
}: Readonly<ResourceViewContext>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const draft = resource as ClientApplication;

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
      onStored?.(stored);
      // Edits not yet saved are kept: only what the operation changed is taken.
      onChange(
        dirty
          ? { ...draft, meta: stored.meta, _secret: stored._secret }
          : stored,
      );
    }

    return secret;
  };

  return (
    <SecretSection
      title="Client secret"
      description="The server keeps a hash of the secret, so it cannot show it. It can generate a new one, which it shows once."
    >
      <SecretSetOn element={draft._secret} />
      <GenerateSecret
        isSet={secretSetAt(draft._secret) !== undefined}
        generate={generate}
      />
    </SecretSection>
  );
}

registerResourceViews("ClientApplication", {
  afterGeneric: true,
  // A secret is generated for a client that is stored, as it is now.
  views: (context) =>
    context.saved && !context.readOnly && context.resourceId
      ? [{ id: "secret", title: "Secret", content: <Secret {...context} /> }]
      : [],
});
