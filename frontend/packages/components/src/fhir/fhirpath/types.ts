/**
 * The FHIR types a FHIRPath editor navigates, read from the metadata the FHIRPath
 * engine already bundles: no request, and the same answers evaluation gets.
 */
import type { FHIRPathElement, FHIRTypeProvider } from "@haste-health/lang-fp";
import * as r4Sets from "@haste-health/fhir-types/r4/sets";
import { uri } from "@haste-health/fhir-types/r4/types";
import * as r4bSets from "@haste-health/fhir-types/r4b/sets";
import { FHIR_VERSION, R4, R4B } from "@haste-health/fhir-types/versions";
import {
  ElementNode,
  MetaNode,
  getMeta,
  getStartingMeta,
  resolveContentReference,
} from "@haste-health/meta-value/meta";

const SYSTEM_PREFIX = "http://hl7.org/fhirpath/";

type ElementDefinitionLike = {
  path?: string;
  type?: { code?: string; targetProfile?: string[] }[];
};

function definitionOf(node: MetaNode): ElementDefinitionLike | undefined {
  return "definition" in node
    ? (node.definition as ElementDefinitionLike)
    : undefined;
}

/** `System.String` for the FHIRPath system type's URL, a FHIR type as it is. */
function typeName(code: string): string {
  return code.startsWith(SYSTEM_PREFIX)
    ? code.slice(SYSTEM_PREFIX.length)
    : code;
}

/** The node a content reference points to, or the node itself. */
function dereference(fhirVersion: FHIR_VERSION, node: MetaNode): MetaNode {
  return node._type_ === "content-reference"
    ? resolveContentReference(fhirVersion, node)
    : node;
}

function hasProperties(node: MetaNode | undefined): node is ElementNode {
  return node !== undefined && "properties" in node && !!node.properties;
}

/** The node of a type, or of a backbone element by its path (`Patient.contact`). */
function nodeFor(
  fhirVersion: FHIR_VERSION,
  type: string,
): ElementNode | undefined {
  const [root, ...path] = type.split(".");
  let node: MetaNode | undefined = getStartingMeta(fhirVersion, root as uri);
  for (const field of path) {
    if (!hasProperties(node)) return undefined;
    const child = getMeta(fhirVersion, node, field) as MetaNode | undefined;
    node = child && dereference(fhirVersion, child);
  }
  return hasProperties(node) ? node : undefined;
}

function element(
  fhirVersion: FHIR_VERSION,
  name: string,
  node: MetaNode,
): FHIRPathElement {
  const resolved = dereference(fhirVersion, node);
  const definition = definitionOf(resolved);
  const many = node.cardinality === "array";
  switch (resolved._type_) {
    case "typechoice":
      return {
        name,
        many,
        types: [
          ...new Set(
            (definition?.type ?? []).map((type) => typeName(type.code ?? "")),
          ),
        ],
        targets: targetsOf(definition),
      };
    case "type":
      return {
        name,
        many,
        types: [typeName(resolved.type)],
        targets: targetsOf(definition),
      };
    default:
      // A backbone element, named by its path so that it resolves again.
      return {
        name,
        many,
        types: [definition?.path ?? ("type" in resolved ? resolved.type : "")],
      };
  }
}

function targetsOf(
  definition: ElementDefinitionLike | undefined,
): string[] | undefined {
  const targets = (definition?.type ?? [])
    .flatMap((type) => type.targetProfile ?? [])
    .map((profile) => profile.split("/").pop() ?? profile);
  return targets.length > 0 ? targets : undefined;
}

function setsFor(fhirVersion: FHIR_VERSION) {
  return fhirVersion === R4B ? r4bSets : r4Sets;
}

const ABSTRACT = new Set(["Resource", "DomainResource"]);

function createProvider(fhirVersion: FHIR_VERSION): FHIRTypeProvider {
  const sets = setsFor(fhirVersion);
  const resourceTypes = [...sets.resourceTypes]
    .filter((type) => !ABSTRACT.has(type))
    .sort((a, b) => a.localeCompare(b));
  const dataTypes = [...sets.complexTypes, ...sets.primitiveTypes].sort(
    (a, b) => a.localeCompare(b),
  );
  return {
    elements(type) {
      if (type.startsWith("System.")) return [];
      const node = nodeFor(fhirVersion, type);
      if (!node) return undefined;
      return Object.keys(node.properties).flatMap((name) => {
        const child = getMeta(fhirVersion, node, name) as MetaNode | undefined;
        return child ? [element(fhirVersion, name, child)] : [];
      });
    },
    resourceTypes: () => resourceTypes,
    dataTypes: () => dataTypes,
  };
}

const providers = new Map<FHIR_VERSION, FHIRTypeProvider>();

/**
 * The FHIR types of `fhirVersion` (R4 or R4B) for FHIRPath completion and checks.
 * One instance per version, so what it has resolved is kept.
 */
export function fhirTypeProvider(
  fhirVersion: FHIR_VERSION = R4,
): FHIRTypeProvider {
  const version = fhirVersion === R4B ? R4B : R4;
  let provider = providers.get(version);
  if (!provider) {
    provider = createProvider(version);
    providers.set(version, provider);
  }
  return provider;
}
