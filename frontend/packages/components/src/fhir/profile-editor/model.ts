/**
 * What a profile is, apart from how it is drawn.
 *
 * A profile states its constraints in its differential, and its snapshot is the
 * base definition with those constraints applied. The editor keeps to that: every
 * edit changes the differential, and the snapshot is generated from the base again
 * ({@link generateSnapshot}). The element tree is the snapshot, plus the children a
 * type defines that no profile has constrained yet ({@link buildRows}).
 */
import type {
  Binding,
  Definitions,
  Discriminator,
  Element,
  ElementType,
  Generated,
  Problem,
  Profile,
  Row,
  Slicing,
} from "./types";

const CORE = "http://hl7.org/fhir/StructureDefinition/";

function clone<T>(value: T): T {
  return structuredClone(value);
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

// Element ids: `Patient.identifier:mrn.system`. A segment is an element's name,
// and after a colon the slice of it; a slice of a slice is `:outer/inner`.

/** The last segment of `id`: the element's name and, for a slice, its name. */
export function lastSegment(id: string): { name: string; slice?: string } {
  const segment = id.slice(id.lastIndexOf(".") + 1);
  const colon = segment.indexOf(":");
  return colon === -1
    ? { name: segment }
    : { name: segment.slice(0, colon), slice: segment.slice(colon + 1) };
}

export function isSlice(id: string): boolean {
  return lastSegment(id).slice !== undefined;
}

/**
 * What the slice `id` is called among the slices beside it: for a slice of a
 * slice, the part after the name of the slice it is of (`inner` of `:outer/inner`).
 */
export function ownSliceName(id: string): string | undefined {
  const { slice } = lastSegment(id);
  return slice?.slice(slice.lastIndexOf("/") + 1);
}

/**
 * The element that holds `id` in the tree: the sliced element for a slice, the
 * outer slice for a slice of a slice, the parent otherwise.
 */
export function holderId(id: string): string | undefined {
  const dot = id.lastIndexOf(".");
  const colon = id.indexOf(":", dot + 1);
  if (colon !== -1) {
    const reslice = id.lastIndexOf("/");
    return id.slice(0, Math.max(reslice, colon));
  }
  return dot === -1 ? undefined : id.slice(0, dot);
}

/** Whether `id` is `ancestor`'s child, slice or anything below those. */
export function isUnder(id: string, ancestor: string): boolean {
  return (
    id.length > ancestor.length &&
    id.startsWith(ancestor) &&
    ".:/".includes(id.charAt(ancestor.length))
  );
}

/** The canonical without its `|version`. */
export function withoutVersion(canonical: string): string {
  const bar = canonical.indexOf("|");
  return bar === -1 ? canonical : canonical.slice(0, bar);
}

/** A primitive holds a value and no elements a profile would constrain. */
export function isPrimitive(code: string): boolean {
  return code.startsWith("http://hl7.org/fhirpath/") || /^[a-z]/.test(code);
}

/** The definition that says what a value of `type` holds, if it holds anything. */
const SYSTEM_TYPE = "http://hl7.org/fhirpath/System.";
const FHIR_TYPE =
  "http://hl7.org/fhir/StructureDefinition/structuredefinition-fhir-type";

/**
 * The FHIR type a type names. An `id`, or the `url` of an extension, is of a
 * FHIRPath type (`System.String`) that says which FHIR type it stands for; a
 * profile, and a fixed value's key (`fixedUri`), name that one.
 */
export function typeName(type: ElementType): string {
  if (!type.code.startsWith(SYSTEM_TYPE)) return type.code;
  const said = (
    type.extension as
      | { url: string; valueUrl?: string; valueUri?: string }[]
      | undefined
  )?.find((extension) => extension.url === FHIR_TYPE);
  return (
    said?.valueUrl ??
    said?.valueUri ??
    type.code.slice(SYSTEM_TYPE.length).toLowerCase()
  );
}

export function typeCanonical(type: ElementType): string | undefined {
  if (type.profile?.length) return withoutVersion(type.profile[0]);
  if (isPrimitive(type.code)) return undefined;
  return type.code.includes("/") ? type.code : CORE + type.code;
}

/** `ElementDefinition.max` as a number. */
export function maxOf(max: string | undefined): number {
  if (max === undefined || max === "*") return Infinity;
  const parsed = Number(max);
  return Number.isNaN(parsed) ? Infinity : parsed;
}

/**
 * Gives every element an id. Older definitions leave them out; an element is then
 * placed by its path and the slice it follows.
 */
export function withIds(elements: readonly Element[]): Element[] {
  if (elements.every((element) => element.id)) return elements as Element[];
  // The id of the element last seen at each path.
  const current = new Map<string, string>();
  return elements.map((element) => {
    const dot = element.path.lastIndexOf(".");
    const parentPath = dot === -1 ? undefined : element.path.slice(0, dot);
    const parent =
      parentPath === undefined
        ? undefined
        : (current.get(parentPath) ?? parentPath);
    const name = element.path.slice(dot + 1);
    const id =
      element.id ??
      (parent ? `${parent}.${name}` : name) +
        (element.sliceName ? `:${element.sliceName}` : "");
    // What follows belongs to this element, not to the one before it here.
    for (const path of current.keys()) {
      if (path.startsWith(`${element.path}.`)) current.delete(path);
    }
    current.set(element.path, id);
    return element.id ? element : { ...element, id };
  });
}

/** The key that holds an element's fixed or pattern value: `fixedUri`. */
export function valueKey(
  element: Element,
  kind: "fixed" | "pattern",
): string | undefined {
  return Object.keys(element).find(
    (key) => key.startsWith(kind) && /^[A-Z]/.test(key.slice(kind.length)),
  );
}

/** A fixed or pattern value in a few characters: `loinc.org#8480-6`. */
export function valueSummary(value: unknown): string {
  if (value === null || typeof value !== "object") return String(value);
  const concept = value as {
    coding?: { system?: string; code?: string }[];
    system?: string;
    code?: string;
  };
  const coding = concept.coding?.[0] ?? concept;
  if (coding.code) {
    return coding.system
      ? `${shortName(coding.system)}#${coding.code}`
      : coding.code;
  }
  if (coding.system) return coding.system;
  return JSON.stringify(value);
}

/** The value an element is held to, fixed or a pattern, and under which key. */
export function heldValue(
  element: Element,
): { kind: "fixed" | "pattern"; key: string; value: unknown } | undefined {
  for (const kind of ["fixed", "pattern"] as const) {
    const key = valueKey(element, kind);
    if (key) return { kind, key, value: element[key] };
  }
  return undefined;
}

const TYPE_MUST_SUPPORT =
  "http://hl7.org/fhir/StructureDefinition/elementdefinition-type-must-support";

/** What is said of one entry of a list of primitives: its id and extensions. */
interface Said {
  extension?: { url: string; valueBoolean?: boolean; [key: string]: unknown }[];
  [key: string]: unknown;
}

function supported(said: Said | null | undefined): boolean {
  return (
    said?.extension?.some(
      (extension) =>
        extension.url === TYPE_MUST_SUPPORT && extension.valueBoolean === true,
    ) ?? false
  );
}

/** `said` with, or without, the extension that requires support. */
function withSupport(said: Said | null | undefined, on: boolean): Said | null {
  const others = (said?.extension ?? []).filter(
    (extension) => extension.url !== TYPE_MUST_SUPPORT,
  );
  const extension = on
    ? [...others, { url: TYPE_MUST_SUPPORT, valueBoolean: true }]
    : others;
  const { extension: _, ...rest } = said ?? {};
  if (extension.length > 0) return { ...rest, extension };
  return Object.keys(rest).length > 0 ? rest : null;
}

/** The list of a type that names profiles: the ones a value conforms to, or refers to. */
export type CanonicalList = "profile" | "targetProfile";

/**
 * `type` with `values` as its `list`. What is said of each canonical (that its
 * support is required, say) is kept beside it in `_profile` or `_targetProfile`,
 * entry for entry, so it moves with the canonical it is about.
 */
export function withCanonicals(
  type: ElementType,
  list: CanonicalList,
  values: readonly string[],
): ElementType {
  const beside = `_${list}`;
  const was = type[list] ?? [];
  const said = (type[beside] as (Said | null)[] | undefined) ?? [];
  const { [list]: _, [beside]: __, ...rest } = type;
  const next = { ...rest } as ElementType;
  if (values.length === 0) return next;
  next[list] = [...values];
  const kept = values.map((value) => said[was.indexOf(value)] ?? null);
  if (kept.some((entry) => entry !== null)) next[beside] = kept;
  return next;
}

/**
 * Whether the profile requires support for `type` itself (`canonical` left out),
 * or for one of the profiles it names: the types and targets a system must
 * handle among the ones a must-support element allows.
 */
export function typeMustSupport(
  type: ElementType,
  list?: CanonicalList,
  canonical?: string,
): boolean {
  if (list === undefined || canonical === undefined) {
    return supported(type as Said);
  }
  const index = (type[list] ?? []).indexOf(canonical);
  const said = type[`_${list}`] as (Said | null)[] | undefined;
  return index !== -1 && supported(said?.[index]);
}

/** `type` requiring support, or not, for itself or for one profile it names. */
export function withTypeMustSupport(
  type: ElementType,
  on: boolean,
  list?: CanonicalList,
  canonical?: string,
): ElementType {
  if (list === undefined || canonical === undefined) {
    const { extension: _, ...rest } = type;
    const said = withSupport(type as Said, on);
    return said?.extension
      ? ({ extension: said.extension, ...rest } as ElementType)
      : (rest as ElementType);
  }
  const values = type[list] ?? [];
  const index = values.indexOf(canonical);
  if (index === -1) return type;
  const beside = `_${list}`;
  const said = values.map(
    (_, at) => (type[beside] as (Said | null)[] | undefined)?.[at] ?? null,
  );
  said[index] = withSupport(said[index], on);
  const { [beside]: _, ...rest } = type;
  return said.some((entry) => entry !== null)
    ? ({ ...rest, [beside]: said } as ElementType)
    : (rest as ElementType);
}

/** How the slices of an element are told apart when a profile does not say. */
function impliedSlicing(element: Element): Slicing | undefined {
  if (/\.(extension|modifierExtension)$/.test(element.path)) {
    return {
      discriminator: [{ type: "value", path: "url" }],
      ordered: false,
      rules: "open",
    };
  }
  if (element.path.endsWith("[x]")) {
    return {
      discriminator: [{ type: "type", path: "$this" }],
      ordered: false,
      rules: "open",
    };
  }
  return undefined;
}

type Children =
  | { elements: Element[] }
  /** A definition that has to be loaded first. */
  | { missing: string }
  /** Why the element has no children to constrain. */
  | { reason: string };

/** What a snapshot was made from, for the elements a slice starts out with. */
interface Origin {
  inherited: ReadonlyMap<string, Element>;
  added: ReadonlySet<string>;
}

/** `source`, found below `rootId` at `rootPath`, placed below `parent`. */
function placedUnder(
  parent: Element,
  source: readonly Element[],
  rootId: string,
  rootPath: string,
): Element[] {
  const id = parent.id as string;
  return source.map((element) => ({
    ...clone(element),
    id: id + (element.id ?? element.path).slice(rootId.length),
    path: parent.path + element.path.slice(rootPath.length),
  }));
}

/** The children of the element `reference` names (`#Questionnaire.item`). */
function referencedChildren(
  snapshot: readonly Element[],
  parent: Element,
  reference: string,
): Children {
  const target = reference.slice(reference.indexOf("#") + 1);
  const children = snapshot.filter((element) =>
    (element.id as string).startsWith(`${target}.`),
  );
  if (children.length === 0) return { reason: `${target} has no children` };
  const root = snapshot.find((element) => element.id === target);
  return {
    elements: placedUnder(parent, children, target, root?.path ?? target),
  };
}

/**
 * What is below `holder` as the profile found it, which every slice of it starts
 * with: a slice the profile added below it is not part of every slice.
 */
function sharedChildren(
  snapshot: readonly Element[],
  holder: string,
  origin: Origin | undefined,
): Element[] {
  const children: Element[] = [];
  let skipping: string | undefined;
  for (const element of snapshot) {
    const other = element.id as string;
    if (!other.startsWith(`${holder}.`)) continue;
    if (
      skipping !== undefined &&
      (other === skipping || isUnder(other, skipping))
    ) {
      continue;
    }
    if (isSlice(other) && origin?.added.has(other)) {
      skipping = other;
      continue;
    }
    children.push(origin?.inherited.get(other) ?? element);
  }
  return children;
}

/**
 * The children the definition of the type of `parent` gives it. A profile stored
 * without a snapshot gives the ones its differential makes of what it derives from.
 */
function typeChildren(
  parent: Element,
  types: readonly ElementType[],
  definitions: Definitions,
  seen?: ReadonlySet<string>,
): Children {
  if (types.length === 0) return { reason: "it has no type" };
  if (types.length > 1) {
    return {
      reason: "it may be one of several types: choose one, or slice it by type",
    };
  }
  const canonical = typeCanonical(types[0]);
  if (!canonical) return { reason: `${types[0].code} is a primitive type` };
  const found = snapshotOf(canonical, definitions, seen);
  if ("missing" in found) return found;
  const source = found.elements;
  if (source.length < 2) return { reason: `${canonical} defines no children` };
  const root = source[0];
  return {
    elements: placedUnder(
      parent,
      source.slice(1),
      root.id as string,
      root.path,
    ),
  };
}

/**
 * The children of `parent` that `snapshot` does not hold yet, as its type defines
 * them: placed under `parent`, and not yet part of the snapshot.
 *
 * A slice starts with the children of the element it slices as the profile found
 * them (`origin`): what the profile says of that element holds for every slice
 * without being repeated in each. `seen` is the profiles whose snapshot this is
 * part of generating.
 */
export function childrenOf(
  snapshot: readonly Element[],
  parent: Element,
  definitions: Definitions,
  origin?: Origin,
  seen?: ReadonlySet<string>,
): Children {
  if (parent.contentReference) {
    return referencedChildren(snapshot, parent, parent.contentReference);
  }
  const id = parent.id as string;
  const types = parent.type ?? [];
  // A slice has what the element it slices has, unless it is of a profile.
  const holder = isSlice(id) ? holderId(id) : undefined;
  const profiled = types.length === 1 && Boolean(types[0].profile?.length);
  if (holder !== undefined && !profiled) {
    const children = sharedChildren(snapshot, holder, origin);
    if (children.length > 0) {
      return { elements: placedUnder(parent, children, holder, parent.path) };
    }
  }
  return typeChildren(parent, types, definitions, seen);
}

/**
 * How the slice `id` is told apart from the other slices of its element. Not
 * for a slice of extensions or of a choice: its definition, or its type, is
 * what it is.
 */
export function discriminatorsOf(
  generated: Generated,
  id: string,
): Discriminator[] {
  const holder = isSlice(id) ? holderId(id) : undefined;
  const sliced = generated.elements.find((element) => element.id === holder);
  if (!sliced || impliedSlicing(sliced)) return [];
  return sliced.slicing?.discriminator ?? [];
}

/** A step of a discriminator's path that names an element. */
const STEP = /^[A-Za-z][A-Za-z0-9]*(\[x\])?$/;

/**
 * The element a discriminator's `path` leads to from `start`: the snapshot's, or
 * the one the type above it defines where the profile says nothing of it yet.
 * A path that is more than names (`resolve()`, `extension('…')`) leads nowhere
 * that can be shown.
 */
export function elementAt(
  generated: Generated,
  definitions: Definitions,
  start: Element,
  path: string,
): { element: Element } | { missing: string } | { reason: string } {
  let current = start;
  for (const step of path.split(".")) {
    if (step === "$this" || step === "") continue;
    if (!STEP.test(step)) return { reason: `${step} is not an element` };
    const id = `${current.id}.${step}`;
    const held = generated.elements.find((element) => element.id === id);
    if (held) {
      current = held;
      continue;
    }
    const children = childrenOf(
      generated.elements,
      current,
      definitions,
      generated,
    );
    if (!("elements" in children)) return children;
    const child = children.elements.find((element) => element.id === id);
    if (!child) return { reason: `${current.id} has no ${step}` };
    current = child;
  }
  return { element: current };
}

/** Properties a profile adds to, where every other one it replaces. */
const ADDED_TO: Record<string, (item: never) => string> = {
  constraint: (item: { key?: string }) => item.key ?? JSON.stringify(item),
  mapping: (item: unknown) => JSON.stringify(item),
  condition: String,
  alias: String,
  // By all it holds: a profile's example stands beside the base's of its label.
  example: (item: unknown) => JSON.stringify(item),
};

/** What the definition of an extension says of it, which a slice for it says too. */
const DESCRIBES = ["short", "definition", "comment", "requirements", "alias"];
/** What the definition of an extension requires of it, added to what the slice does. */
const REQUIRES = ["constraint", "condition"];
const EXTENSION_PATH = /\.(extension|modifierExtension)$/;

/** The definition a differential element names for a slice of extensions. */
function extensionNamed(constraint: Element): string | undefined {
  if (!EXTENSION_PATH.test(constraint.path)) return undefined;
  const types = constraint.type ?? [];
  return types.length === 1 ? types[0].profile?.[0] : undefined;
}

/** The items of `base` with those of `own`: one for each identity. */
function mergeItems(
  base: unknown[] | undefined,
  own: unknown[],
  identify: (item: never) => string,
): unknown[] {
  const merged = new Map<string, unknown>();
  for (const item of base ?? []) merged.set(identify(item as never), item);
  for (const item of own) merged.set(identify(item as never), clone(item));
  return [...merged.values()];
}

/**
 * The binding of `base` with what `own` states. The description and extensions of
 * the base are about its value set and are not kept.
 */
function mergeBinding(base: Binding, own: Binding): Binding {
  const kept: Binding = { ...base };
  delete kept.extension;
  delete kept.description;
  // In the order a binding is written.
  const { extension, strength, description, valueSet, ...rest } = {
    ...kept,
    ...clone(own),
  };
  return {
    ...(extension === undefined ? {} : { extension }),
    strength,
    ...(description === undefined ? {} : { description }),
    ...(valueSet === undefined ? {} : { valueSet }),
    ...rest,
  };
}

/**
 * What a profile says of an element's binding once it says `change`: what it
 * said already (`stated`) with the change, or, where it said nothing, the
 * strength the base binds with and the change. What `inherited` says beside
 * that (a description, the name of its value set) is said of the base's value
 * set and is not made the profile's. Saying only what the base says is saying
 * nothing: `undefined`.
 */
export function withBinding(
  stated: Binding | undefined,
  inherited: Binding | undefined,
  change: Partial<Binding>,
): Binding | undefined {
  const next: Binding = {
    ...stated,
    strength: stated?.strength ?? inherited?.strength ?? "required",
    ...change,
  };
  if (!next.valueSet) delete next.valueSet;
  if (!next.description) delete next.description;
  return inherited && holdsKeys(inherited, next) ? undefined : next;
}

/**
 * The types a profile states, each with what the base says of that type and the
 * profile does not: that it must be supported, which HL7's publisher keeps too.
 */
function mergeTypes(
  base: readonly ElementType[] | undefined,
  own: readonly ElementType[],
): ElementType[] {
  return own.map((type) => {
    const was = base?.find((other) => other.code === type.code);
    return was?.extension && !type.extension
      ? ({ extension: clone(was.extension), ...clone(type) } as ElementType)
      : clone(type);
  });
}

/** Removes the fixed value or the pattern of `target`, whatever its type. */
function clearValue(target: Element, kind: string): void {
  for (const key of Object.keys(target)) {
    if (key.startsWith(kind) && /^[A-Z]/.test(key.slice(kind.length))) {
      delete target[key];
    }
  }
}

/** Applies one property of a differential element to the snapshot's. */
function mergeProperty(target: Element, key: string, value: unknown): void {
  if (key === "sliceName") {
    if (isSlice(target.id as string)) target.sliceName = value as string;
    return;
  }
  const identify = ADDED_TO[key];
  if (identify && Array.isArray(value)) {
    target[key] = mergeItems(
      target[key] as unknown[] | undefined,
      value,
      identify,
    );
    return;
  }
  // What a profile leaves out of these it keeps from its base: all of a
  // slicing, and of a binding its strength and value set.
  if (key === "slicing" && target.slicing) {
    target.slicing = { ...target.slicing, ...clone(value as Slicing) };
    return;
  }
  if (key === "binding" && target.binding) {
    target.binding = mergeBinding(target.binding, value as Binding);
    return;
  }
  if (key === "type" && Array.isArray(value)) {
    target.type = mergeTypes(target.type, value as ElementType[]);
    return;
  }
  // One value, fixed or a pattern, of one type.
  const kind = /^(fixed|pattern)[A-Z]/.exec(key)?.[1];
  if (kind) clearValue(target, kind);
  target[key] = clone(value);
}

/** What says which element a differential element is about, not what of it. */
const PLACES = new Set(["id", "path", "base"]);

/** Applies a differential element to the snapshot element it constrains. */
function merge(target: Element, constraint: Element): void {
  for (const [key, value] of Object.entries(constraint)) {
    if (!PLACES.has(key)) mergeProperty(target, key, value);
  }
}

/** A type of a choice: `valueQuantity` as the `value[x]` it is one type of. */
interface Choice {
  element: Element;
  type: ElementType;
}

/**
 * A snapshot being generated: the elements of the base, and the ones made for a
 * differential that constrains what the base does not hold.
 */
class Generation {
  readonly elements: Element[];
  readonly inherited = new Map<string, Element>();
  readonly added = new Set<string>();
  readonly settled = new Set<string>();
  readonly missing = new Set<string>();
  readonly wanted = new Set<string>();
  private readonly described = new Set<string>();
  private readonly definitions: Definitions;
  /** The profiles this is generated for: none of them is generated again in it. */
  private readonly seen: ReadonlySet<string> | undefined;
  private readonly byId = new Map<string, Element>();
  /** The choices whose slicing by type no profile states. */
  private readonly impliedChoices = new Set<string>();
  /** Why the element last looked for could not be made. */
  private reason: string | undefined;

  constructor(
    base: readonly Element[],
    definitions: Definitions,
    seen?: ReadonlySet<string>,
  ) {
    this.definitions = definitions;
    this.seen = seen;
    this.elements = withIds(base).map((element) => clone(element));
    for (const element of this.elements) {
      this.byId.set(element.id as string, element);
    }
  }

  /** Keeps `element` as the profile found it, before it is changed. */
  remember(element: Element): void {
    const id = element.id as string;
    if (!this.inherited.has(id)) this.inherited.set(id, clone(element));
  }

  /** The snapshot element `id` names, made if the base does not have it. */
  find(id: string): Element | undefined {
    this.reason = undefined;
    return this.ensure(id);
  }

  /** What to say of a differential element that names no element. */
  unmade(id: string): Problem {
    return {
      severity: "error",
      element: id,
      message: this.reason
        ? `${id} cannot be constrained: ${this.reason}.`
        : `${id} is not an element of the base definition.`,
    };
  }

  /**
   * Describes the slice the profile adds for the extension defined at `url` as
   * that definition does, in place of the wording of the element it slices, and
   * adds the invariants the definition brings. HL7's publisher does the same.
   * Without the definition the slice stays as made, and the definition is wanted.
   */
  describe(slice: Element, url: string): void {
    const id = slice.id as string;
    if (!this.added.has(id) || this.described.has(id)) return;
    const found = snapshotOf(url, this.definitions, this.seen);
    if ("missing" in found) {
      this.wanted.add(found.missing);
      return;
    }
    const root = found.elements[0];
    if (!root) return;
    this.described.add(id);
    for (const key of DESCRIBES) {
      if (root[key] === undefined) delete slice[key];
      else slice[key] = clone(root[key]);
    }
    for (const key of REQUIRES) {
      if (root[key] !== undefined) mergeProperty(slice, key, root[key]);
    }
    this.inherited.set(id, clone(slice));
  }

  /** A choice that holds one value, one type of which must be there, is that type. */
  settleChoices(): void {
    for (const id of this.impliedChoices) {
      const choice = this.byId.get(id) as Element;
      if (choice.max !== "1") continue;
      const required = this.elements.filter(
        (element) =>
          holderId(element.id as string) === id &&
          isSlice(element.id as string) &&
          (element.min ?? 0) >= 1,
      );
      if (required.length !== 1) continue;
      if ((choice.type ?? []).length > 1) this.settled.add(id);
      choice.type = clone(required[0].type);
      choice.min = Math.max(choice.min ?? 0, 1);
      choice.slicing = { ...(choice.slicing as Slicing), rules: "closed" };
    }
  }

  private ensure(id: string): Element | undefined {
    const existing = this.byId.get(id);
    if (existing) return existing;
    const { name, slice } = lastSegment(id);
    if (slice !== undefined) {
      const holder = this.ensure(holderId(id) as string);
      return holder && this.sliceOf(holder, slice);
    }
    const dot = id.lastIndexOf(".");
    if (dot === -1) return undefined;
    const parent = this.ensure(id.slice(0, dot));
    return parent && this.childOf(parent, name);
  }

  /** The index after `id`, what is below it and, when asked, its slices. */
  private endOf(id: string, slices: boolean): number {
    let index = this.elements.indexOf(this.byId.get(id) as Element) + 1;
    while (index < this.elements.length) {
      const other = this.elements[index].id as string;
      const below =
        other.startsWith(`${id}.`) ||
        other.startsWith(`${id}/`) ||
        (slices && other.startsWith(`${id}:`));
      if (!below) break;
      index++;
    }
    return index;
  }

  private insert(index: number, created: Element[]): void {
    this.elements.splice(index, 0, ...created);
    for (const element of created) {
      this.byId.set(element.id as string, element);
    }
  }

  private hasChildren(id: string): boolean {
    const at = this.elements.indexOf(this.byId.get(id) as Element);
    return this.elements[at + 1]?.id?.startsWith(`${id}.`) ?? false;
  }

  /** The slice `slice` of `holder`: found, or made from the element it slices. */
  private sliceOf(holder: Element, slice: string): Element {
    const reslice = slice.lastIndexOf("/");
    // The holder may have been found under another id (`valueQuantity`).
    const id =
      reslice === -1
        ? `${holder.id}:${slice}`
        : `${holder.id}/${slice.slice(reslice + 1)}`;
    const found = this.byId.get(id);
    if (found) return found;

    // A slice starts as the element the profile found, and may be absent:
    // what the profile says of the sliced element holds for it anyway.
    const created: Element = {
      ...clone(this.inherited.get(holder.id as string) ?? holder),
      id,
      min: 0,
    };
    created.sliceName = slice;
    delete created.slicing;
    if (reslice === -1 && !holder.slicing) this.implySlicing(holder);
    if (holder.path.endsWith("[x]")) {
      // A slice of a choice named for a type is that type.
      const stem = lastSegment(holder.path).name.slice(0, -3);
      const type = (created.type ?? []).find(
        (candidate) => stem + capitalize(candidate.code) === slice,
      );
      if (type) created.type = [clone(type)];
    }
    this.insert(this.endOf(holder.id as string, reslice === -1), [created]);
    // The profile's own, unlike a slice the type of an element comes with.
    this.added.add(id);
    this.inherited.set(id, clone(created));
    return created;
  }

  /** Slices `holder` the way its kind of element is sliced when nothing says. */
  private implySlicing(holder: Element): void {
    const implied = impliedSlicing(holder);
    if (!implied) return;
    this.remember(holder);
    holder.slicing = implied;
    if (holder.path.endsWith("[x]")) {
      this.impliedChoices.add(holder.id as string);
    }
  }

  /**
   * The child `name` of `parent`: found, made from the type of `parent`
   * (`Patient.identifier.system` from `Identifier`), or a type of one of its
   * choices (`valueQuantity`).
   */
  private childOf(parent: Element, name: string): Element | undefined {
    const id = `${parent.id}.${name}`;
    const found = this.byId.get(id);
    if (found) return found;
    if (!this.hasChildren(parent.id as string)) this.expand(parent);
    return this.byId.get(id) ?? this.typeOfChoice(parent, name);
  }

  /** Gives `parent` the children its type defines. */
  private expand(parent: Element): void {
    const children = childrenOf(
      this.elements,
      parent,
      this.definitions,
      this,
      this.seen,
    );
    if ("missing" in children) {
      this.missing.add(children.missing);
      this.reason = `the definition of its parent (${children.missing}) is not loaded`;
    } else if ("reason" in children) {
      this.reason = `${parent.id} has no children to constrain, ${children.reason}`;
    } else {
      this.insert(this.elements.indexOf(parent) + 1, children.elements);
    }
  }

  /**
   * A type of a choice constrained by name (`valueQuantity`) is the slice of the
   * choice for that type. Inside a slice it narrows the choice to the type
   * instead, as HL7's publisher writes such a snapshot.
   */
  private typeOfChoice(parent: Element, name: string): Element | undefined {
    const choice = this.choiceFor(parent, name);
    if (!choice) return undefined;
    if (!(parent.id as string).includes(":")) {
      return this.ensure(`${choice.element.id}:${name}`);
    }
    if ((choice.element.type ?? []).length > 1) {
      this.remember(choice.element);
      choice.element.type = [clone(choice.type)];
    }
    return choice.element;
  }

  /** `valueQuantity` under `parent`, as the `value[x]` it is one type of. */
  private choiceFor(parent: Element, name: string): Choice | undefined {
    const prefix = `${parent.id}.`;
    for (
      let index = this.elements.indexOf(parent) + 1;
      index < this.elements.length &&
      (this.elements[index].id as string).startsWith(prefix);
      index++
    ) {
      const element = this.elements[index];
      const type = typeNamed(
        element,
        (element.id as string).slice(prefix.length),
        name,
      );
      if (type) return { element, type };
    }
    return undefined;
  }
}

/** The type of the choice `element`, named `choice`, that `name` names. */
function typeNamed(
  element: Element,
  choice: string,
  name: string,
): ElementType | undefined {
  if (!choice.endsWith("[x]") || /[.:]/.test(choice)) return undefined;
  const stem = choice.slice(0, -3);
  if (!name.startsWith(stem) || name.length === stem.length) return undefined;
  return (element.type ?? []).find(
    (candidate) => capitalize(candidate.code) === name.slice(stem.length),
  );
}

/**
 * The snapshot of a profile: `base` (the snapshot of what it derives from) with
 * `differential` applied.
 *
 * A differential element constrains the snapshot element of the same id. Where
 * there is none yet it is made: a slice from the element it slices, a child from
 * the type of its parent (`Patient.identifier.system` from `Identifier`), which
 * `definitions` supplies. A type it does not hold is reported in `missing`, and
 * the elements that needed it in `problems`, so the caller can load it and
 * generate again. `seen` is the profiles this snapshot is generated for.
 */
export function generateSnapshot(
  base: readonly Element[],
  differential: readonly Element[],
  definitions: Definitions,
  seen?: ReadonlySet<string>,
): Generated {
  const generation = new Generation(base, definitions, seen);
  const constrained = new Map<string, number>();
  const targets: (string | undefined)[] = [];
  const problems: Problem[] = [];

  differential.forEach((constraint, index) => {
    const id = constraint.id ?? constraint.path;
    const target = generation.find(id);
    targets.push(target?.id);
    if (!target) {
      problems.push(generation.unmade(id));
      return;
    }
    const extension = extensionNamed(constraint);
    if (extension) generation.describe(target, extension);
    generation.remember(target);
    merge(target, constraint);
    constrained.set(target.id as string, index);
  });
  generation.settleChoices();

  return {
    elements: generation.elements,
    constrained,
    targets,
    inherited: generation.inherited,
    added: generation.added,
    settled: generation.settled,
    missing: [...generation.missing],
    wanted: [...generation.wanted],
    problems,
  };
}

/** Whether the object `held` has every key of `stated` as `stated` has it. */
function holdsKeys(held: unknown, stated: object): boolean {
  return (
    held !== null &&
    typeof held === "object" &&
    Object.entries(stated).every(([key, value]) =>
      same((held as Record<string, unknown>)[key], value),
    )
  );
}

/**
 * Whether `held` says everything `stated` does: each key of an object, and each
 * item of a list (a type, an invariant) as far as `stated` describes it.
 */
function says(held: unknown, stated: unknown): boolean {
  if (Array.isArray(stated)) {
    return (
      Array.isArray(held) &&
      stated.every((item: unknown) =>
        held.some((other: unknown) =>
          item !== null && typeof item === "object"
            ? holdsKeys(other, item)
            : same(other, item),
        ),
      )
    );
  }
  if (stated !== null && typeof stated === "object") {
    return holdsKeys(held, stated);
  }
  return same(held, stated);
}

/** What a resource is validated against: a snapshot without it is not the profile. */
const VALIDATED =
  /^(min|max|type|binding|slicing|constraint|maxLength|mustSupport|(fixed|pattern|minValue|maxValue)[A-Z].*)$/;

/**
 * Whether the snapshot stored with `profile` leaves out something its
 * differential says: it was written before the differential was changed, by
 * other than this editor.
 */
export function snapshotIsStale(
  profile: Profile,
  generated: Generated,
): boolean {
  const stored = new Map<string | undefined, Element>();
  for (const element of withIds(profile.snapshot?.element ?? [])) {
    stored.set(element.id, element);
  }
  return (profile.differential?.element ?? []).some((stated, index) => {
    const id = generated.targets[index];
    // An element the base does not have is a problem said of the profile.
    if (id === undefined) return false;
    const held = stored.get(id);
    return (
      !held ||
      Object.entries(stated).some(
        ([key, value]) => VALIDATED.test(key) && !says(held[key], value),
      )
    );
  });
}

/**
 * Whether `generated` would come out otherwise once what was asked for arrives:
 * it lacks a definition it needs, or one it would say more with (the definition
 * of an extension) that is not known to be `unavailable`.
 */
export function awaitsDefinitions(
  generated: Generated,
  unavailable: ReadonlySet<string>,
): boolean {
  return (
    generated.missing.length > 0 ||
    generated.wanted.some((url) => !unavailable.has(url))
  );
}

/**
 * The snapshot of the definition at `canonical`: its own, or for a profile saved
 * without one, generated from what it derives from. One that takes its own
 * snapshot to generate (`seen`: it derives from itself, or an element of it is
 * typed by it) has none.
 */
export function snapshotOf(
  canonical: string,
  definitions: Definitions,
  seen: ReadonlySet<string> = new Set(),
): { elements: Element[] } | { missing: string } {
  const url = withoutVersion(canonical);
  const definition = definitions.get(url);
  if (!definition) return { missing: url };
  const own = definition.snapshot?.element;
  if (own?.length) return { elements: withIds(own) };
  if (!definition.baseDefinition || seen.has(url)) return { elements: [] };
  const within = new Set([...seen, url]);
  const base = snapshotOf(definition.baseDefinition, definitions, within);
  if ("missing" in base) return base;
  const generated = generateSnapshot(
    base.elements,
    withIds(definition.differential?.element ?? []),
    definitions,
    within,
  );
  return generated.missing.length > 0
    ? { missing: generated.missing[0] }
    : { elements: generated.elements };
}

/**
 * The snapshot a definition was stored with, to show it as it is: for the
 * definition of a type, which no differential is applied to here.
 */
export function storedSnapshot(profile: Profile): Generated | undefined {
  const stored = profile.snapshot?.element;
  if (!stored?.length) return undefined;
  return {
    elements: withIds(stored),
    constrained: new Map(),
    targets: [],
    inherited: new Map(),
    added: new Set(),
    settled: new Set(),
    missing: [],
    wanted: [],
    problems: [],
  };
}

/** The differential in the order of the snapshot, as it is written. */
export function sortDifferential(
  differential: readonly Element[],
  generated: Generated,
): Element[] {
  const position = new Map<string, number>();
  generated.elements.forEach((element, index) =>
    position.set(element.id as string, index),
  );
  return (
    differential
      .map((element, index) => {
        const target = generated.targets[index];
        return {
          element,
          index,
          // What constrains nothing keeps its place at the end.
          at: position.get(target ?? "") ?? Infinity,
        };
      })
      // In place, then as written: a difference that is neither is a tie.
      .sort((a, b) => a.at - b.at || a.index - b.index)
      .map((entry) => entry.element)
  );
}

/**
 * `profile` with `differential` as its differential and the snapshot that makes,
 * which is how every edit is applied.
 */
export function withDifferential(
  profile: Profile,
  base: readonly Element[],
  differential: readonly Element[],
  definitions: Definitions,
): { profile: Profile; generated: Generated } {
  const root = base[0]?.id ?? base[0]?.path;
  // A differential has at least one element: the root says nothing and is always valid.
  const stated =
    root === undefined ||
    differential.some((element) => (element.id ?? element.path) === root)
      ? differential
      : [{ id: root, path: root }, ...differential];
  const first = generateSnapshot(base, stated, definitions);
  const sorted = sortDifferential(stated, first);
  const generated = sorted.every((element, index) => element === stated[index])
    ? first
    : generateSnapshot(base, sorted, definitions);
  return {
    profile: {
      ...profile,
      differential: { element: sorted },
      snapshot: { element: generated.elements },
    },
    generated,
  };
}

const IDENTITY = new Set(["id", "path", "sliceName"]);

/**
 * The differential with `patch` applied to what it says of `target`, an element of
 * the snapshot or one its type defines. A property set to `undefined`, or to what
 * the element inherits anyway, is no longer stated; an element left stating nothing
 * is dropped, unless it is the root or a slice the profile adds.
 */
export function constrain(
  differential: readonly Element[],
  generated: Generated,
  target: Element,
  patch: Record<string, unknown>,
): Element[] {
  const id = target.id as string;
  const index =
    generated.constrained.get(id) ??
    differential.findIndex((element) => element.id === id);
  const { slice } = lastSegment(id);
  const fresh: Element = { id, path: target.path };
  if (slice !== undefined) fresh.sliceName = slice;
  const next: Element = index >= 0 ? { ...differential[index] } : fresh;
  const inherited = generated.inherited.get(id) ?? target;
  for (const [key, value] of Object.entries(patch)) {
    if (value === undefined || same(value, inherited[key])) delete next[key];
    else next[key] = value;
  }

  const states = Object.keys(next).some((key) => !IDENTITY.has(key));
  const keep =
    states ||
    !id.includes(".") ||
    (slice !== undefined && generated.added.has(id));
  const result = differential.slice();
  if (index >= 0) {
    if (keep) result[index] = next;
    else result.splice(index, 1);
  } else if (keep) {
    result.push(next);
  }
  return result;
}

/** The differential with a slice `name` of `holder`, starting from `initial`. */
export function addSlice(
  differential: readonly Element[],
  holder: Element,
  name: string,
  initial: Partial<Element> = {},
): Element[] {
  return [
    ...differential,
    {
      id: `${holder.id}:${name}`,
      path: holder.path,
      sliceName: name,
      ...initial,
    },
  ];
}

/** Whether differential element `index` is about `id` or something below it. */
function concerns(
  differential: readonly Element[],
  generated: Generated,
  index: number,
  id: string,
): boolean {
  const raw = differential[index].id ?? differential[index].path;
  const target = generated.targets[index] ?? raw;
  return target === id || isUnder(target, id) || raw === id || isUnder(raw, id);
}

/** The differential without everything it says of `id` and what is below it. */
export function removeConstraints(
  differential: readonly Element[],
  generated: Generated,
  id: string,
): Element[] {
  return differential.filter(
    (_, index) => !concerns(differential, generated, index, id),
  );
}

/** The differential without what it says of `id` itself; what is below it stays. */
export function resetElement(
  differential: readonly Element[],
  generated: Generated,
  id: string,
): Element[] {
  const index = generated.constrained.get(id);
  if (index === undefined || !id.includes(".")) return differential.slice();
  return differential.filter((_, at) => at !== index);
}

/**
 * The differential without the slicing of `holder`, and without the slices the
 * profile added to it, which mean nothing once the element is not sliced.
 */
export function removeSlicing(
  differential: readonly Element[],
  generated: Generated,
  holder: Element,
): Element[] {
  const id = holder.id as string;
  const own = generated.constrained.get(id);
  const result: Element[] = [];
  differential.forEach((element, index) => {
    const target = generated.targets[index] ?? element.id ?? element.path;
    if (target.startsWith(`${id}:`)) {
      const end = target.indexOf(".", id.length);
      if (generated.added.has(end === -1 ? target : target.slice(0, end)))
        return;
    }
    if (index !== own) {
      result.push(element);
      return;
    }
    const { slicing, ...rest } = element;
    const states = Object.keys(rest).some((key) => !IDENTITY.has(key));
    if (states || !id.includes(".")) result.push(rest as Element);
  });
  return result;
}

/**
 * The differential with the slice `id` called `name` among the slices beside it
 * instead. A slice of a slice (`:outer/inner`) stays a slice of the same one.
 */
export function renameSlice(
  differential: readonly Element[],
  id: string,
  name: string,
): Element[] {
  const own = ownSliceName(id);
  if (own === undefined) return differential.slice();
  const renamed = `${id.slice(0, id.length - own.length)}${name}`;
  const sliceName = lastSegment(renamed).slice as string;
  return differential.map((element) => {
    const raw = element.id ?? element.path;
    if (raw === id) return { ...element, id: renamed, sliceName };
    if (!isUnder(raw, id)) return element;
    const next = { ...element, id: renamed + raw.slice(id.length) };
    // A slice of the renamed slice is named after it.
    if (raw.charAt(id.length) === "/" && !raw.slice(id.length).includes(".")) {
      next.sliceName = sliceName + raw.slice(id.length);
    }
    return next;
  });
}

/** `min..max`, as a profile's tables write a cardinality. */
export function cardinality(element: Element): string {
  return `${element.min ?? 0}..${element.max ?? "*"}`;
}

function shortName(canonical: string): string {
  const url = withoutVersion(canonical);
  return url.slice(url.lastIndexOf("/") + 1);
}

/** The types of an element in a line: `Reference(Patient | Group)`. */
export function typeSummary(element: Element): string {
  if (element.contentReference) {
    return `as ${element.contentReference.slice(element.contentReference.indexOf("#") + 1)}`;
  }
  return (element.type ?? [])
    .map((type) => {
      const code = typeName(type);
      const of = type.profile?.length ? type.profile : type.targetProfile;
      return of?.length ? `${code}(${of.map(shortName).join(" | ")})` : code;
    })
    .join(" | ");
}

/** Whether `element` has, or by its type could have, something below it. */
function couldHaveChildren(element: Element): boolean {
  if (element.contentReference) return true;
  const types = element.type ?? [];
  return (
    types.length === 1 &&
    (Boolean(types[0].profile?.length) || !isPrimitive(types[0].code))
  );
}

interface Node {
  element: Element;
  children: Node[];
  slices: Node[];
}

/** The elements as a tree: each under its parent, a slice under what it slices. */
function nest(elements: readonly Element[], rootHolder?: string): Node[] {
  const nodes = new Map<string, Node>();
  const roots: Node[] = [];
  for (const element of elements) {
    const id = element.id as string;
    const node: Node = { element, children: [], slices: [] };
    nodes.set(id, node);
    const holder = holderId(id);
    const parent =
      holder === undefined || holder === rootHolder
        ? undefined
        : nodes.get(holder);
    if (!parent) roots.push(node);
    else if (isSlice(id)) parent.slices.push(node);
    else parent.children.push(node);
  }
  return roots;
}

export interface RowOptions {
  /** The keys of the rows that are open. */
  expanded: ReadonlySet<string>;
  /** Which elements to show; with anything but `all`, what holds them is opened. */
  show?: "all" | "constrained" | "mustSupport";
  /** Text an element's name, id or description must contain. */
  query?: string;
  /** Definitions asked for that the project does not hold. */
  unavailable?: ReadonlySet<string>;
}

/** Every element that holds one of `ids`, however far above it. */
function holdersOf(ids: Iterable<string>): Set<string> {
  const holders = new Set<string>();
  for (const id of ids) {
    for (
      let holder = holderId(id);
      holder !== undefined && !holders.has(holder);
      holder = holderId(holder)
    ) {
      holders.add(holder);
    }
  }
  return holders;
}

/** The ids of the elements `options` asks for, or nothing when it asks for all. */
function matching(
  generated: Generated,
  options: RowOptions,
): Set<string> | undefined {
  const show = options.show ?? "all";
  const query = options.query?.trim().toLowerCase() ?? "";
  if (show === "all" && query === "") return undefined;
  const matched = new Set<string>();
  for (const element of generated.elements) {
    const id = element.id as string;
    if (show === "constrained" && !generated.constrained.has(id)) continue;
    if (show === "mustSupport" && element.mustSupport !== true) continue;
    const named =
      query === "" ||
      id.toLowerCase().includes(query) ||
      (element.short ?? "").toLowerCase().includes(query);
    if (named) matched.add(id);
  }
  return matched;
}

/** The rows of the element tree, as they are worked out from a snapshot. */
class Rows {
  readonly rows: Row[] = [];
  readonly missing = new Set<string>();
  private readonly generated: Generated;
  private readonly definitions: Definitions;
  private readonly open: ReadonlySet<string>;
  private readonly constrainedBelow: Set<string>;
  /** With a filter: the elements it asks for, and the ones that hold them. */
  private readonly matched: Set<string> | undefined;
  private readonly matchedBelow: Set<string>;
  private readonly byId = new Map<string, Element>();
  private readonly unavailable: ReadonlySet<string> | undefined;

  constructor(
    generated: Generated,
    definitions: Definitions,
    options: RowOptions,
  ) {
    this.generated = generated;
    this.definitions = definitions;
    this.open = options.expanded;
    this.unavailable = options.unavailable;
    this.constrainedBelow = holdersOf(generated.constrained.keys());
    this.matched = matching(generated, options);
    this.matchedBelow = holdersOf(this.matched ?? []);
    for (const element of generated.elements) {
      this.byId.set(element.id as string, element);
    }
  }

  /** Whether the filter, if there is one, shows the element or something in it. */
  private shows(id: string): boolean {
    return (
      this.matched === undefined ||
      this.matched.has(id) ||
      this.matchedBelow.has(id)
    );
  }

  emit(node: Node, depth: number, virtual: boolean): void {
    const { element } = node;
    const id = element.id as string;
    if (!this.shows(id)) return;

    const sliced = node.slices.length > 0 || element.slicing !== undefined;
    const expandable =
      node.children.length > 0 || sliced || couldHaveChildren(element);
    const { generated } = this;
    const row: Row = {
      key: id,
      id,
      kind: isSlice(id) ? "slice" : "element",
      label: lastSegment(id).slice ?? lastSegment(id).name,
      depth,
      element,
      inherited: generated.inherited.get(id) ?? element,
      virtual,
      constrained: generated.constrained.has(id),
      constrainedBelow: this.constrainedBelow.has(id),
      expandable,
      // A filter opens what holds a match.
      expanded:
        expandable &&
        (this.open.has(id) ||
          (this.matched !== undefined && this.matchedBelow.has(id))),
      pending: false,
      removable: isSlice(id) && generated.added.has(id),
      matches: this.matchesOf(id),
    };
    this.rows.push(row);
    if (!row.expanded) return;

    if (sliced) {
      this.common(node, row, virtual);
      for (const slice of node.slices) this.emit(slice, depth + 1, virtual);
    } else {
      this.below(node, row, depth + 1, virtual);
    }
  }

  /**
   * What tells the slice `id` apart where that is said below it (its `code`, its
   * `system`): the slice's own value shows with the slice already.
   */
  private matchesOf(id: string): string[] {
    if (!isSlice(id)) return [];
    const holder = this.byId.get(holderId(id) as string);
    const said: string[] = [];
    for (const { path } of holder?.slicing?.discriminator ?? []) {
      if (path === "$this" || !path.split(".").every((step) => STEP.test(step)))
        continue;
      const held = heldValue(this.byId.get(`${id}.${path}`) ?? { path: "" });
      if (held) {
        said.push(
          `${path} ${held.kind === "fixed" ? "=" : "~"} ${valueSummary(held.value)}`,
        );
      }
    }
    return said;
  }

  /** The children of `node` under the row `owner`: the snapshot's, or its type's. */
  private below(node: Node, owner: Row, depth: number, virtual: boolean): void {
    const { element } = node;
    if (node.children.length > 0) {
      for (const child of node.children) this.emit(child, depth, virtual);
      return;
    }
    if (this.matched !== undefined || !couldHaveChildren(element)) return;
    // As generating the snapshot would make them once one is constrained.
    const children = childrenOf(
      this.generated.elements,
      element,
      this.definitions,
      this.generated,
    );
    if ("missing" in children) {
      if (this.unavailable?.has(children.missing)) {
        owner.unavailable = children.missing;
      } else {
        this.missing.add(children.missing);
        owner.pending = true;
      }
    } else if ("elements" in children) {
      for (const child of nest(children.elements, element.id)) {
        this.emit(child, depth, true);
      }
    }
  }

  /** What a sliced element says of its children, which holds for every slice. */
  private common(node: Node, row: Row, virtual: boolean): void {
    if (node.children.length === 0 && !couldHaveChildren(node.element)) return;
    // A choice that is one type only by a slice it requires has its children
    // under that slice: of the choice itself the profile still says any type.
    if (node.children.length === 0 && this.generated.settled.has(row.id)) {
      return;
    }
    const filtering = this.matched !== undefined;
    if (
      filtering &&
      !node.children.some((child) => this.shows(child.element.id as string))
    ) {
      return;
    }
    const key = `${row.id}#common`;
    const common: Row = {
      ...row,
      key,
      kind: "common",
      label: "All slices",
      depth: row.depth + 1,
      expandable: true,
      expanded: filtering || this.open.has(key),
      constrained: false,
      removable: false,
    };
    this.rows.push(common);
    if (common.expanded) this.below(node, common, row.depth + 2, virtual);
  }
}

/**
 * The rows of the element tree, top to bottom: the snapshot, each element under
 * its parent and each slice under the element it slices, with the children an open
 * row's type defines where the snapshot has none.
 */
export function buildRows(
  generated: Generated,
  definitions: Definitions,
  options: RowOptions,
): { rows: Row[]; missing: string[] } {
  const tree = new Rows(generated, definitions, options);
  for (const root of nest(generated.elements)) tree.emit(root, 0, false);
  return { rows: tree.rows, missing: [...tree.missing] };
}

const STRENGTH: Record<string, number> = {
  example: 0,
  preferred: 1,
  extensible: 2,
  required: 3,
};

const NAME = /^[A-Z]\w{0,254}$/;

type Say = (
  severity: Problem["severity"],
  message: string,
  element?: string,
) => void;

/** What the profile leaves out of what names it. */
function lintDetails(profile: Profile, say: Say): void {
  if (!profile.url) say("error", "The profile has no canonical URL.");
  if (!profile.name) say("error", "The profile has no name.");
  else if (!NAME.test(profile.name)) {
    say(
      "warning",
      "The name should start with a capital and hold only letters, digits and underscores.",
    );
  }
  if (!profile.baseDefinition) {
    say("error", "The profile does not say what it is a profile of.");
  }
  if (profile.type !== "Extension" || profile.derivation !== "constraint") {
    return;
  }
  if (!(profile.context as unknown[] | undefined)?.length) {
    say(
      "error",
      "An extension says where it may be used (under Details): on any element, or on the ones it names.",
    );
  }
  const url = profile.differential?.element.find(
    (element) => (element.id ?? element.path) === EXTENSION_URL,
  );
  if (profile.url && url?.fixedUri !== profile.url) {
    say(
      "error",
      "The url of an extension is fixed to the canonical URL of its definition.",
      EXTENSION_URL,
    );
  }
}

/** A cardinality, or a type, wider than the one the profile found. */
/** The type of an element that holds any resource. */
const ANY_RESOURCE = "Resource";

/**
 * The type the profile keeps of the type `allowed` of the base, among the types
 * it leaves the element (`current`): that type, or the resource it narrows
 * "any resource" to, which is the one type there the base does not name.
 */
export function keptType(
  allowed: ElementType,
  base: readonly ElementType[],
  current: readonly ElementType[],
): ElementType | undefined {
  const named = current.find((type) => type.code === allowed.code);
  if (named || allowed.code !== ANY_RESOURCE) return named;
  return current.find((type) => !base.some((was) => was.code === type.code));
}

/**
 * Whether an element the base allows the types `allowed` may be of the type
 * `name`: one of them, or a resource where the base allows any resource
 * (`Bundle.entry.resource` narrowed to `Composition`). Until the names of the
 * resource types are known (`resources` is empty), nothing is said against a
 * type there.
 */
function allowsType(
  allowed: ReadonlySet<string>,
  name: string,
  resources: ReadonlySet<string>,
): boolean {
  if (allowed.has(name)) return true;
  if (!allowed.has(ANY_RESOURCE)) return false;
  // `DomainResource` is no one resource's type: any that has a narrative.
  return (
    resources.size === 0 || resources.has(name) || name === "DomainResource"
  );
}

function lintRange(
  element: Element,
  was: Element,
  say: Say,
  resources: ReadonlySet<string>,
): void {
  const id = element.id as string;
  const min = element.min ?? 0;
  if (min > maxOf(element.max)) {
    say(
      "error",
      `The minimum (${min}) is above the maximum (${element.max}).`,
      id,
    );
  }
  if (min < (was.min ?? 0)) {
    say("error", `The minimum cannot go below the base's (${was.min}).`, id);
  }
  if (maxOf(element.max) > maxOf(was.max)) {
    say("error", `The maximum cannot go above the base's (${was.max}).`, id);
  }
  if (!was.type?.length) return;
  const allowed = new Set(was.type.map(typeName));
  for (const type of element.type ?? []) {
    if (!allowsType(allowed, typeName(type), resources)) {
      say("error", `${typeName(type)} is not a type the base allows here.`, id);
    }
  }
}

/** Invariants that share a key, and the profile's own that are not finished. */
function lintInvariants(element: Element, was: Element, say: Say): void {
  const keys = new Set<string>();
  for (const invariant of element.constraint ?? []) {
    if (keys.has(invariant.key)) {
      say("error", `Two invariants have the key ${invariant.key}.`, element.id);
    }
    keys.add(invariant.key);
    const own = !was.constraint?.some((other) => other.key === invariant.key);
    const finished = invariant.key && invariant.human && invariant.expression;
    if (own && !finished) {
      say(
        "error",
        "An invariant needs a key, a description and an expression.",
        element.id,
      );
    }
  }
}

/** What an element says that a profile may not say of `was`, what it found. */
function lintElement(
  element: Element,
  was: Element,
  say: Say,
  resources: ReadonlySet<string>,
): void {
  const id = element.id as string;
  lintRange(element, was, say, resources);
  const strength = STRENGTH[element.binding?.strength ?? ""] ?? -1;
  const wasStrength = STRENGTH[was.binding?.strength ?? ""];
  if (wasStrength !== undefined && strength < wasStrength) {
    say(
      "error",
      `The binding cannot be weaker than the base's (${was.binding?.strength}).`,
      id,
    );
  }
  if (valueKey(element, "fixed") && valueKey(element, "pattern")) {
    say("error", "An element has a fixed value or a pattern, not both.", id);
  }
  lintInvariants(element, was, say);
  if (was.mustSupport === true && element.mustSupport !== true) {
    say("error", "Must support cannot be taken back from the base.", id);
  }
}

/** What is wrong with how `element` is sliced into `slices`. */
function lintSlices(
  element: Element,
  slices: readonly Element[],
  added: ReadonlySet<string>,
  say: Say,
): void {
  const id = element.id as string;
  const discriminators = element.slicing?.discriminator ?? [];
  if (!element.slicing) {
    say("error", "It has slices but does not say how they are told apart.", id);
  } else if (
    discriminators.length === 0 &&
    slices.some((slice) => added.has(slice.id as string))
  ) {
    say(
      "warning",
      "Without a discriminator the slices cannot be told apart by their content.",
      id,
    );
  }
  if (
    discriminators.some((discriminator) => discriminator.type === "profile")
  ) {
    say(
      "warning",
      "The server does not evaluate profile discriminators yet: a resource with values here cannot be validated.",
      id,
    );
  }
  const least = slices.reduce((sum, slice) => sum + (slice.min ?? 0), 0);
  if (least > maxOf(element.max)) {
    say(
      "error",
      `Its slices need ${least} values between them, more than its maximum (${element.max}).`,
      id,
    );
  }
}

const NO_NAMES: ReadonlySet<string> = new Set();

/**
 * What is wrong with a profile as it stands: what it leaves out, and constraints
 * a profile may not make of its base (a profile narrows, it never widens).
 * `resources` is the names of the resource types, once they are known: an
 * element that holds any resource may be narrowed to one of them.
 */
export function lintProfile(
  profile: Profile,
  generated: Generated | undefined,
  resources: ReadonlySet<string> = NO_NAMES,
): Problem[] {
  const problems: Problem[] = [];
  const say: Say = (severity, message, element) =>
    problems.push({ severity, element, message });

  lintDetails(profile, say);
  if (!generated) return problems;
  problems.push(...generated.problems);

  const byId = new Map<string, Element>();
  const slices = new Map<string, Element[]>();
  for (const element of generated.elements) {
    const id = element.id as string;
    byId.set(id, element);
    if (isSlice(id)) {
      const holder = holderId(id) as string;
      slices.set(holder, [...(slices.get(holder) ?? []), element]);
    }
    const was = generated.inherited.get(id);
    if (was) lintElement(element, was, say, resources);
  }
  for (const [holder, held] of slices) {
    const element = byId.get(holder);
    if (element) lintSlices(element, held, generated.added, say);
  }
  return problems;
}

/** What a profile is called until its author names it, by the type it is of. */
const STARTING = {
  url: (type: string) =>
    `http://example.org/fhir/StructureDefinition/my-${type.toLowerCase()}`,
  name: (type: string) => `My${type}`,
  title: (type: string) => `My ${type}`,
} as const;

const EXTENSION_URL = "Extension.url";

/**
 * The differential of an extension's definition with its `url` element fixed to
 * `url`, as every extension's is: a value says which extension it is by it.
 */
function withFixedUrl(
  differential: readonly Element[],
  url: string | undefined,
): Element[] {
  const index = differential.findIndex(
    (element) => (element.id ?? element.path) === EXTENSION_URL,
  );
  const { fixedUri: _, ...rest } =
    index === -1
      ? { id: EXTENSION_URL, path: EXTENSION_URL }
      : differential[index];
  const next = (url ? { ...rest, fixedUri: url } : rest) as Element;
  const states = Object.keys(next).some((key) => !IDENTITY.has(key));
  const result = differential.slice();
  if (index === -1) {
    // Before what is said of its value, which follows it in the type.
    const value = result.findIndex((element) =>
      (element.id ?? element.path).startsWith("Extension.value"),
    );
    if (states) result.splice(value === -1 ? result.length : value, 0, next);
  } else if (states) result[index] = next;
  else result.splice(index, 1);
  return result;
}

/**
 * `profile` at the canonical `url`. The definition of an extension fixes its
 * `url` element to it, which follows unless the author fixed it to another.
 */
export function withUrl(profile: Profile, url: string): Profile {
  const { url: was, ...rest } = profile;
  const next = (url === "" ? rest : { ...profile, url }) as Profile;
  if (profile.type !== "Extension") return next;
  const differential = profile.differential?.element ?? [];
  const fixed = differential.find(
    (element) => (element.id ?? element.path) === EXTENSION_URL,
  )?.fixedUri;
  if (fixed !== undefined && fixed !== was) return next;
  return {
    ...next,
    differential: { element: withFixedUrl(differential, url || undefined) },
  };
}

/**
 * `profile` derived from `base`, another definition of the type it is of. Its
 * snapshot was generated from the base it had, so it is not kept: one is
 * generated from the new base once that is read, and none is saved for a base
 * that is not found.
 */
export function withBase(profile: Profile, base: string): Profile {
  const { snapshot: _, ...rest } = profile;
  return { ...rest, baseDefinition: base };
}

/**
 * `profile` as a profile of `type` derived from `base`. What it said was of the
 * old type's elements, so it starts over; the names the editor gave it follow
 * the type. `kind` is what kind of type that is, when it is known.
 */
export function retyped(
  profile: Profile,
  type: string,
  base: string,
  kind?: string,
): Profile {
  const { snapshot: _, context, ...rest } = profile;
  const was = profile.type ?? "";
  const next: Profile = { ...rest, type, baseDefinition: base };
  if (kind) next.kind = kind;
  for (const key of ["url", "name", "title"] as const) {
    if (profile[key] === STARTING[key](was)) next[key] = STARTING[key](type);
  }
  const root: Element = { id: type, path: type };
  if (type !== "Extension") {
    return { ...next, differential: { element: [root] } };
  }
  return {
    ...next,
    // An extension says where it may be used: anywhere, until it is narrowed.
    context: context ?? [{ type: "element", expression: "Element" }],
    differential: { element: withFixedUrl([root], next.url) },
  };
}

/** What kind of type `type` is, as a StructureDefinition's `kind` says it. */
export function kindOf(
  type: string,
  resources: ReadonlySet<string>,
): string | undefined {
  // Not known until the names of the resource types are.
  if (resources.size === 0) return undefined;
  if (resources.has(type)) return "resource";
  return /^[a-z]/.test(type) ? "primitive-type" : "complex-type";
}

/**
 * Whether the profile is of a resource type, by the names of the resource
 * types once they are known and by what the profile says it is until then.
 * Test data is a resource: only such a profile can be validated with it.
 */
export function isOfResource(
  profile: Profile,
  resources: ReadonlySet<string>,
): boolean {
  return (kindOf(profile.type ?? "", resources) ?? profile.kind) === "resource";
}

/** A profile of `type` that constrains nothing yet. */
export function newProfile(type = "Patient", fhirVersion?: string): Profile {
  return {
    resourceType: "StructureDefinition",
    url: STARTING.url(type),
    name: STARTING.name(type),
    title: STARTING.title(type),
    status: "draft",
    ...(fhirVersion ? { fhirVersion } : {}),
    kind: "resource",
    abstract: false,
    type,
    baseDefinition: CORE + type,
    derivation: "constraint",
    differential: { element: [{ id: type, path: type }] },
  };
}
