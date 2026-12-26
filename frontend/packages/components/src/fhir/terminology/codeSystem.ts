/**
 * What a CodeSystem is, apart from how it is drawn: its concepts as a tree, the
 * properties they carry, and what is wrong with it as it stands.
 *
 * A concept is addressed by its path, the index at each level down to it, so
 * that a concept with no code yet, or with a code another one has, can still
 * be edited.
 */
import type { ImportedRow } from "./import";
import type {
  CodeSystem,
  Concept,
  ConceptProperty,
  Problem,
  PropertyDefinition,
  PropertyType,
} from "./types";

export type Path = readonly number[];

/** Where the concept at `path` is among its siblings. */
export const placeOf = (path: Path): number => path.at(-1) as number;

/** A path as the key of its row: `0.2.1`. */
export function keyOf(path: Path): string {
  return path.join(".");
}

export function pathOf(key: string): Path {
  return key === "" ? [] : key.split(".").map(Number);
}

export function conceptAt(
  concepts: readonly Concept[] | undefined,
  path: Path,
): Concept | undefined {
  let found: Concept | undefined;
  let level = concepts;
  for (const index of path) {
    found = level?.[index];
    level = found?.concept;
  }
  return found;
}

/** Every concept with its path, a concept before the ones below it. */
export function* walk(
  concepts: readonly Concept[] | undefined,
  parent: Path = [],
): Generator<{ concept: Concept; path: Path }> {
  for (const [index, concept] of (concepts ?? []).entries()) {
    const path = [...parent, index];
    yield { concept, path };
    yield* walk(concept.concept, path);
  }
}

/** A concept's code: a resource that is not valid may hold one with none. */
export function codeOf(concept: Concept): string {
  return concept.code ?? "";
}

export function countConcepts(concepts: readonly Concept[] | undefined) {
  let count = 0;
  for (const concept of concepts ?? []) {
    count += 1 + countConcepts(concept.concept);
  }
  return count;
}

/** The concepts with the children of `parent` as `edit` leaves them. */
function editChildren(
  concepts: readonly Concept[],
  parent: Path,
  edit: (children: readonly Concept[]) => Concept[],
): Concept[] {
  if (parent.length === 0) return edit(concepts);
  const [head, ...rest] = parent;
  return concepts.map((concept, index) => {
    if (index !== head) return concept;
    const children = editChildren(concept.concept ?? [], rest, edit);
    const next = { ...concept };
    delete next.concept;
    // The concepts below come last, as a concept is written.
    return children.length > 0 ? { ...next, concept: children } : next;
  });
}

/** The code system with `concepts`, and the count that goes with them. */
function withConcepts(codeSystem: CodeSystem, concepts: Concept[]): CodeSystem {
  const next: CodeSystem = { ...codeSystem, concept: concepts };
  if (concepts.length === 0) delete next.concept;
  // A complete code system says how many concepts it defines: all of these.
  // One that is not says how many there are in all, which is its author's to
  // say, unless what it says is how many are here: then it still is.
  if (
    next.content === "complete" ||
    codeSystem.count === countConcepts(codeSystem.concept)
  ) {
    next.count = countConcepts(concepts);
  }
  return next;
}

/** The code system with its content said to be `content`. */
export function withContent(
  codeSystem: CodeSystem,
  content: string,
): CodeSystem {
  const next: CodeSystem = { ...codeSystem, content };
  if (content === "") delete next.content;
  if (content === "complete") next.count = countConcepts(codeSystem.concept);
  if (content !== "supplement") delete next.supplements;
  return next;
}

/** An edit, and the concept to show selected after it. */
export interface Edit {
  codeSystem: CodeSystem;
  selected?: Path;
}

/** `value` without what a patch set to nothing: `undefined`, `""` or `[]`. */
function compact<T extends object>(value: T, patch: object): T {
  const next = { ...value, ...patch } as Record<string, unknown>;
  for (const [key, set] of Object.entries(patch)) {
    const empty =
      set === undefined || set === "" || (Array.isArray(set) && !set.length);
    // A concept keeps its code, even while it is being typed.
    if (empty && key !== "code") delete next[key];
  }
  return next as T;
}

export function setConcept(
  codeSystem: CodeSystem,
  path: Path,
  patch: Partial<Concept>,
): CodeSystem {
  const index = placeOf(path);
  return withConcepts(
    codeSystem,
    editChildren(codeSystem.concept ?? [], path.slice(0, -1), (children) =>
      children.map((concept, at) =>
        at === index ? compact(concept, patch) : concept,
      ),
    ),
  );
}

/** A code no concept has yet: `base`, or `base-2`, `base-3`. */
export function freeCode(
  concepts: readonly Concept[] | undefined,
  base = "new-code",
): string {
  const taken = new Set<string>();
  for (const { concept } of walk(concepts)) taken.add(codeOf(concept));
  if (!taken.has(base)) return base;
  let suffix = 2;
  while (taken.has(`${base}-${suffix}`)) suffix++;
  return `${base}-${suffix}`;
}

/** Adds a concept under `parent`, at `index` or after its last child. */
export function addConcept(
  codeSystem: CodeSystem,
  parent: Path,
  index?: number,
  concept?: Concept,
): Edit {
  const added = concept ?? { code: freeCode(codeSystem.concept) };
  let at = 0;
  const concepts = editChildren(
    codeSystem.concept ?? [],
    parent,
    (children) => {
      at = index ?? children.length;
      return [...children.slice(0, at), added, ...children.slice(at)];
    },
  );
  return {
    codeSystem: withConcepts(codeSystem, concepts),
    selected: [...parent, at],
  };
}

/** Removes a concept and the ones below it. */
export function removeConcept(codeSystem: CodeSystem, path: Path): Edit {
  const parent = path.slice(0, -1);
  const index = placeOf(path);
  let left = 0;
  const concepts = editChildren(
    codeSystem.concept ?? [],
    parent,
    (children) => {
      left = children.length - 1;
      return children.filter((_, at) => at !== index);
    },
  );
  // What takes its place, the one before it, or what held it.
  let selected: Path | undefined = [...parent, Math.min(index, left - 1)];
  if (left === 0) selected = parent.length > 0 ? parent : undefined;
  return { codeSystem: withConcepts(codeSystem, concepts), selected };
}

/** Moves a concept one place up (`-1`) or down (`1`) among its siblings. */
export function moveConcept(
  codeSystem: CodeSystem,
  path: Path,
  delta: -1 | 1,
): Edit {
  const parent = path.slice(0, -1);
  const index = placeOf(path);
  let moved = index;
  const concepts = editChildren(
    codeSystem.concept ?? [],
    parent,
    (children) => {
      const to = index + delta;
      if (to < 0 || to >= children.length) return children.slice();
      const next = children.slice();
      [next[index], next[to]] = [next[to], next[index]];
      moved = to;
      return next;
    },
  );
  return {
    codeSystem: withConcepts(codeSystem, concepts),
    selected: [...parent, moved],
  };
}

/** Puts a concept under the sibling before it, after that one's children. */
export function indentConcept(codeSystem: CodeSystem, path: Path): Edit {
  const parent = path.slice(0, -1);
  const index = placeOf(path);
  const concept = conceptAt(codeSystem.concept, path);
  if (index === 0 || !concept) return { codeSystem, selected: path };
  const removed = removeConcept(codeSystem, path).codeSystem;
  return addConcept(removed, [...parent, index - 1], undefined, concept);
}

/** Puts a concept beside what holds it, just after it. */
export function outdentConcept(codeSystem: CodeSystem, path: Path): Edit {
  const concept = conceptAt(codeSystem.concept, path);
  if (path.length < 2 || !concept) return { codeSystem, selected: path };
  const holder = path.slice(0, -1);
  const removed = removeConcept(codeSystem, path).codeSystem;
  return addConcept(removed, holder.slice(0, -1), placeOf(holder) + 1, concept);
}

/** A row of the concept table. */
export interface ConceptRow {
  key: string;
  path: Path;
  concept: Concept;
  depth: number;
  /** How many concepts are directly below it. */
  children: number;
  expanded: boolean;
  /** The code of what holds it, shown when the table is flat. */
  parent?: string;
}

export interface RowOptions {
  /** The keys of the rows that are open. */
  expanded: ReadonlySet<string>;
  /** Every concept in one list, whatever holds it. */
  flat?: boolean;
  /** Text a concept's code, display or definition must contain. */
  query?: string;
  /**
   * The key of a row to show whatever is searched for: the one being edited,
   * which would otherwise go as soon as what is typed stops matching.
   */
  keep?: string;
}

function matches(concept: Concept, query: string): boolean {
  return (
    codeOf(concept).toLowerCase().includes(query) ||
    (concept.display ?? "").toLowerCase().includes(query) ||
    (concept.definition ?? "").toLowerCase().includes(query)
  );
}

function flatRows(
  concepts: readonly Concept[],
  query: string,
  keep: string | undefined,
): ConceptRow[] {
  const rows: ConceptRow[] = [];
  const codes = new Map<string, string>();
  for (const { concept, path } of walk(concepts)) {
    const key = keyOf(path);
    codes.set(key, codeOf(concept));
    if (query !== "" && key !== keep && !matches(concept, query)) continue;
    rows.push({
      key,
      path,
      concept,
      depth: 0,
      children: concept.concept?.length ?? 0,
      expanded: false,
      parent: codes.get(keyOf(path.slice(0, -1))),
    });
  }
  return rows;
}

/** The rows of a level and what is open below it; with a query, what matches. */
function treeRows(
  concepts: readonly Concept[],
  parent: Path,
  options: { expanded: ReadonlySet<string>; query: string; keep?: string },
): ConceptRow[] {
  const rows: ConceptRow[] = [];
  for (const [index, concept] of concepts.entries()) {
    const path = [...parent, index];
    const key = keyOf(path);
    const children = concept.concept ?? [];
    const searching = options.query !== "";
    // A search opens what holds a match.
    const open = searching || options.expanded.has(key);
    const below = open ? treeRows(children, path, options) : [];
    if (
      searching &&
      below.length === 0 &&
      key !== options.keep &&
      !matches(concept, options.query)
    ) {
      continue;
    }
    rows.push({
      key,
      path,
      concept,
      depth: parent.length,
      children: children.length,
      expanded: open && children.length > 0,
    });
    for (const row of below) rows.push(row);
  }
  return rows;
}

/** The rows of the concept table, top to bottom. */
export function conceptRows(
  concepts: readonly Concept[] | undefined,
  options: RowOptions,
): ConceptRow[] {
  const query = options.query?.trim().toLowerCase() ?? "";
  const { expanded, keep } = options;
  return options.flat
    ? flatRows(concepts ?? [], query, keep)
    : treeRows(concepts ?? [], [], { expanded, query, keep });
}

/** The keys of every concept that holds others: the tree fully open. */
export function allExpanded(
  concepts: readonly Concept[] | undefined,
): Set<string> {
  const keys = new Set<string>();
  for (const { concept, path } of walk(concepts)) {
    if (concept.concept?.length) keys.add(keyOf(path));
  }
  return keys;
}

/** The codes from the top down to each concept that holds others, by its key. */
function codePaths(concepts: readonly Concept[] | undefined) {
  const paths = new Map<string, string>();
  for (const { concept, path } of walk(concepts)) {
    if (!concept.concept?.length) continue;
    const above = paths.get(keyOf(path.slice(0, -1)));
    paths.set(
      keyOf(path),
      above === undefined ? codeOf(concept) : `${above}\n${codeOf(concept)}`,
    );
  }
  return paths;
}

/**
 * The rows that are open once the concepts have moved: a key is a concept's
 * place, which an edit that adds, removes or moves concepts changes, so the
 * open rows are found again by their codes.
 */
export function reopened(
  before: readonly Concept[] | undefined,
  after: readonly Concept[] | undefined,
  expanded: ReadonlySet<string>,
): Set<string> {
  const open = new Set<string>();
  for (const [key, codes] of codePaths(before)) {
    if (expanded.has(key)) open.add(codes);
  }
  const keys = new Set<string>();
  for (const [key, codes] of codePaths(after)) {
    if (open.has(codes)) keys.add(key);
  }
  return keys;
}

/** `open` with what holds each concept whose code is in `codes`, so they show. */
export function revealed(
  concepts: readonly Concept[] | undefined,
  codes: ReadonlySet<string>,
  open: ReadonlySet<string>,
): Set<string> {
  const keys = new Set(open);
  for (const { concept, path } of walk(concepts)) {
    if (!codes.has(concept.code)) continue;
    for (let depth = 1; depth < path.length; depth++) {
      keys.add(keyOf(path.slice(0, depth)));
    }
  }
  return keys;
}

export const PROPERTY_TYPES: readonly PropertyType[] = [
  "code",
  "Coding",
  "string",
  "integer",
  "boolean",
  "dateTime",
  "decimal",
];

/** The key a property's value is under: `valueBoolean`. */
export function valueKey(type: PropertyType): string {
  return `value${type.charAt(0).toUpperCase()}${type.slice(1)}`;
}

/** Where FHIR defines the properties any code system may use. */
const CONCEPT_PROPERTIES = "http://hl7.org/fhir/concept-properties#";

/**
 * The properties FHIR defines for any code system. R4 names five of them
 * (inactive, deprecated, notSelectable, parent, child) and R5 the rest; HL7's
 * own R4 code systems use `status` and the dates all the same, under these URIs.
 */
export const STANDARD_PROPERTIES: readonly PropertyDefinition[] = [
  ["status", "code", "Whether the concept is active, retired or deprecated"],
  ["inactive", "boolean", "The concept is not for current use"],
  ["notSelectable", "boolean", "The concept groups others and is not chosen"],
  ["deprecationDate", "dateTime", "When the concept was deprecated"],
  ["retirementDate", "dateTime", "When the concept was retired"],
  ["effectiveDate", "dateTime", "When the concept's status last changed"],
  ["parent", "code", "A concept this one is under"],
  ["child", "code", "A concept under this one"],
  ["partOf", "code", "A concept this one is a part of"],
  ["synonym", "code", "Another code for the same concept"],
  ["comment", "string", "More on how the concept is used or understood"],
  ["itemWeight", "decimal", "A number to compare or score the concept by"],
].map(([code, type, description]) => ({
  code,
  uri: `${CONCEPT_PROPERTIES}${code}`,
  description,
  type: type as PropertyType,
}));

/** What a property that FHIR defines is, whatever the code system calls it. */
function standardOf(definition: PropertyDefinition): string | undefined {
  if (definition.uri?.startsWith(CONCEPT_PROPERTIES)) {
    return definition.uri.slice(CONCEPT_PROPERTIES.length);
  }
  // A code system that gives no URI and uses FHIR's name means FHIR's property.
  return definition.uri === undefined &&
    STANDARD_PROPERTIES.some((one) => one.code === definition.code)
    ? definition.code
    : undefined;
}

/** The code system's property that is FHIR's `standard`, if it defines it. */
export function standardProperty(
  codeSystem: CodeSystem,
  standard: string,
): PropertyDefinition | undefined {
  return codeSystem.property?.find(
    (definition) => standardOf(definition) === standard,
  );
}

/**
 * The property by which the concepts say what each is under, in a code system
 * that does not put them under each other: HL7's terminology lists the
 * concepts of its larger code systems flat, each naming its parents.
 */
export function hierarchyProperty(
  codeSystem: CodeSystem,
): PropertyDefinition | undefined {
  if ((codeSystem.concept ?? []).some((concept) => concept.concept?.length)) {
    return undefined;
  }
  return (
    standardProperty(codeSystem, "parent") ??
    standardProperty(codeSystem, "child")
  );
}

const DATE = /^(?!0000)\d{4}(-(0[1-9]|1[0-2])(-(0[1-9]|[12]\d|3[01]))?)?$/;
const DAY = /^(?!0000)\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/;
const TIME =
  /^([01]\d|2[0-3]):[0-5]\d:([0-5]\d|60)(\.\d+)?(Z|[+-]((0\d|1[0-3]):[0-5]\d|14:00))$/;

/**
 * Whether `text` is a dateTime as FHIR writes one and the server reads it: a
 * year, a month or a day, or a day and a time to the second with its zone.
 */
export function isDateTime(text: string): boolean {
  const at = text.indexOf("T");
  if (at === -1) return DATE.test(text);
  return DAY.test(text.slice(0, at)) && TIME.test(text.slice(at + 1));
}

/** What a `status` property says of a concept no longer in use. */
const RETIRED = new Set(["retired", "inactive", "deprecated"]);

/** How a code system says a concept is no longer in use. */
interface Retirement {
  definition: PropertyDefinition;
  /** The value that says it. */
  value: unknown;
  /** The code system does not define the property yet. */
  added?: true;
}

/** FHIR's two properties that say it, the one used first where both can be. */
const RETIREMENTS = [
  { standard: "inactive", type: "boolean", value: true },
  { standard: "status", type: "code", value: "retired" },
] as const;

/**
 * How the code system says it: with the property it has for it, or with one
 * that is defined for it. A property is not defined under a code the code
 * system has given to another, which its values would be taken for: with both
 * codes taken there is no way, `undefined`.
 */
function retirementOf(codeSystem: CodeSystem): Retirement | undefined {
  for (const { standard, type, value } of RETIREMENTS) {
    const definition = standardProperty(codeSystem, standard);
    if (definition?.type === type) return { definition, value };
  }
  for (const { standard, value } of RETIREMENTS) {
    const definition = STANDARD_PROPERTIES.find((one) => one.code === standard);
    const taken = codeSystem.property?.some((one) => one.code === standard);
    if (definition && !taken) return { definition, value, added: true };
  }
  return undefined;
}

/** Whether a concept of the code system can be said to be no longer in use. */
export function canRetire(codeSystem: CodeSystem): boolean {
  return retirementOf(codeSystem) !== undefined;
}

/** Whether `property` is one of the code system's ways to say "no longer in use". */
function saysRetired(codeSystem: CodeSystem, property: ConceptProperty) {
  const value = valueOf(property);
  return (
    (value === true &&
      property.code === standardProperty(codeSystem, "inactive")?.code) ||
    (typeof value === "string" &&
      RETIRED.has(value) &&
      property.code === standardProperty(codeSystem, "status")?.code)
  );
}

/** Whether the code system says the concept is no longer in use. */
export function isRetired(codeSystem: CodeSystem, concept: Concept): boolean {
  return (concept.property ?? []).some((property) =>
    saysRetired(codeSystem, property),
  );
}

/**
 * Says the concept at `path` is no longer in use, or that it is again. A code
 * that has been used is not removed: what was recorded with it still means
 * it. It is said with the property the code system has for it (`inactive`, or
 * `status`), and one of them is defined first when it has neither. Where it
 * cannot be said (`canRetire`), the code system is left as it is.
 */
export function retireConcept(
  codeSystem: CodeSystem,
  path: Path,
  retired: boolean,
): CodeSystem {
  const concept = conceptAt(codeSystem.concept, path);
  if (!concept) return codeSystem;
  if (!retired) {
    return setConcept(codeSystem, path, {
      property: (concept.property ?? []).filter(
        (property) => !saysRetired(codeSystem, property),
      ),
    });
  }
  const how = retirementOf(codeSystem);
  if (!how) return codeSystem;
  const defined = how.added
    ? addProperty(codeSystem, how.definition)
    : codeSystem;
  return setConcept(defined, path, {
    property: withPropertyValue(concept, how.definition, 0, how.value),
  });
}

/** The value an entry of a concept's properties holds, whatever its type. */
export function valueOf(property: ConceptProperty): unknown {
  const key = Object.keys(property).find((name) => /^value[A-Z]/.test(name));
  return key ? property[key] : undefined;
}

/** The values a concept has for the property `code`, whatever their type. */
export function propertyValues(concept: Concept, code: string): unknown[] {
  return (concept.property ?? [])
    .filter((property) => property.code === code)
    .map(valueOf);
}

/**
 * The concept's properties with its value at `index` among those of
 * `definition` set to `value`: one more when it has none there, one fewer when
 * `value` is `undefined`. What else an entry holds (an id, an extension) stays
 * with it, and the other entries stay where they are.
 */
export function withPropertyValue(
  concept: Concept,
  definition: PropertyDefinition,
  index: number,
  value: unknown,
): ConceptProperty[] {
  const key = valueKey(definition.type);
  const next: ConceptProperty[] = [];
  let seen = -1;
  // Where the property's last value is, for one more to follow it.
  let after: number | undefined;
  for (const property of concept.property ?? []) {
    if (property.code !== definition.code) {
      next.push(property);
      continue;
    }
    seen++;
    if (seen !== index) next.push(property);
    else if (value !== undefined) {
      const rest = Object.entries(property).filter(
        ([name]) =>
          !/^value[A-Z]/.test(name) &&
          (!name.startsWith("_value") || name === `_${key}`),
      );
      next.push({
        ...Object.fromEntries(rest),
        [key]: value,
      } as ConceptProperty);
    }
    after = next.length;
  }
  if (index > seen && value !== undefined) {
    next.splice(after ?? next.length, 0, {
      code: definition.code,
      [key]: value,
    });
  }
  return next;
}

/** Every concept, as `change` leaves it. */
function mapConcepts(
  concepts: readonly Concept[] | undefined,
  change: (concept: Concept) => Concept,
): Concept[] | undefined {
  return concepts?.map((concept) => {
    const next = change(concept);
    const below = mapConcepts(next.concept, change);
    return below ? { ...next, concept: below } : next;
  });
}

/** How many concepts carry each property. */
export function propertyUse(codeSystem: CodeSystem): Map<string, number> {
  const use = new Map<string, number>();
  for (const { concept } of walk(codeSystem.concept)) {
    const codes = new Set(concept.property?.map((property) => property.code));
    for (const code of codes) use.set(code, (use.get(code) ?? 0) + 1);
  }
  return use;
}

export function addProperty(
  codeSystem: CodeSystem,
  definition: PropertyDefinition,
): CodeSystem {
  return {
    ...codeSystem,
    property: [...(codeSystem.property ?? []), definition],
  };
}

/** Changes a property's definition; its values follow a change of its code. */
export function setProperty(
  codeSystem: CodeSystem,
  index: number,
  patch: Partial<PropertyDefinition>,
): CodeSystem {
  const definitions = codeSystem.property ?? [];
  const was = definitions[index];
  const next = compact(was, patch);
  const renamed = patch.code !== undefined && patch.code !== was.code;
  // The values of a property are told from another's by its code: given the
  // code of another, or none, they could not be told apart again.
  if (
    renamed &&
    (next.code === "" ||
      definitions.some((other, at) => at !== index && other.code === next.code))
  ) {
    return codeSystem;
  }
  const concepts = renamed
    ? mapConcepts(codeSystem.concept, (concept) =>
        concept.property?.some((property) => property.code === was.code)
          ? {
              ...concept,
              property: concept.property.map((property) =>
                property.code === was.code
                  ? { ...property, code: next.code }
                  : property,
              ),
            }
          : concept,
      )
    : codeSystem.concept;
  return {
    ...codeSystem,
    property: definitions.map((definition, at) =>
      at === index ? next : definition,
    ),
    ...(concepts ? { concept: concepts } : {}),
  };
}

/** Removes a property's definition, and its values from every concept. */
export function removeProperty(
  codeSystem: CodeSystem,
  index: number,
): CodeSystem {
  const definitions = codeSystem.property ?? [];
  const { code } = definitions[index];
  const next: CodeSystem = {
    ...codeSystem,
    property: definitions.filter((_, at) => at !== index),
  };
  if (next.property?.length === 0) delete next.property;
  const concepts = mapConcepts(codeSystem.concept, (concept) => {
    if (!concept.property?.some((property) => property.code === code)) {
      return concept;
    }
    return compact(concept, {
      property: concept.property.filter((property) => property.code !== code),
    });
  });
  return concepts ? { ...next, concept: concepts } : next;
}

/** Whether `other` is `concept` or is somewhere below it. */
function holds(concept: Concept, other: Concept): boolean {
  return (
    concept === other ||
    (concept.concept ?? []).some((child) => holds(child, other))
  );
}

/** A row waiting for the concept it goes under, which a later row may define. */
interface Waiting {
  row: ImportedRow;
  concept: Concept;
}

/**
 * Updates the concepts the rows are about, and makes the ones they add: these
 * are returned, each still to be put under what holds it.
 */
function readRows(
  rows: readonly ImportedRow[],
  byCode: Map<string, Concept>,
  same: (code: string) => string,
): Waiting[] {
  const waiting: Waiting[] = [];
  for (const row of rows) {
    const existing = byCode.get(same(row.code));
    const concept: Concept = existing ?? { code: row.code };
    if (row.display) concept.display = row.display;
    if (row.definition) concept.definition = row.definition;
    if (existing) continue;
    byCode.set(same(row.code), concept);
    waiting.push({ row, concept });
  }
  return waiting;
}

/** What makes two codes of the code system the same code. */
export function sameCode(codeSystem: CodeSystem): (code: string) => string {
  // Codes differ by case unless the code system says they do not.
  return codeSystem.caseSensitive === false
    ? (code) => code.toLowerCase()
    : (code) => code;
}

/**
 * Adds pasted rows: a row whose code a concept already has updates that
 * concept where it is, and any other becomes a concept under the row's parent,
 * or under `under` when it names none that is known.
 */
export function importConcepts(
  codeSystem: CodeSystem,
  rows: readonly ImportedRow[],
  under: Path = [],
): { codeSystem: CodeSystem; added: number; updated: number } {
  // Built as a tree that is filled in place, then written back.
  const root: Concept[] = structuredClone(codeSystem.concept ?? []);
  const same = sameCode(codeSystem);
  const byCode = new Map<string, Concept>();
  for (const { concept } of walk(root))
    byCode.set(same(codeOf(concept)), concept);
  const holder = conceptAt(root, under);

  const waiting = readRows(rows, byCode, same);
  // Placed once every row is known: a parent may come after what it holds.
  for (const { row, concept } of waiting) {
    const named =
      row.parent === undefined ? undefined : byCode.get(same(row.parent));
    const parent = named ?? holder;
    // Rows that name each other as parent would hold each other.
    if (parent && !holds(concept, parent)) {
      parent.concept = [...(parent.concept ?? []), concept];
    } else root.push(concept);
  }
  return {
    codeSystem: withConcepts(codeSystem, root),
    added: waiting.length,
    updated: rows.length - waiting.length,
  };
}

const NAME = /^[A-Z]\w{0,254}$/;

type Say = (
  severity: Problem["severity"],
  message: string,
  at?: string,
) => void;

/** What the code system leaves out of what names and describes it. */
function lintDetails(codeSystem: CodeSystem, count: number, say: Say): void {
  if (!codeSystem.url) say("error", "The code system has no canonical URL.");
  if (!codeSystem.name) say("error", "The code system has no name.");
  else if (!NAME.test(codeSystem.name)) {
    say(
      "warning",
      "The name should start with a capital and hold only letters, digits and underscores.",
    );
  }
  const { content } = codeSystem;
  if (!content) {
    say("error", "The code system does not say how much of it is here.");
  }
  if (content === "supplement" && !codeSystem.supplements) {
    say("error", "A supplement names the code system it adds to.");
  }
  if (content === "not-present" && count > 0) {
    say(
      "warning",
      "The content is said not to be present, yet concepts are defined.",
    );
  }
  if (codeSystem.count !== undefined && codeSystem.count < count) {
    say(
      "error",
      `The count (${codeSystem.count}) is below the ${count} concepts defined here (see Details).`,
    );
  }
}

/** Property definitions with no code, or with the code of another. */
function lintProperties(
  definitions: readonly PropertyDefinition[],
  say: Say,
): void {
  const seen = new Set<string>();
  definitions.forEach((definition, index) => {
    const at = `property:${index}`;
    if (!definition.code) say("error", "A property has no code.", at);
    else if (seen.has(definition.code)) {
      say("error", `Two properties have the code ${definition.code}.`, at);
    }
    seen.add(definition.code);
  });
}

/** What one concept says that its code system does not allow. */
function lintConcept(
  concept: Concept,
  at: string,
  types: ReadonlyMap<string, PropertyType>,
  say: Say,
): void {
  const code = codeOf(concept) || "a concept";
  if (concept.designation?.some((designation) => !designation.value)) {
    say("error", `A designation of ${code} has no text.`, at);
  }
  for (const property of concept.property ?? []) {
    const type = types.get(property.code);
    if (!type) {
      say(
        "warning",
        `${code} has a property the code system does not define: ${property.code}.`,
        at,
      );
    } else if (!(valueKey(type) in property)) {
      say(
        "warning",
        `The ${property.code} of ${code} is not a ${type}, as the property is defined.`,
        at,
      );
    }
  }
}

/** What is wrong with a code system as it stands. */
export function lintCodeSystem(codeSystem: CodeSystem): Problem[] {
  const problems: Problem[] = [];
  const say: Say = (severity, message, at) =>
    problems.push({ severity, message, at });

  lintDetails(codeSystem, countConcepts(codeSystem.concept), say);
  lintProperties(codeSystem.property ?? [], say);

  const types = new Map<string, PropertyType>();
  for (const definition of codeSystem.property ?? []) {
    types.set(definition.code, definition.type);
  }
  const same = sameCode(codeSystem);
  const seen = new Set<string>();
  let nested = false;
  for (const { concept, path } of walk(codeSystem.concept)) {
    const at = keyOf(path);
    nested ||= path.length > 1;
    if (!concept.code) say("error", "A concept has no code.", at);
    const code = same(codeOf(concept));
    if (concept.code && seen.has(code)) {
      say("error", `Two concepts have the code ${concept.code}.`, at);
    }
    seen.add(code);
    lintConcept(concept, at, types, say);
  }
  if (nested && !codeSystem.hierarchyMeaning) {
    say(
      "warning",
      "Concepts are under other concepts, but the code system does not say what that means (see Details).",
    );
  }
  return problems;
}

/** A code system that defines nothing yet. */
export function newCodeSystem(): CodeSystem {
  return {
    resourceType: "CodeSystem",
    url: "http://example.org/fhir/CodeSystem/my-codes",
    name: "MyCodes",
    title: "My codes",
    status: "draft",
    caseSensitive: true,
    content: "complete",
    count: 0,
  };
}
