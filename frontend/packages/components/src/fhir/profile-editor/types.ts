/**
 * The parts of a StructureDefinition the profile editor reads and writes.
 *
 * They are declared here, loosely, rather than taken from a release's generated
 * types: the editor works on R4 and R5 profiles alike, edits elements by name
 * (`fixedUri`, `patternCodeableConcept`) and must keep whatever else a profile
 * carries that it does not know about.
 */

/** One type an element may take. */
export interface ElementType {
  code: string;
  /** Profiles the value must conform to (one of them). */
  profile?: string[];
  /** For a Reference or canonical: what it may point at. */
  targetProfile?: string[];
  aggregation?: string[];
  versioning?: string;
  [key: string]: unknown;
}

export type DiscriminatorType =
  | "value"
  | "exists"
  | "pattern"
  | "type"
  | "profile";

export interface Discriminator {
  type: DiscriminatorType;
  path: string;
}

export type SlicingRules = "closed" | "open" | "openAtEnd";

export interface Slicing {
  discriminator?: Discriminator[];
  description?: string;
  ordered?: boolean;
  rules: SlicingRules;
}

export type BindingStrength =
  | "required"
  | "extensible"
  | "preferred"
  | "example";

export interface Binding {
  strength: BindingStrength;
  description?: string;
  valueSet?: string;
  [key: string]: unknown;
}

export interface Invariant {
  key: string;
  requirements?: string;
  severity: "error" | "warning";
  human: string;
  expression?: string;
  source?: string;
  [key: string]: unknown;
}

/** An ElementDefinition, of a snapshot or a differential. */
export interface Element {
  id?: string;
  path: string;
  sliceName?: string;
  slicing?: Slicing;
  short?: string;
  definition?: string;
  comment?: string;
  requirements?: string;
  alias?: string[];
  min?: number;
  max?: string;
  base?: { path: string; min: number; max: string };
  contentReference?: string;
  type?: ElementType[];
  maxLength?: number;
  condition?: string[];
  constraint?: Invariant[];
  mustSupport?: boolean;
  isModifier?: boolean;
  isSummary?: boolean;
  binding?: Binding;
  /** `fixed[x]`, `pattern[x]` and everything else an element may carry. */
  [key: string]: unknown;
}

/** A StructureDefinition. */
export interface Profile {
  resourceType: "StructureDefinition";
  id?: string;
  url?: string;
  version?: string;
  name?: string;
  title?: string;
  status?: string;
  experimental?: boolean;
  publisher?: string;
  description?: string;
  purpose?: string;
  fhirVersion?: string;
  kind?: string;
  abstract?: boolean;
  type?: string;
  baseDefinition?: string;
  derivation?: string;
  snapshot?: { element: Element[] };
  differential?: { element: Element[] };
  [key: string]: unknown;
}

/** The definitions loaded so far, by canonical URL. */
export interface Definitions {
  get(url: string): Profile | undefined;
}

/** Something wrong with a profile, said of the element it is about. */
export interface Problem {
  severity: "error" | "warning";
  /** The id of the element, when the problem is one element's. */
  element?: string;
  message: string;
}

/** A snapshot generated from a base definition and a differential. */
export interface Generated {
  /** The base's elements with the differential applied, in snapshot order. */
  elements: Element[];
  /** By snapshot element id: the index of the differential element constraining it. */
  constrained: Map<string, number>;
  /** By differential index: the id of the snapshot element it constrains, if any. */
  targets: (string | undefined)[];
  /** By snapshot element id: the element before the differential was applied. */
  inherited: Map<string, Element>;
  /** The ids of the slices the profile adds: the ones it may rename and remove. */
  added: Set<string>;
  /**
   * The ids of the choices that came out as one type because the profile
   * requires a slice of that type, though it does not narrow the choice itself.
   */
  settled: Set<string>;
  /** Canonicals the differential needs that `definitions` does not hold. */
  missing: string[];
  /**
   * Canonicals that would say more of an element made without them: the
   * definition of an extension, which describes the slice for it.
   */
  wanted: string[];
  problems: Problem[];
}

/** What a row of the element tree stands for. */
export type RowKind =
  /** An element. */
  | "element"
  /** A slice of the element above it. */
  | "slice"
  /** The children of a sliced element that apply to every slice. */
  | "common";

/** A row of the element tree. */
export interface Row {
  /** Unique among the rows. */
  key: string;
  /** The id of the element the row is about. */
  id: string;
  kind: RowKind;
  label: string;
  depth: number;
  /** The element as the profile leaves it. */
  element: Element;
  /** The element as the profile found it. */
  inherited: Element;
  /** Not in the snapshot: shown from its type's definition until constrained. */
  virtual: boolean;
  /** The profile says something about this element. */
  constrained: boolean;
  /** The profile says something about an element below this one. */
  constrainedBelow: boolean;
  expandable: boolean;
  expanded: boolean;
  /** Its children are waiting on a definition being loaded. */
  pending: boolean;
  /** The definition its children are read from, when the project has none such. */
  unavailable?: string;
  /** The profile added this slice; an inherited one can only be constrained. */
  removable: boolean;
  /** For a slice: what tells it apart, where an element below it says so. */
  matches: string[];
}
