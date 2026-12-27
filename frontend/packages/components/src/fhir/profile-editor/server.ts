/** What the profile editor asks of the server a profile is for. */
import { useEffect, useMemo, useState } from "react";

import createHTTPClient from "@haste-health/client/http";
import { FHIR_VERSION, releaseName } from "@haste-health/fhir-types/versions";
import * as ops from "@haste-health/generated-ops";

import { fhirTypeProvider } from "../fhirpath/types";
import type { CanonicalKind, CanonicalLookup } from "./controls";
import type { ValidateResource } from "./examples";
import type { ResolveDefinition } from "./hooks";
import type { Profile } from "./types";

export type HTTPClient = ReturnType<typeof createHTTPClient>;

export interface Server {
  /** Finds a definition by its canonical URL. */
  resolve?: ResolveDefinition;
  /** What canonical fields offer: the resources whose name starts as typed. */
  lookup?: CanonicalLookup;
  /** Validates a resource against a draft of the profile. */
  validate?: ValidateResource;
  /** Reads a stored resource (`Patient/123`) to use as test data. */
  load?: (reference: string) => Promise<unknown>;
}

interface Named {
  url?: string;
  name?: string;
  title?: string;
}

/** The search for what a canonical field of `kind` offers. */
function lookupParameters(kind: CanonicalKind, typed: string, type?: string) {
  const parameters: { name: string; value: (string | number)[] }[] = [
    { name: "name", value: [typed] },
    { name: "_count", value: [15] },
  ];
  const of = kind === "extension" ? "Extension" : type;
  if (kind !== "valueset" && of) parameters.push({ name: "type", value: [of] });
  return parameters;
}

function lookupOn(
  client: HTTPClient,
  fhirVersion: FHIR_VERSION,
): CanonicalLookup {
  return async (kind, text, type) => {
    const typed = text.trim();
    // A URL being typed is not a name to search for.
    if (typed.length < 2 || typed.includes("/")) return [];
    const found = await client.search_type(
      {},
      fhirVersion,
      (kind === "valueset" ? "ValueSet" : "StructureDefinition") as never,
      lookupParameters(kind, typed, type),
    );
    return (found.resources as unknown as Named[])
      .filter((resource) => resource.url)
      .map((resource) => ({
        url: resource.url as string,
        label: resource.title ?? resource.name,
      }));
  };
}

function resolveOn(
  client: HTTPClient,
  fhirVersion: FHIR_VERSION,
): ResolveDefinition {
  return async (canonical) => {
    const found = await client.search_type(
      {},
      fhirVersion,
      "StructureDefinition" as never,
      [
        { name: "url", value: [canonical] },
        { name: "_count", value: [1] },
      ],
    );
    return found.resources[0] as unknown as Profile | undefined;
  };
}

function validateOn(
  client: HTTPClient,
  fhirVersion: FHIR_VERSION,
): ValidateResource {
  return ({ profile, resource }) =>
    client.invoke_type(
      ops[releaseName(fhirVersion)].HasteHealthValidateResource.Op,
      {},
      fhirVersion,
      "StructureDefinition" as never,
      { profile, resource } as never,
    ) as never;
}

/**
 * What `client` answers for the editor. `given` stands in for its search for
 * definitions and for its validation, and is all there is without a client.
 */
export function useServer(
  client: HTTPClient | undefined,
  fhirVersion: FHIR_VERSION,
  given: Pick<Server, "resolve" | "validate">,
): Server {
  const { resolve, validate } = given;
  return useMemo(() => {
    if (!client) return { resolve, validate };
    return {
      resolve: resolve ?? resolveOn(client, fhirVersion),
      lookup: lookupOn(client, fhirVersion),
      validate: validate ?? validateOn(client, fhirVersion),
      load: (reference: string) => {
        const [type, id] = reference.split("/");
        return client.read({}, fhirVersion, type as never, id as never);
      },
    };
  }, [client, fhirVersion, resolve, validate]);
}

/** The types a profile can be of, and which of them are resources. */
export interface TypeNames {
  names: readonly string[];
  resources: ReadonlySet<string>;
}

const NO_TYPES: TypeNames = { names: [], resources: new Set() };

/** The resource and data types a profile can be of. */
export function useTypeNames(fhirVersion: FHIR_VERSION): TypeNames {
  const [types, setTypes] = useState(NO_TYPES);
  useEffect(() => {
    let current = true;
    const provider = fhirTypeProvider(fhirVersion);
    void Promise.all([
      provider.resourceTypes?.() ?? [],
      provider.dataTypes?.() ?? [],
    ]).then(([resources, dataTypes]) => {
      if (!current) return;
      setTypes({
        names: [
          ...resources,
          ...dataTypes.filter((name) => /^[A-Z]/.test(name)),
        ],
        resources: new Set(resources),
      });
    });
    return () => {
      current = false;
    };
  }, [fhirVersion]);
  return types;
}
