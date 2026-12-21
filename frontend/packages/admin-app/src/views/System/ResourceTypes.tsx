import { PlusIcon } from "@heroicons/react/24/outline";
import { FHIRGenerativeSearchTable } from "@haste-health/components";
import {
  AllResourceTypes,
  FHIR_VERSION,
  Resource,
  ResourceType,
} from "@haste-health/fhir-types/versions";
import { useAtomValue } from "jotai";
import { useState } from "react";
import { generatePath, useNavigate, useParams } from "react-router";
import { getClient } from "../../db/client";
import { getFHIRVersion } from "../../db/fhirVersion";

/** What each type is for, in terms of the projects it grants access to. */
const RESOURCE_DESCRIPTIONS: Record<string, string> = {
  User: "Accounts that exist across the whole tenant. A user reaches a project through a Membership created inside that project.",
  IdentityProvider:
    "External OIDC / SMART providers people can sign in with. Attach one to a project from that project's settings.",
};

/** The heading for a type, where the nav labels it differently. */
const RESOURCE_TITLES: Record<string, string> = {
  IdentityProvider: "Identity providers",
};

function pluralizeResourceType(resourceType: string) {
  if (resourceType.endsWith("y")) {
    return `${resourceType.slice(0, -1)}ies`;
  }
  return `${resourceType}s`;
}

export default function ResourceTypes() {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const navigate = useNavigate();
  const params = useParams();
  const [refresh, setRefresh] = useState<(() => void) | undefined>(undefined);

  const resourceType = params.resourceType ?? "";
  const title = resourceType
    ? (RESOURCE_TITLES[resourceType] ?? pluralizeResourceType(resourceType))
    : "Resources";
  const description =
    RESOURCE_DESCRIPTIONS[resourceType] ??
    `Browse and manage ${resourceType} resources.`;

  return (
    <div className="flex w-full flex-col gap-6">
      <header>
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <h1 className="text-2xl font-semibold text-ink">{title}</h1>
            <p className="max-w-2xl text-sm text-ink-muted">{description}</p>
          </div>
          <button
            className="inline-flex shrink-0 items-center gap-2 rounded-md bg-primary px-4 py-2 text-sm font-semibold text-on-primary hover:bg-primary-hover"
            onClick={() =>
              navigate(
                generatePath("/r/:resourceType/:id", {
                  resourceType,
                  id: "new",
                }),
              )
            }
          >
            <PlusIcon className="h-4 w-4" />
            New {resourceType}
          </button>
        </div>
      </header>

      <section className="rounded-lg border border-line bg-surface p-3 shadow-xs">
        <div className="mb-3 rounded-md border border-line bg-surface-muted px-3 py-2 text-sm text-ink-body">
          Select a row to open the full editor for that resource.
        </div>
        <FHIRGenerativeSearchTable
          refresh={(refreshFnc) => {
            if (!refresh) {
              setRefresh(() => refreshFnc);
            }
          }}
          onRowClick={(row) => {
            navigate(
              generatePath("/r/:resourceType/:id", {
                resourceType: (row as Resource<FHIR_VERSION, AllResourceTypes>)
                  .resourceType,
                id: (row as Resource<FHIR_VERSION, AllResourceTypes>)
                  .id as string,
              }),
            );
          }}
          client={client}
          fhirVersion={fhirVersion}
          resourceType={resourceType as ResourceType<FHIR_VERSION>}
        />
      </section>
    </div>
  );
}
