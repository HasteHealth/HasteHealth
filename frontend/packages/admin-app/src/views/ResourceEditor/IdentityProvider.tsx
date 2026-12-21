import { useAtomValue } from "jotai";
import { useEffect, useState } from "react";

import { Input } from "@haste-health/components";
import {
  IdentityProvider,
  ResourceType,
  id,
} from "@haste-health/fhir-types/r4/types";
import type { HasteHealthIdpRegistrationInfo } from "@haste-health/generated-ops/r4";

import ResourceEditorComponent, {
  AdditionalContent,
} from "../../components/ResourceEditor";
import { getClient } from "../../db/client";
import { getFHIRVersion, operations } from "../../db/fhirVersion";

interface IdentityProviderEditorProps extends AdditionalContent {
  resource: IdentityProvider | undefined;
  onChange: NonNullable<AdditionalContent["onChange"]>;
}

function RegistrationInformation({ id }: Readonly<{ id: id }>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const [registrationInformation, setRegistrationInformation] = useState<
    HasteHealthIdpRegistrationInfo.Output | undefined
  >();

  useEffect(() => {
    client
      .invoke_instance(
        operations(fhirVersion).HasteHealthIdpRegistrationInfo.Op,
        {},
        fhirVersion,
        "IdentityProvider",
        id,
        {},
      )
      .then((output) => {
        setRegistrationInformation(output);
      });
  }, [id]);

  return (
    <div className="space-y-4">
      <section className="rounded-md border border-line bg-surface-muted p-3">
        <h3 className="text-sm font-semibold text-ink">Documentation</h3>
        <p className="mt-1 text-sm text-ink-body">
          For more information on how to register an external IDP read the
          following{" "}
          <a
            className="cursor-pointer text-brand-600 dark:text-brand-400 hover:text-brand-700 dark:hover:text-brand-300"
            href="https://haste.health/docs/category/identity-providers"
            rel="noreferrer"
            target="_blank"
          >
            documentation
          </a>
          .
        </p>
      </section>

      <section className="space-y-2 rounded-md border border-line bg-surface p-3">
        <h3 className="text-sm font-semibold text-ink">
          Registration Information
        </h3>
        <p className="text-sm text-ink-muted">
          Registration information for registering an OIDC client with this
          identity provider.
        </p>
        <div className="space-y-1">
          {(registrationInformation?.information ?? []).map((info) => (
            <Input
              key={info.name}
              readOnly
              label={info.name}
              value={info.value}
            />
          ))}
        </div>
      </section>
    </div>
  );
}

export default function IdentityProviderView({
  id,
  resourceType,
  resource,
  actions,
  structureDefinition,
  onChange,
}: Readonly<IdentityProviderEditorProps>) {
  return (
    <ResourceEditorComponent
      id={id}
      actions={actions}
      structureDefinition={structureDefinition}
      resourceType={resourceType as ResourceType}
      resource={resource}
      onChange={onChange}
      rightTabs={[
        {
          id: "endpoints",
          title: "Registration Information",
          content: <RegistrationInformation id={id} />,
        },
      ]}
    />
  );
}
