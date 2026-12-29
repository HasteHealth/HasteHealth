/**
 * The parts of a CodeSystem and a ValueSet the terminology editors read and write.
 *
 * They are declared here, loosely, rather than taken from a release's generated
 * types: the editors work on R4 and R5 resources alike, and must keep whatever
 * else a resource carries that they do not know about.
 */

export interface Coding {
  system?: string;
  version?: string;
  code?: string;
  display?: string;
}

/** Another way to say a concept: in another language, or for another use. */
export interface Designation {
  language?: string;
  use?: Coding;
  value: string;
  [key: string]: unknown;
}

export type PropertyType =
  | "code"
  | "Coding"
  | "string"
  | "integer"
  | "boolean"
  | "dateTime"
  | "decimal";

/** A property the concepts of a code system may carry. */
export interface PropertyDefinition {
  code: string;
  uri?: string;
  description?: string;
  type: PropertyType;
}

/** A value of a property on one concept, under `value[x]`. */
export interface ConceptProperty {
  code: string;
  [key: string]: unknown;
}

export interface Concept {
  code: string;
  display?: string;
  definition?: string;
  designation?: Designation[];
  property?: ConceptProperty[];
  /** The concepts below this one. */
  concept?: Concept[];
  [key: string]: unknown;
}

export interface CodeSystem {
  resourceType: "CodeSystem";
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
  caseSensitive?: boolean;
  /** The value set of every code of the system. */
  valueSet?: string;
  hierarchyMeaning?: string;
  content?: string;
  supplements?: string;
  count?: number;
  filter?: { code: string; operator?: string[]; [key: string]: unknown }[];
  property?: PropertyDefinition[];
  concept?: Concept[];
  [key: string]: unknown;
}

/** A code a value set names. */
export interface ValueSetConcept {
  code: string;
  display?: string;
  designation?: Designation[];
  [key: string]: unknown;
}

export interface ValueSetFilter {
  property: string;
  op: string;
  value: string;
}

/** One `compose.include` or `compose.exclude`: the codes it selects. */
export interface ComposeRule {
  system?: string;
  version?: string;
  concept?: ValueSetConcept[];
  filter?: ValueSetFilter[];
  valueSet?: string[];
  [key: string]: unknown;
}

export interface Compose {
  lockedDate?: string;
  inactive?: boolean;
  include: ComposeRule[];
  exclude?: ComposeRule[];
  [key: string]: unknown;
}

/** A code of an expansion, and the codes under it. */
export interface ExpansionContains {
  system?: string;
  version?: string;
  abstract?: boolean;
  inactive?: boolean;
  code?: string;
  display?: string;
  contains?: ExpansionContains[];
}

export interface ValueSet {
  resourceType: "ValueSet";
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
  immutable?: boolean;
  compose?: Compose;
  expansion?: {
    total?: number;
    contains?: ExpansionContains[];
    [key: string]: unknown;
  };
  [key: string]: unknown;
}

/** Something wrong with a resource, said of the part it is about. */
export interface Problem {
  severity: "error" | "warning";
  message: string;
  /** What it is about: the key of a concept's row, or of a rule. */
  at?: string;
}
