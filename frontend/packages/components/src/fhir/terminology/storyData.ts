/** What the terminology editors' stories show, and a server that answers them. */
import { walk } from "./codeSystem";
import type { TerminologyServer } from "./server";
import type {
  CodeSystem,
  ComposeRule,
  Concept,
  ExpansionContains,
  ValueSet,
} from "./types";
import { rulesOf } from "./valueSet";

const PROPERTIES = "http://hl7.org/fhir/concept-properties#";

/** A clinic's kinds of visit: concepts under concepts, with properties of their own. */
export const VISIT_TYPES: CodeSystem = {
  resourceType: "CodeSystem",
  url: "http://example.org/fhir/CodeSystem/visit-type",
  version: "2.1.0",
  name: "VisitType",
  title: "Visit types",
  status: "active",
  publisher: "Example Health",
  description: "The kinds of visit a clinic schedules.",
  caseSensitive: true,
  hierarchyMeaning: "is-a",
  content: "complete",
  count: 11,
  property: [
    {
      code: "notSelectable",
      uri: `${PROPERTIES}notSelectable`,
      description: "The concept groups others and is not chosen",
      type: "boolean",
    },
    {
      code: "status",
      uri: `${PROPERTIES}status`,
      description: "Whether the concept is active, retired or deprecated",
      type: "code",
    },
    {
      code: "minutes",
      description: "How long the visit is scheduled for",
      type: "integer",
    },
  ],
  concept: [
    {
      code: "in-person",
      display: "In person",
      definition: "The patient is seen at the clinic.",
      property: [{ code: "notSelectable", valueBoolean: true }],
      concept: [
        {
          code: "new-patient",
          display: "New patient visit",
          definition: "The first visit of a patient the clinic has not seen.",
          designation: [
            { language: "es", value: "Visita de paciente nuevo" },
            { language: "fr", value: "Première consultation" },
          ],
          property: [{ code: "minutes", valueInteger: 40 }],
        },
        {
          code: "follow-up",
          display: "Follow-up visit",
          designation: [{ language: "es", value: "Visita de seguimiento" }],
          property: [{ code: "minutes", valueInteger: 20 }],
        },
        {
          code: "procedure",
          display: "Procedure visit",
          property: [{ code: "minutes", valueInteger: 60 }],
          concept: [
            {
              code: "minor-procedure",
              display: "Minor procedure",
              property: [{ code: "minutes", valueInteger: 30 }],
            },
            {
              code: "infusion",
              display: "Infusion",
              property: [{ code: "minutes", valueInteger: 120 }],
            },
          ],
        },
      ],
    },
    {
      code: "virtual",
      display: "Virtual",
      definition: "The patient is seen without coming to the clinic.",
      property: [{ code: "notSelectable", valueBoolean: true }],
      concept: [
        {
          code: "video",
          display: "Video visit",
          property: [{ code: "minutes", valueInteger: 20 }],
        },
        {
          code: "phone",
          display: "Phone visit",
          property: [{ code: "minutes", valueInteger: 10 }],
        },
        {
          code: "e-visit",
          display: "E-visit",
          definition: "Messages exchanged over a day or more.",
          property: [{ code: "status", valueCode: "deprecated" }],
        },
      ],
    },
    {
      code: "home",
      display: "Home visit",
      property: [{ code: "minutes", valueInteger: 60 }],
    },
  ],
};

/** A code system with what the editor finds wrong in one. */
export const WITH_PROBLEMS: CodeSystem = {
  resourceType: "CodeSystem",
  name: "visit types",
  status: "draft",
  content: "complete",
  count: 2,
  property: [
    { code: "minutes", type: "integer" },
    { code: "minutes", type: "string" },
  ],
  concept: [
    { code: "video", display: "Video visit" },
    {
      code: "phone",
      display: "Phone visit",
      designation: [{ language: "es", value: "" }],
      property: [{ code: "urgent", valueBoolean: true }],
      concept: [{ code: "video", display: "Video, again" }, { code: "" }],
    },
  ],
};

const GENDER: CodeSystem = {
  resourceType: "CodeSystem",
  url: "http://hl7.org/fhir/administrative-gender",
  name: "AdministrativeGender",
  status: "active",
  caseSensitive: true,
  content: "complete",
  concept: [
    { code: "male", display: "Male" },
    { code: "female", display: "Female" },
    { code: "other", display: "Other" },
    { code: "unknown", display: "Unknown" },
  ],
};

/** As a project holds a code system it has no codes of. */
const SNOMED: CodeSystem = {
  resourceType: "CodeSystem",
  url: "http://snomed.info/sct",
  name: "SNOMED_CT",
  status: "active",
  content: "not-present",
};

const HELD = [VISIT_TYPES, GENDER, SNOMED];

/** The visits a patient can book for themselves. */
export const BOOKABLE_VISITS: ValueSet = {
  resourceType: "ValueSet",
  url: "http://example.org/fhir/ValueSet/bookable-visits",
  version: "1.0.0",
  name: "BookableVisits",
  title: "Bookable visits",
  status: "draft",
  description: "The kinds of visit a patient can book online.",
  compose: {
    include: [
      {
        system: VISIT_TYPES.url,
        filter: [{ property: "concept", op: "is-a", value: "in-person" }],
      },
      {
        system: VISIT_TYPES.url,
        concept: [{ code: "video" }, { code: "phone", display: "Call" }],
      },
    ],
    exclude: [
      {
        system: VISIT_TYPES.url,
        filter: [{ property: "concept", op: "is-a", value: "procedure" }],
      },
      { system: VISIT_TYPES.url, concept: [{ code: "in-person" }] },
    ],
  },
};

export const BOOKABLE_CHECKS = [
  { id: "1", system: VISIT_TYPES.url, code: "new-patient", expect: "in" },
  { id: "2", system: VISIT_TYPES.url, code: "video", expect: "in" },
  { id: "3", system: VISIT_TYPES.url, code: "infusion", expect: "out" },
  { id: "4", code: "e-visit", expect: "out" },
] as const;

/** A value set that draws on a code system the project has no codes of. */
export const DIABETES: ValueSet = {
  resourceType: "ValueSet",
  url: "http://example.org/fhir/ValueSet/diabetes",
  name: "Diabetes",
  title: "Diabetes diagnoses",
  status: "draft",
  compose: {
    include: [
      {
        system: SNOMED.url,
        filter: [{ property: "concept", op: "is-a", value: "73211009" }],
      },
    ],
  },
};

/** The concept with `code`, and every one below it. */
function under(codeSystem: CodeSystem, code: string, self: boolean): Concept[] {
  for (const { concept } of walk(codeSystem.concept)) {
    if (concept.code !== code) continue;
    const below = [...walk(concept.concept)].map((found) => found.concept);
    return self ? [concept, ...below] : below;
  }
  return [];
}

/** The concepts of its code system a rule selects. */
function selected(rule: ComposeRule, filters: boolean): ExpansionContains[] {
  if (rule.valueSet) throw new Error("ValueSet could not be resolved");
  const codeSystem = HELD.find((held) => held.url === rule.system);
  if (!codeSystem) throw new Error(`CodeSystem ${rule.system} was not found`);
  if (codeSystem.content === "not-present") {
    throw new Error("CodeSystem content is 'not-present'");
  }
  let concepts = [...walk(codeSystem.concept)].map((found) => found.concept);
  if (rule.concept) {
    const listed = new Map(rule.concept.map((one) => [one.code, one.display]));
    concepts = concepts
      .filter((concept) => listed.has(concept.code))
      .map((concept) => ({
        ...concept,
        display: listed.get(concept.code) ?? concept.display,
      }));
  }
  for (const filter of filters ? (rule.filter ?? []) : []) {
    if (filter.op !== "is-a" && filter.op !== "descendent-of") {
      throw new Error(`The filter operator ${filter.op} is not supported`);
    }
    const kept = new Set(
      under(codeSystem, filter.value, filter.op === "is-a").map(
        (concept) => concept.code,
      ),
    );
    concepts = concepts.filter((concept) => kept.has(concept.code));
  }
  return concepts.map((concept) => ({
    system: codeSystem.url,
    code: concept.code,
    display: concept.display,
  }));
}

/**
 * Stands in for a server's terminology. With `complete` cleared it expands as
 * a server does that applies no filters and no exclusions.
 */
export function cannedServer(complete: boolean): TerminologyServer {
  return {
    expand: async (valueSet) => {
      const out = new Set(
        (complete ? rulesOf(valueSet, "exclude") : [])
          .flatMap((rule) => selected(rule, true))
          .map((entry) => `${entry.system}|${entry.code}`),
      );
      const seen = new Set<string>();
      const contains = rulesOf(valueSet, "include")
        .flatMap((rule) => selected(rule, complete))
        .filter((entry) => {
          const key = `${entry.system}|${entry.code}`;
          if (out.has(key) || seen.has(key)) return false;
          seen.add(key);
          return true;
        });
      return {
        ...valueSet,
        expansion: { timestamp: "2026-01-01T00:00:00Z", contains },
      };
    },
    codeSystem: async (url) => HELD.find((held) => held.url === url),
    lookup: async (type, text) =>
      type === "CodeSystem"
        ? HELD.filter((held) =>
            held.name?.toLowerCase().startsWith(text.toLowerCase()),
          ).map((held) => ({ url: held.url as string, label: held.title }))
        : [],
  };
}
