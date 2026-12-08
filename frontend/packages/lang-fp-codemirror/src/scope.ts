/**
 * What an editor knows about the expressions it holds: the type they are evaluated
 * against, the `%variables` they may read, the FHIR types they navigate and the
 * functions they may call.
 *
 * It is held in the {@link fhirpathScope} facet, so it can be layered (an editor's
 * own variables over a shared base) and changed at runtime by reconfiguring a
 * `Compartment` that holds it, without recreating the editor.
 */
import { EditorState, Facet } from "@codemirror/state";

import { FHIRPathFunction, FHIRPATH_FUNCTIONS } from "./functions.js";

/** The type of an expression, of a variable or of a member of either. */
export type FHIRPathType =
  /**
   * A FHIR type, as `Patient`, `HumanName` or `string`, or a FHIRPath system type,
   * as `System.String`. Its elements come from the scope's {@link FHIRTypeProvider}.
   */
  | {
      kind: "fhir";
      name: string;
      /** For a `Reference`, the resource types it may point to: what `resolve()` yields. */
      targets?: readonly string[];
    }
  /** A structure described in place, such as `%request` or `%principal`. */
  | {
      kind: "object";
      /** Shown beside a member of this type, as `Request`. */
      name?: string;
      members: Readonly<Record<string, FHIRPathMember>>;
    }
  /** One of several types, as a choice element (`value[x]`) or `resolve()`. */
  | { kind: "union"; types: readonly FHIRPathType[] }
  /** A value of any type: no element is offered after it, and none is flagged. */
  | { kind: "any" };

/** A `%variable`, or a member of an {@link FHIRPathType} `object`. */
export interface FHIRPathMember {
  /** Its type. Left out, nothing is known of what follows it. */
  type?: FHIRPathType;
  /** Whether it can hold more than one value. */
  many?: boolean;
  /** Short text beside its name in completions. Defaults to its type. */
  detail?: string;
  /** What it is, for the completion info panel and the hover tooltip. */
  documentation?: string;
  /**
   * The values it takes, offered in a string compared with it:
   * `%request.type = '|'`.
   */
  values?: readonly string[];
  /**
   * Set when it exists but cannot be read where the expression is: why not. It is
   * not offered, and reading it is an error with this message.
   */
  unavailable?: string;
}

/** One element of a FHIR type, as a {@link FHIRTypeProvider} describes it. */
export interface FHIRPathElement {
  /** The element's name; a choice element is named without `[x]`, as `value`. */
  name: string;
  /**
   * Its types, as names the provider resolves again: `HumanName`, `string`, or a
   * backbone element's path such as `Patient.contact`. A choice element has several.
   */
  types: readonly string[];
  /** Whether it can repeat. */
  many: boolean;
  /** Its short description. */
  documentation?: string;
  /** For a `Reference`, the resource types it may point to. */
  targets?: readonly string[];
}

type MaybePromise<T> = T | Promise<T>;

/**
 * Where the elements of FHIR types come from. Implement it over whatever describes
 * the types: generated metadata, StructureDefinitions fetched from a server, or a
 * fixed list in a test.
 */
export interface FHIRTypeProvider {
  /**
   * The elements of `type`, a FHIR type name or a backbone element's path. `undefined`
   * when the type is not known, which keeps elements after it from being flagged.
   */
  elements(type: string): MaybePromise<readonly FHIRPathElement[] | undefined>;
  /** Resource type names, offered as `Patient` in `Patient.name` and as type names. */
  resourceTypes?(): MaybePromise<readonly string[]>;
  /** Other type names `ofType()`, `is` and `as` accept, such as `Quantity`. */
  dataTypes?(): MaybePromise<readonly string[]>;
}

/** What an expression may read. Each field is optional; see {@link fhirpathScope}. */
export interface FHIRPathScope {
  /**
   * The input the expression is evaluated against: what a bare element name and
   * `$this` read at the top level.
   */
  focus?: FHIRPathType;
  /**
   * `%name` variables by name, without the `%`. When any scope declares variables,
   * a `%name` that is none of them nor an environment variable is an error, as it
   * is on the server.
   */
  variables?: Readonly<Record<string, FHIRPathMember>>;
  /** Describes the FHIR types the expression navigates. */
  types?: FHIRTypeProvider;
  /** The functions offered and checked. Defaults to {@link FHIRPATH_FUNCTIONS}. */
  functions?: readonly FHIRPathFunction[];
  /**
   * Whether the environment variables every evaluation has (`%sct`, `%loinc`,
   * `%ucum`, `%vs-[name]`, `%ext-[name]`) are offered and accepted. Defaults to true.
   */
  environment?: boolean;
}

/** All the {@link FHIRPathScope} values in a state, combined. */
export interface ResolvedFHIRPathScope {
  focus?: FHIRPathType;
  /** `undefined` when no scope declares variables, so any `%name` is accepted. */
  variables?: Readonly<Record<string, FHIRPathMember>>;
  types?: FHIRTypeProvider;
  functions: readonly FHIRPathFunction[];
  functionsByName: ReadonlyMap<string, FHIRPathFunction>;
  environment: boolean;
}

/**
 * The scope of the FHIRPath in an editor, standalone or inside an x-fhir-query's
 * `{{ }}`. Several values combine in order: a later `focus`, `types`, `functions` or
 * `environment` replaces an earlier one, and `variables` merge, a later one of the
 * same name winning.
 *
 * Put it in a `Compartment` to change it at runtime:
 *
 * ```ts
 * const scope = new Compartment();
 * const view = new EditorView({ extensions: [fhirpath(), scope.of(fhirpathScope.of(a))] });
 * view.dispatch({ effects: scope.reconfigure(fhirpathScope.of(b)) });
 * ```
 */
export const fhirpathScope = Facet.define<FHIRPathScope, ResolvedFHIRPathScope>(
  {
    combine(values) {
      let focus: FHIRPathType | undefined;
      let variables: Record<string, FHIRPathMember> | undefined;
      let types: FHIRTypeProvider | undefined;
      let functions: readonly FHIRPathFunction[] = FHIRPATH_FUNCTIONS;
      let environment = true;
      for (const value of values) {
        if (value.focus !== undefined) focus = value.focus;
        if (value.variables !== undefined) {
          variables = { ...variables, ...value.variables };
        }
        if (value.types !== undefined) types = value.types;
        if (value.functions !== undefined) functions = value.functions;
        if (value.environment !== undefined) environment = value.environment;
      }
      return {
        focus,
        variables,
        types,
        functions,
        functionsByName: new Map(functions.map((f) => [f.name, f])),
        environment,
      };
    },
  },
);

/** The combined scope in `state`. */
export function getScope(state: EditorState): ResolvedFHIRPathScope {
  return state.facet(fhirpathScope);
}

/** A FHIR type by name, as `fhirType("Patient")`. */
export function fhirType(
  name: string,
  targets?: readonly string[],
): FHIRPathType {
  return targets ? { kind: "fhir", name, targets } : { kind: "fhir", name };
}

/** A structure described in place, as `%request`. */
export function objectType(
  members: Readonly<Record<string, FHIRPathMember>>,
  name?: string,
): FHIRPathType {
  return name ? { kind: "object", name, members } : { kind: "object", members };
}

/** One of `types`; a single type stands for itself. */
export function unionType(types: readonly FHIRPathType[]): FHIRPathType {
  const flat = types.flatMap((type) =>
    type.kind === "union" ? type.types : [type],
  );
  if (flat.some((type) => type.kind === "any")) return ANY;
  const unique: FHIRPathType[] = [];
  for (const type of flat) {
    const index = unique.findIndex((other) => sameType(type, other));
    if (index === -1) unique.push(type);
    else unique[index] = mergeTargets(unique[index], type);
  }
  return unique.length === 1 ? unique[0] : { kind: "union", types: unique };
}

/** A value of any type. */
export const ANY: FHIRPathType = { kind: "any" };

function sameType(a: FHIRPathType, b: FHIRPathType): boolean {
  if (a.kind === "fhir" && b.kind === "fhir") return a.name === b.name;
  return a === b;
}

/**
 * Two references as one, pointing to what either does. A reference whose targets
 * are not known keeps them unknown.
 */
function mergeTargets(a: FHIRPathType, b: FHIRPathType): FHIRPathType {
  if (a.kind !== "fhir" || b.kind !== "fhir") return a;
  if (!a.targets || !b.targets) return { kind: "fhir", name: a.name };
  return fhirType(a.name, [...new Set([...a.targets, ...b.targets])]);
}

/** FHIRPath's own types, as `ofType()`, `is` and `as` name them. */
export const SYSTEM_TYPES = [
  "Boolean",
  "String",
  "Integer",
  "Decimal",
  "Date",
  "DateTime",
  "Time",
  "Quantity",
] as const;

/** The FHIRPath system type `name`, as `System.String`. */
export function systemType(name: (typeof SYSTEM_TYPES)[number]): FHIRPathType {
  return { kind: "fhir", name: `System.${name}` };
}

/**
 * The environment variables every evaluation has, by name. `%vs-[name]` and
 * `%ext-[name]` are accepted too (written %`vs-name`, as `-` ends a plain name).
 */
export const FHIR_ENVIRONMENT_VARIABLES: Readonly<
  Record<string, FHIRPathMember>
> = {
  sct: {
    type: systemType("String"),
    documentation: "The SNOMED CT system URL, `http://snomed.info/sct`.",
  },
  loinc: {
    type: systemType("String"),
    documentation: "The LOINC system URL, `http://loinc.org`.",
  },
  ucum: {
    type: systemType("String"),
    documentation: "The UCUM system URL, `http://unitsofmeasure.org`.",
  },
};

/** Whether `name` (without `%`) is an environment variable. */
export function isEnvironmentVariable(name: string): boolean {
  return (
    name in FHIR_ENVIRONMENT_VARIABLES ||
    /^vs-./.test(name) ||
    /^ext-./.test(name)
  );
}

/** A short rendering of `type`, as completions and tooltips show it. */
export function typeLabel(type: FHIRPathType | undefined): string {
  if (!type) return "";
  switch (type.kind) {
    case "fhir": {
      if (type.name.startsWith("System.")) return type.name.slice(7);
      // A backbone element is named by its path.
      if (type.name.includes(".")) return "BackboneElement";
      if (type.name === "Reference" && type.targets?.length) {
        return `Reference(${type.targets.join(" | ")})`;
      }
      return type.name;
    }
    case "object":
      return type.name ?? "object";
    case "union": {
      const labels = type.types.map(typeLabel);
      return labels.length > 3
        ? `${labels.slice(0, 3).join(" | ")} | …`
        : labels.join(" | ");
    }
    case "any":
      return "any";
  }
}

/** A string as FHIRPath writes it: `'read'`, with `\` and `'` escaped. */
export function stringLiteral(value: string): string {
  return `'${value.replace(/\\/g, "\\\\").replace(/'/g, "\\'")}'`;
}

/**
 * The values of a member as a list, `'system' | 'type' | 'instance'`, cut short
 * with `…` after `limit` characters. Empty when it has none.
 */
export function valuesLabel(
  values: readonly string[] | undefined,
  limit = Infinity,
): string {
  if (!values?.length) return "";
  let label = "";
  for (const [index, value] of values.entries()) {
    const next = (index === 0 ? "" : " | ") + stringLiteral(value);
    if (index > 0 && label.length + next.length > limit) return `${label} | …`;
    label += next;
  }
  return label;
}

/**
 * The members of a structure that can be read where the expression is, as a list:
 * `type, level, id` for `%request`. Empty for any other type.
 */
export function membersLabel(type: FHIRPathType | undefined): string {
  if (type?.kind !== "object") return "";
  return Object.entries(type.members)
    .filter(([, member]) => !member.unavailable)
    .map(([name]) => name)
    .join(", ");
}
