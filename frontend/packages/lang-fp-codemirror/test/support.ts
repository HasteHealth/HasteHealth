import { CompletionContext } from "@codemirror/autocomplete";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import type { Extension } from "@codemirror/state";

import type {
  FHIRPathElement,
  FHIRPathScope,
  FHIRTypeProvider,
} from "../lib/index.js";
import {
  fhirpath,
  fhirpathCompletionSource,
  fhirpathDiagnostics,
  objectType,
} from "../lib/index.js";

const element = (
  name: string,
  types: string[],
  many = false,
  targets?: string[],
): FHIRPathElement => ({ name, types, many, targets });

/** A few FHIR types, enough to navigate. */
const ELEMENTS: Record<string, FHIRPathElement[]> = {
  Patient: [
    element("id", ["id"]),
    element("name", ["HumanName"], true),
    element("generalPractitioner", ["Reference"], true, [
      "Practitioner",
      "Organization",
    ]),
    element("contact", ["Patient.contact"], true),
    element("link", ["Reference"], true, ["Observation"]),
    element("anything", ["Reference"], false, ["Resource"]),
    element("contained", ["Resource"], true),
  ],
  "Patient.contact": [
    element("name", ["HumanName"]),
    element("gender", ["code"]),
  ],
  HumanName: [
    element("use", ["code"]),
    element("family", ["string"]),
    element("given", ["string"], true),
  ],
  Practitioner: [
    element("name", ["HumanName"], true),
    element("active", ["boolean"]),
  ],
  Organization: [element("name", ["string"]), element("active", ["boolean"])],
  Observation: [
    element("value", ["Quantity", "string"]),
    element("subject", ["Reference"], false, ["Patient"]),
  ],
  Quantity: [element("value", ["decimal"]), element("unit", ["string"])],
  Reference: [element("reference", ["string"]), element("display", ["string"])],
};

export const types: FHIRTypeProvider = {
  elements: (type) => ELEMENTS[type],
  resourceTypes: () => [
    "Observation",
    "Organization",
    "Patient",
    "Practitioner",
  ],
  dataTypes: () => ["HumanName", "Quantity", "Reference"],
};

export const principal = objectType(
  {
    user: { type: { kind: "fhir", name: "System.String" } },
    practitioner: { type: { kind: "fhir", name: "System.String" } },
  },
  "Principal",
);

/** A state holding `doc`, with the FHIRPath language and `scope`. */
export function stateOf(
  doc: string,
  scope: FHIRPathScope = {},
  extra: Extension = [],
) {
  const state = EditorState.create({
    doc,
    extensions: [fhirpath({ scope }), extra],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  return state;
}

/** The completion labels at `|` in `text`. */
export async function complete(
  text: string,
  scope: FHIRPathScope = {},
  explicit = false,
): Promise<{ labels: string[]; from: number } | null> {
  const pos = text.indexOf("|");
  const doc = text.slice(0, pos) + text.slice(pos + 1);
  const state = stateOf(doc, scope);
  const result = await fhirpathCompletionSource(
    new CompletionContext(state, pos, explicit),
  );
  return result
    ? { labels: result.options.map((o) => o.label), from: result.from }
    : null;
}

/** The diagnostics for `doc`, as `severity: message` strings. */
export async function lint(
  doc: string,
  scope: FHIRPathScope = {},
): Promise<string[]> {
  const diagnostics = await fhirpathDiagnostics(stateOf(doc, scope));
  return diagnostics.map((d) => `${d.severity}: ${d.message}`);
}
