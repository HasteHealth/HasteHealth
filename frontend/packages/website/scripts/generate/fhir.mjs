// The FHIR reference (docs/reference/fhir), once for each release the site
// documents: a page per resource and data type, from the StructureDefinitions
// the server embeds, and a page for the system level, from what a project of
// that release declares. No running server is needed: the server step has
// already snapshotted it.
//
//   docs/reference/fhir/<r4|r5>/model/{resources,types}/<Name>.mdx  thin pages
//   docs/reference/fhir/<r4|r5>/system.mdx
//   src/fhir-model/<r4|r5>/<Name>.json, system.json, index.json     page data
//   static/fhir/<R4|R5>/<Name>.json                                 raw StructureDefinition
//
// A page's URL is its release's in lib.mjs, not its directory: R4's pages are
// served where they were before there was a second release.
//
// Inputs: artifacts/<release> and artifacts/haste (structure definitions and
// search parameters), the release's conformance report (test-support step)
// and its server snapshot (server step): the CapabilityStatement for the
// resource types and interactions, the OperationDefinitions for the operations
// each resource type and the system level offer. A resource type the
// CapabilityStatement does not list has no page.

import fs from "node:fs";
import path from "node:path";

import {
  HASTE_ARTIFACTS,
  RELEASES,
  combine,
  jsonFiles,
  readJson,
  readResources,
  relative,
  removeStale,
  writeFile,
  writeJson,
} from "./lib.mjs";

const hl7Definitions = (release) =>
  path.join(release.artifacts, "hl7-core/definitions/hl7");
const HASTE = path.join(HASTE_ARTIFACTS, "hastehealth-core/definitions");

const FHIR_TYPE_EXT =
  "http://hl7.org/fhir/StructureDefinition/structuredefinition-fhir-type";
const EXT = "http://hl7.org/fhir/StructureDefinition/structuredefinition-";

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/** The same resources the server embeds (backend/crates/artifacts). */
function loadArtifacts(release) {
  const definitions = hl7Definitions(release);
  const hl7 = fs
    .readdirSync(definitions)
    .filter((name) => name.endsWith(".min.json"))
    .sort()
    .flatMap((name) => readResources(path.join(definitions, name)))
    .map((resource) => ({ resource, source: "hl7" }));
  const haste = jsonFiles(HASTE, { skip: ["operation-frontend-only"] }).flatMap(
    (file) => {
      const source = file.includes("/sql-on-fhir/")
        ? "sql-on-fhir"
        : "haste-health";
      return readResources(file).map((resource) => ({ resource, source }));
    },
  );
  return [...hl7, ...haste];
}

/**
 * The .min.json bundles drop StructureDefinition extensions, so the category,
 * maturity and status come from the upstream bundles.
 */
function loadHl7Metadata(release) {
  const metadata = new Map();
  for (const file of ["profiles-resources.json", "profiles-types.json"]) {
    for (const sd of readResources(path.join(hl7Definitions(release), file))) {
      if (sd.resourceType !== "StructureDefinition") continue;
      const ext = (name) =>
        sd.extension?.find((e) => e.url === EXT + name) ?? {};
      metadata.set(sd.url, {
        category: ext("category").valueString?.replaceAll("&amp;", "&"),
        status: ext("standards-status").valueCode,
        maturity: ext("fmm").valueInteger,
      });
    }
  }
  return metadata;
}

function loadSupport(release) {
  if (!fs.existsSync(release.support)) return new Map();
  return new Map(
    readJson(release.support).resources.map((r) => [r.resourceType, r]),
  );
}

/** The server snapshot: its CapabilityStatement and the OperationDefinitions it serves. */
function loadServer(release) {
  if (!fs.existsSync(release.metadata)) {
    throw new Error(
      `No server snapshot at ${relative(release.metadata)}; run \`pnpm generate server\` first.`,
    );
  }
  const capabilities = readJson(release.metadata);
  const rest =
    capabilities.rest?.find((r) => r.mode === "server") ??
    capabilities.rest?.[0] ??
    {};
  const definitions = jsonFiles(release.operationDefinitions)
    .map(readJson)
    .filter(
      (resource) =>
        resource.resourceType === "OperationDefinition" && resource.code,
    );
  return { capabilities, rest, definitions };
}

// ---------------------------------------------------------------------------
// Transforming
// ---------------------------------------------------------------------------

const COLLECTION = { resource: "resources" };
const collection = (kind) => COLLECTION[kind] ?? "types";
const pageHref = (release, name, kind) =>
  `${release.urls.reference}/model/${collection(kind)}/${name}`;
const systemHref = (release) => `${release.urls.reference}/system`;
// Docusaurus serves the docs under /docs, and a page's `slug` is below that.
const slug = (href) => href.replace(/^\/docs/, "");

/** What a page's components need to know of its release. */
const releaseData = (release) => ({
  name: release.name,
  hl7: release.hl7,
  resources: `${release.urls.reference}/model/resources/`,
  coverage: release.urls.coverage,
});

/** `http://hl7.org/fhirpath/System.String` with a fhir-type extension is `string`. */
function typeCode(type) {
  const fhirType = type.extension?.find((e) => e.url === FHIR_TYPE_EXT);
  return (
    fhirType?.valueUrl ?? type.code.replace("http://hl7.org/fhirpath/", "")
  );
}

const lastSegment = (url) => url.split("|")[0].split("/").pop();

const targetLinks = (profiles, pages) =>
  profiles.map(lastSegment).map((name) => ({ name, href: pages.get(name) }));

function elementTypes(element, pages) {
  return (element.type ?? []).map((type) => {
    const code = typeCode(type);
    const targets = type.targetProfile ?? [];
    return {
      code,
      href: pages.get(code),
      ...(targets.length > 0 && { targets: targetLinks(targets, pages) }),
    };
  });
}

/**
 * FHIR definitions are markdown whose links are relative to the release's
 * specification ("patient.html"): `[label](href)` with those made absolute.
 */
function hl7Links(release, text) {
  let result = "";
  let index = 0;
  while (index < text.length) {
    const open = text.indexOf("](", index);
    const end = open === -1 ? -1 : text.indexOf(")", open + 2);
    if (end === -1) break;
    const href = text.slice(open + 2, end);
    const relative =
      href !== "" &&
      !/\s/.test(href) &&
      !/^[a-z]+:/i.test(href) &&
      !href.startsWith("#");
    result += `${text.slice(index, open + 2)}${relative ? release.hl7 : ""}`;
    index = open + 2;
  }
  return result + text.slice(index);
}

function binding(element) {
  if (!element.binding?.valueSet) return undefined;
  return {
    strength: element.binding.strength,
    valueSet: element.binding.valueSet.split("|")[0],
  };
}

function elements(sd, pages) {
  const type = sd.type ?? sd.name;
  return sd.snapshot.element.slice(1).map((element) => ({
    path: element.path,
    min: element.min ?? 0,
    max: element.max ?? "1",
    types: elementTypes(element, pages),
    short: element.short ?? "",
    ...(element.contentReference && {
      contentReference: element.contentReference.replace(/^#/, ""),
    }),
    ...(element.isModifier && { modifier: true }),
    ...(element.isSummary && { summary: true }),
    ...(element.base &&
      element.base.path.split(".")[0] !== type && { inherited: true }),
    ...(binding(element) && { binding: binding(element) }),
  }));
}

/**
 * Parameters shared by several resources describe each one on its own line
 * ("* [Patient](patient.html): A patient identifier") and join their
 * expressions with `|`. Keep only the part for this resource.
 */
function descriptionFor(description, name) {
  const line = description
    .split(/\r?\n/)
    .find((l) => l.startsWith(`* [${name}](`));
  return line ? line.replace(/^\* \[[^\]]+\]\([^)]*\):\s*/, "") : description;
}

function expressionFor(expression, name) {
  if (!expression) return undefined;
  const parts = expression.split(/\s\|\s/).map((p) => p.trim());
  const own = parts.filter(
    (p) => p.startsWith(`${name}.`) || p.startsWith(`(${name}.`),
  );
  return (own.length > 0 ? own : parts).join(" | ");
}

function paramCoverage(support, code) {
  const groups = support?.groups.filter(
    (g) => g.group === "search" && g.searchParameterCode === code,
  );
  if (!groups?.length) return undefined;
  return {
    postgres: combine(groups.map((g) => g.results.postgres)),
    elasticsearch: combine(groups.map((g) => g.results.elasticsearch)),
  };
}

function searchParameters(release, name, parameters, support) {
  return parameters
    .filter((p) => p.base.includes(name))
    .map((p) => ({
      code: p.code,
      type: p.type,
      description: hl7Links(
        release,
        descriptionFor(p.description ?? "", name),
      ),
      expression: expressionFor(p.expression, name),
      ...(paramCoverage(support, p.code) && {
        coverage: paramCoverage(support, p.code),
      }),
    }))
    .sort((a, b) => a.code.localeCompare(b.code));
}

const INTERACTIONS = ["create", "read", "update", "patch", "delete"];

function coverage(support) {
  if (!support) return undefined;
  const byGroup = (group) => {
    const groups = support.groups.filter((g) => g.group === group);
    if (groups.length === 0) return undefined;
    return {
      postgres: combine(groups.map((g) => g.results.postgres)),
      elasticsearch: combine(groups.map((g) => g.results.elasticsearch)),
    };
  };
  return {
    overall: support.overall,
    interactions: Object.fromEntries(
      INTERACTIONS.map((i) => [i, byGroup(i)]).filter(([, r]) => r),
    ),
  };
}

function hl7Link(release, sd, source) {
  if (source !== "hl7") return undefined;
  return sd.kind === "resource"
    ? `${release.hl7}${sd.name.toLowerCase()}.html`
    : `${release.hl7}datatypes.html`;
}

// Operations, as the server defines them (haste_fhir_ops::defines): a
// definition applies at each level it flags, and to the resource types it
// lists, or to every type when it lists none.

const LEVELS = ["system", "type", "instance"];
const levelsOf = (definition) =>
  LEVELS.filter((level) => definition[level] === true);

function definedOn(definition, type) {
  const types = definition.resource ?? [];
  return types.length === 0 || types.includes(type);
}

/** The HL7 core operations each have a page: operation-patient-everything.html. */
function hl7Operation(release, definition) {
  const match = /^http:\/\/hl7\.org\/fhir\/OperationDefinition\/([^|]+)$/.exec(
    definition.url ?? "",
  );
  return match
    ? `${release.hl7}operation-${match[1].toLowerCase()}.html`
    : undefined;
}

function parameter(release, part, pages) {
  return {
    name: part.name,
    use: part.use,
    min: part.min ?? 0,
    max: part.max ?? "1",
    ...(part.type && { type: part.type, href: pages.get(part.type) }),
    ...(part.targetProfile?.length > 0 && {
      targets: targetLinks(part.targetProfile, pages),
    }),
    ...(part.searchType && { searchType: part.searchType }),
    ...(part.documentation && {
      documentation: hl7Links(release, part.documentation),
    }),
    ...(part.binding?.valueSet && {
      binding: {
        strength: part.binding.strength,
        valueSet: part.binding.valueSet.split("|")[0],
      },
    }),
    ...(part.part?.length > 0 && {
      parts: part.part.map((p) => parameter(release, p, pages)),
    }),
  };
}

function operation(release, definition, pages) {
  return {
    code: definition.code,
    id: definition.id,
    url: definition.url,
    title: definition.title ?? definition.name,
    levels: levelsOf(definition),
    resources: (definition.resource ?? []).map((name) => ({
      name,
      href: pages.get(name),
    })),
    description: hl7Links(release, definition.description ?? ""),
    affectsState: definition.affectsState === true,
    hl7: hl7Operation(release, definition),
    raw: `${release.rawUrl}/OperationDefinition/${definition.id}.json`,
    parameters: (definition.parameter ?? []).map((p) =>
      parameter(release, p, pages),
    ),
  };
}

const byCode = (a, b) => a.code.localeCompare(b.code);

/** The operations invoked on `type` or its instances. */
function operationsFor(release, type, definitions, pages) {
  return definitions
    .filter(
      (d) => (d.type === true || d.instance === true) && definedOn(d, type),
    )
    .map((d) => operation(release, d, pages))
    .sort(byCode);
}

function systemData(release, server, definitions, pages, resources) {
  const { capabilities, rest } = server;
  return {
    release: releaseData(release),
    fhirVersion: capabilities.fhirVersion,
    formats: capabilities.format ?? [],
    cors: rest.security?.cors === true,
    interactions: (rest.interaction ?? []).map((i) => i.code),
    operations: definitions
      .filter((d) => d.system === true)
      .map((d) => operation(release, d, pages))
      .sort(byCode),
    resourceTypes: rest.resource?.length ?? 0,
    resources,
    raw: `${release.rawUrl}/metadata.json`,
  };
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

// JSON.stringify produces a double-quoted string with the same escaping
// rules YAML uses for double-quoted scalars.
const yamlString = (v) => JSON.stringify(v ?? "");

const GENERATED =
  "{/* Generated by scripts/generate/fhir.mjs. Do not edit. */}";

const KIND_LABEL = {
  resource: "resource",
  "complex-type": "data type",
  "primitive-type": "data type",
};

/** `[text](url)` -> `text`, scanning rather than with a backtracking regex. */
function stripLinks(text) {
  let result = "";
  let index = 0;
  while (index < text.length) {
    const open = text.indexOf("[", index);
    const close = open === -1 ? -1 : text.indexOf("](", open);
    const end = close === -1 ? -1 : text.indexOf(")", close);
    if (end === -1) break;
    result += text.slice(index, open) + text.slice(open + 1, close);
    index = end + 1;
  }
  return result + text.slice(index);
}

function metaDescription(release, sd, definition) {
  const kind = KIND_LABEL[sd.kind];
  const raw = stripLinks(definition);
  const body = raw.replace(/\s+/g, " ").trim();
  const prefix = `${sd.name} (FHIR ${release.name} ${kind}): `;
  const budget = 155 - prefix.length;
  const text =
    body.length > budget ? `${body.slice(0, budget - 1).trimEnd()}…` : body;
  return `${prefix}${text}`;
}

function page(release, sd, data) {
  const isResource = sd.kind === "resource";
  const kindTitle = isResource ? "Resource" : "Data Type";
  const description = metaDescription(release, sd, data.definition);
  const href = pageHref(release, sd.name, sd.kind);
  const canonical = `https://haste.health${href}`;
  const sections = [];
  if (isResource) {
    sections.push(`## Search parameters\n\n<SearchParameters data={data} />\n`);
  }
  if (data.operations?.length > 0) {
    sections.push(
      `## Operations\n\n<Operations operations={data.operations} type=${yamlString(sd.name)} />\n`,
    );
  }

  return `---
id: ${sd.name}
slug: ${slug(href)}
title: ${sd.name}
description: ${yamlString(description)}
hide_table_of_contents: true
tags:
  - fhir
  - Fast Healthcare Interoperability Resources
  - hl7
  - healthcare it
  - interoperability
  - ${sd.name}
---

${GENERATED}

import { ModelHeader, ElementTree, Operations, SearchParameters } from '@site/src/components/FhirModel';
import data from '@site/src/fhir-model/${release.id}/${sd.name}.json';

<head>
  <title>${sd.name} — FHIR ${release.name} ${kindTitle} Reference | Haste Health</title>
  <meta name="keywords" content="${sd.name}, FHIR ${sd.name}, FHIR ${release.name}, HL7 FHIR, fhir, hl7, interoperability, healthcare, clinical data repository" />
  <link rel="canonical" href="${canonical}" />
  <script type="application/ld+json">
    {JSON.stringify({
      '@context': 'https://schema.org/',
      '@type': 'DefinedTerm',
      name: ${yamlString(sd.name)},
      description: ${yamlString(description)},
      url: ${yamlString(canonical)},
      inDefinedTermSet: {
        '@type': 'DefinedTermSet',
        name: 'FHIR ${release.name} ${kindTitle} Reference',
        publisher: {
          '@type': 'Organization',
          name: 'Haste Health',
          url: 'https://haste.health',
        },
      },
    })}
  </script>
</head>

# ${sd.name}

<ModelHeader data={data} />

## Structure

<ElementTree data={data} />
${sections.map((section) => `\n${section}`).join("")}`;
}

function systemPage(release, data) {
  const description = `What the Haste Health FHIR ${release.name} server offers at the system level: the interactions on the base URL, the system-level operations and the operations each resource type supports.`;
  const href = systemHref(release);
  const canonical = `https://haste.health${href}`;
  return `---
id: system
slug: ${slug(href)}
title: System-level API
sidebar_label: System
sidebar_position: 2
description: ${yamlString(description)}
hide_table_of_contents: true
tags:
  - fhir
  - hl7
  - interoperability
  - CapabilityStatement
---

${GENERATED}

import { OperationIndex, Operations, SystemHeader, SystemInteractions } from '@site/src/components/FhirModel';
import data from '@site/src/fhir-model/${release.id}/system.json';

<head>
  <title>System-level API — FHIR ${release.name} Reference | Haste Health</title>
  <link rel="canonical" href="${canonical}" />
</head>

# System-level API

<SystemHeader data={data} />

## Interactions

<SystemInteractions data={data} />

## Operations

<Operations operations={data.operations} />

## Operations by resource type

<OperationIndex data={data} />
`;
}

function generate(release) {
  const artifacts = loadArtifacts(release);
  const metadata = loadHl7Metadata(release);
  const support = loadSupport(release);
  const server = loadServer(release);
  const served = new Set(
    (server.rest.resource ?? []).map((resource) => resource.type),
  );

  const structureDefinitions = artifacts.filter(
    ({ resource }) =>
      resource.resourceType === "StructureDefinition" &&
      resource.derivation !== "constraint" &&
      ["resource", "complex-type", "primitive-type"].includes(resource.kind) &&
      // Of the resource types, the abstract ones and those a project serves.
      (resource.kind !== "resource" ||
        resource.abstract === true ||
        served.has(resource.name)),
  );
  const parameters = artifacts
    .map(({ resource }) => resource)
    .filter((r) => r.resourceType === "SearchParameter");

  const pages = new Map(
    structureDefinitions.map(({ resource: sd }) => [
      sd.name,
      pageHref(release, sd.name, sd.kind),
    ]),
  );

  const common = parameters
    .filter(
      (p) => p.base.includes("Resource") || p.base.includes("DomainResource"),
    )
    .filter((p) => p.expression)
    .map((p) => ({
      code: p.code,
      type: p.type,
      description: hl7Links(release, p.description ?? ""),
    }))
    .sort((a, b) => a.code.localeCompare(b.code));

  const index = [];
  const resourceOperations = [];

  for (const { resource: sd, source } of structureDefinitions) {
    const meta = metadata.get(sd.url) ?? {};
    const resourceSupport = support.get(sd.name);
    const isResource = sd.kind === "resource";
    const data = {
      release: releaseData(release),
      name: sd.name,
      kind: sd.kind,
      url: sd.url,
      source,
      definition: hl7Links(
        release,
        sd.snapshot.element[0]?.definition ?? sd.description ?? "",
      ),
      ...meta,
      hl7: hl7Link(release, sd, source),
      raw: `${release.rawUrl}/${sd.name}.json`,
      elements: elements(sd, pages),
      ...(isResource && {
        searchParameters: searchParameters(
          release,
          sd.name,
          parameters,
          resourceSupport,
        ),
        commonParameters: common,
        coverage: coverage(resourceSupport),
        operations: operationsFor(
          release,
          sd.name,
          server.definitions,
          pages,
        ),
      }),
    };

    writeJson(`${release.data}/${sd.name}.json`, data);
    writeFile(
      `${release.docs}/model/${collection(sd.kind)}/${sd.name}.mdx`,
      page(release, sd, data),
    );
    writeJson(`${release.raw}/${sd.name}.json`, sd, { pretty: true });

    if (isResource && data.operations.length > 0) {
      resourceOperations.push({
        name: sd.name,
        href: pages.get(sd.name),
        operations: data.operations.map(({ code, levels }) => ({
          code,
          levels: levels.filter((level) => level !== "system"),
        })),
      });
    }

    index.push({
      name: sd.name,
      kind: sd.kind,
      source,
      href: pages.get(sd.name),
      short: sd.snapshot.element[0]?.short ?? "",
      ...(meta.category && { category: meta.category }),
      ...(meta.maturity !== undefined && { maturity: meta.maturity }),
      ...(meta.status && { status: meta.status }),
      ...(isResource && {
        searchParameters: data.searchParameters.length,
        operations: data.operations.length,
        ...(resourceSupport && { overall: resourceSupport.overall }),
      }),
    });
  }

  index.sort((a, b) => a.name.localeCompare(b.name));
  writeJson(`${release.data}/index.json`, index);

  const system = systemData(
    release,
    server,
    server.definitions,
    pages,
    resourceOperations,
  );
  writeJson(`${release.data}/system.json`, system);
  writeFile(`${release.docs}/system.mdx`, systemPage(release, system));

  const names = new Set(index.map((entry) => entry.name));
  removeStale(
    `${release.docs}/model/resources`,
    ".mdx",
    new Set([...names, "index"]),
  );
  removeStale(
    `${release.docs}/model/types`,
    ".mdx",
    new Set([...names, "index"]),
  );
  removeStale(release.data, ".json", new Set([...names, "index", "system"]));
  removeStale(release.raw, ".json", new Set([...names, "metadata"]));

  const resources = index.filter((e) => e.kind === "resource").length;
  return `${release.name}: ${resources} resources (${resourceOperations.length} with operations), ${index.length - resources} data types and the system page (${system.interactions.length} interactions, ${system.operations.length} operations)`;
}

export async function run() {
  return `Wrote ${RELEASES.map(generate).join("; ")}`;
}
