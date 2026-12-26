/** What the terminology editors ask of the server a resource is for. */
import { useMemo } from "react";

import createHTTPClient from "@haste-health/client/http";
import { FHIR_VERSION, releaseName } from "@haste-health/fhir-types/versions";
import * as ops from "@haste-health/generated-ops";

import type { CodeSystem, ValueSet } from "./types";

export type HTTPClient = ReturnType<typeof createHTTPClient>;

/** A resource a canonical field offers. */
export interface CanonicalOption {
  url: string;
  label?: string;
}

export interface TerminologyServer {
  /**
   * Expands a value set that is not stored: the server's `$expand`. Resolves to
   * the value set with its expansion.
   */
  expand?: (valueSet: ValueSet) => Promise<ValueSet>;
  /** The code system at a canonical URL, if the project holds one. */
  codeSystem?: (url: string) => Promise<CodeSystem | undefined>;
  /** The resources of `type` whose name starts as typed. */
  lookup?: (
    type: "CodeSystem" | "ValueSet",
    text: string,
  ) => Promise<CanonicalOption[]>;
}

interface Named {
  url?: string;
  name?: string;
  title?: string;
}

function on(client: HTTPClient, fhirVersion: FHIR_VERSION): TerminologyServer {
  return {
    expand: (valueSet) =>
      client.invoke_type(
        ops[releaseName(fhirVersion)].ValueSetExpand.Op,
        {},
        fhirVersion,
        "ValueSet" as never,
        { valueSet } as never,
      ) as unknown as Promise<ValueSet>,
    codeSystem: async (url) => {
      const found = await client.search_type(
        {},
        fhirVersion,
        "CodeSystem" as never,
        [
          { name: "url", value: [url] },
          { name: "_count", value: [1] },
        ],
      );
      return found.resources[0] as unknown as CodeSystem | undefined;
    },
    lookup: async (type, text) => {
      const typed = text.trim();
      // A URL being typed is not a name to search for.
      if (typed.length < 2 || typed.includes("/")) return [];
      const found = await client.search_type({}, fhirVersion, type as never, [
        { name: "name", value: [typed] },
        { name: "_count", value: [15] },
      ]);
      return (found.resources as unknown as Named[])
        .filter((resource) => resource.url)
        .map((resource) => ({
          url: resource.url as string,
          label: resource.title ?? resource.name,
        }));
    },
  };
}

/**
 * What `client` answers for the editors. What `given` has stands in for the
 * client's own, and is all there is without a client.
 */
export function useTerminologyServer(
  client: HTTPClient | undefined,
  fhirVersion: FHIR_VERSION,
  given: TerminologyServer = {},
): TerminologyServer {
  const { expand, codeSystem, lookup } = given;
  return useMemo(() => {
    const own = client ? on(client, fhirVersion) : {};
    return {
      expand: expand ?? own.expand,
      codeSystem: codeSystem ?? own.codeSystem,
      lookup: lookup ?? own.lookup,
    };
  }, [client, fhirVersion, expand, codeSystem, lookup]);
}

/** Why a request failed, from the outcome the server answered with if it did. */
export function messageOf(error: unknown): string {
  const issue = (
    error as {
      response?: {
        body?: {
          issue?: { diagnostics?: string; details?: { text?: string } }[];
        };
      };
    }
  )?.response?.body?.issue?.[0];
  const said = issue?.diagnostics ?? issue?.details?.text;
  if (said) return said;
  return error instanceof Error ? error.message : String(error);
}
