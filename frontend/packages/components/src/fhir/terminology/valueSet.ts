/**
 * What a ValueSet is, apart from how it is drawn: the rules that say which
 * codes it holds, the codes a server expands them to, and what is wrong with it
 * as it stands.
 */
import type {
  Compose,
  ComposeRule,
  ExpansionContains,
  Problem,
  ValueSet,
  ValueSetConcept,
} from "./types";

/** Which of a value set's two lists a rule is in. */
export type RuleList = "include" | "exclude";

/** How a rule selects its codes. */
export type RuleKind =
  /** Every code of a code system. */
  | "all"
  /** The codes it lists. */
  | "codes"
  /** The codes of a code system that its filters match. */
  | "filter"
  /** The codes of other value sets. */
  | "valueSets";

export function ruleKind(rule: ComposeRule): RuleKind {
  if (rule.system === undefined && rule.valueSet !== undefined) {
    return "valueSets";
  }
  if (rule.concept?.length) return "codes";
  if (rule.filter?.length) return "filter";
  return "all";
}

/** The key of a rule, for its card and for what is said of it. */
export function ruleKey(list: RuleList, index: number): string {
  return `${list}:${index}`;
}

export function rulesOf(valueSet: ValueSet, list: RuleList): ComposeRule[] {
  return valueSet.compose?.[list] ?? [];
}

/**
 * The value set with `compose` in place of its own, and without the expansion
 * stored with it: that was of the rules as they were.
 */
export function withCompose(
  valueSet: ValueSet,
  compose: Compose | undefined,
): ValueSet {
  const { expansion: _, compose: __, ...rest } = valueSet;
  return (compose ? { ...rest, compose } : rest) as ValueSet;
}

/** The value set with `rules` as one of its lists. */
function withRules(
  valueSet: ValueSet,
  list: RuleList,
  rules: ComposeRule[],
): ValueSet {
  const compose: Partial<Compose> = {
    include: [],
    ...valueSet.compose,
    [list]: rules,
  };
  if (compose.exclude?.length === 0) delete compose.exclude;
  if (compose.include?.length || compose.exclude) {
    return withCompose(valueSet, compose as Compose);
  }
  // With no rule left there is nothing to compose, unless it says something
  // of the rules to come (a locked date, an extension): that is not lost with
  // the last rule, and is said to be a problem until there is a rule again.
  delete compose.include;
  return withCompose(
    valueSet,
    Object.keys(compose).length > 0 ? (compose as Compose) : undefined,
  );
}

export function addRule(
  valueSet: ValueSet,
  list: RuleList,
  rule: ComposeRule,
): ValueSet {
  return withRules(valueSet, list, [...rulesOf(valueSet, list), rule]);
}

export function setRule(
  valueSet: ValueSet,
  list: RuleList,
  index: number,
  rule: ComposeRule,
): ValueSet {
  return withRules(
    valueSet,
    list,
    rulesOf(valueSet, list).map((other, at) => (at === index ? rule : other)),
  );
}

export function removeRule(
  valueSet: ValueSet,
  list: RuleList,
  index: number,
): ValueSet {
  return withRules(
    valueSet,
    list,
    rulesOf(valueSet, list).filter((_, at) => at !== index),
  );
}

/** Moves a rule one place up (`-1`) or down (`1`) in its list. */
export function moveRule(
  valueSet: ValueSet,
  list: RuleList,
  index: number,
  delta: -1 | 1,
): ValueSet {
  const rules = rulesOf(valueSet, list).slice();
  const to = index + delta;
  if (to < 0 || to >= rules.length) return valueSet;
  [rules[index], rules[to]] = [rules[to], rules[index]];
  return withRules(valueSet, list, rules);
}

/** `rule` without the keys whose value is empty. */
function compactRule(rule: ComposeRule): ComposeRule {
  const next: ComposeRule = { ...rule };
  for (const [key, value] of Object.entries(next)) {
    const empty =
      value === undefined || (Array.isArray(value) && value.length === 0);
    // An empty system is kept: it is what makes this a code system's rule.
    if (empty || (value === "" && key !== "system")) delete next[key];
  }
  return next;
}

/**
 * The rule selecting its codes another way. A rule lists codes or filters
 * them, never both, so what the other way had is dropped.
 */
export function withKind(rule: ComposeRule, kind: RuleKind): ComposeRule {
  const { concept, filter, ...rest } = rule;
  if (kind === "codes") return compactRule({ ...rest, concept });
  if (kind === "filter") {
    return {
      ...rest,
      filter: filter?.length
        ? filter
        : [{ property: "concept", op: "is-a", value: "" }],
    };
  }
  return compactRule(rest);
}

/** The codes of a rule with `added`: a code already listed keeps its place. */
export function withCodes(
  rule: ComposeRule,
  added: readonly ValueSetConcept[],
): ComposeRule {
  const concepts = (rule.concept ?? []).slice();
  const at = new Map(concepts.map((concept, index) => [concept.code, index]));
  for (const concept of added) {
    const index = at.get(concept.code);
    if (index === undefined) {
      at.set(concept.code, concepts.length);
      concepts.push(concept);
    } else if (concept.display && !concepts[index].display) {
      concepts[index] = { ...concepts[index], display: concept.display };
    }
  }
  return { ...rule, concept: concepts };
}

function complete(rule: ComposeRule): ComposeRule | undefined {
  const valueSets = rule.valueSet?.filter((url) => url.trim() !== "");
  const filters = rule.filter?.filter(
    (filter) => filter.property && filter.op && filter.value,
  );
  // A rule whose filters are all unfinished would select the whole system.
  if (rule.filter?.length && !filters?.length) return undefined;
  const next = compactRule({
    ...rule,
    concept: rule.concept?.filter((concept) => concept.code),
    filter: filters,
    valueSet: valueSets,
  });
  if (!next.system) delete next.system;
  return next.system || next.valueSet ? next : undefined;
}

/**
 * The value set to ask a server to expand: its rules as far as they are
 * finished, and no more of it than an expansion is made from. A rule still
 * being written (no code system yet, a filter with no value) is left out
 * rather than refused; what names and describes the value set is left out so
 * that editing it expands nothing again.
 */
export function previewOf(valueSet: ValueSet): ValueSet {
  const finished = (list: RuleList) =>
    rulesOf(valueSet, list)
      .map(complete)
      .filter((rule): rule is ComposeRule => rule !== undefined);
  const include = finished("include");
  const exclude = finished("exclude");
  const next: ValueSet = {
    resourceType: "ValueSet",
    // A value set has a status, and one that includes itself is found by its URL.
    status: valueSet.status ?? "draft",
  };
  if (valueSet.url) next.url = valueSet.url;
  if (valueSet.version) next.version = valueSet.version;
  if (include.length === 0) return next;
  const compose: Compose = { ...valueSet.compose, include };
  if (exclude.length > 0) compose.exclude = exclude;
  else delete compose.exclude;
  return { ...next, compose };
}

/** A code of an expansion, as a row of its table. */
export interface ExpansionRow {
  system?: string;
  code: string;
  display?: string;
  /** How far under other codes it is. */
  depth: number;
  abstract?: boolean;
  inactive?: boolean;
}

/** The codes of an expansion, top to bottom. */
export function expansionRows(
  contains: readonly ExpansionContains[] | undefined,
  depth = 0,
  rows: ExpansionRow[] = [],
): ExpansionRow[] {
  for (const entry of contains ?? []) {
    if (entry.code !== undefined) {
      rows.push({
        system: entry.system,
        code: entry.code,
        display: entry.display,
        depth,
        abstract: entry.abstract,
        inactive: entry.inactive,
      });
    }
    expansionRows(entry.contains, depth + 1, rows);
  }
  return rows;
}

/** The rows whose code, display or system contains `query`. */
export function searchExpansion(
  rows: readonly ExpansionRow[],
  query: string,
): readonly ExpansionRow[] {
  const text = query.trim().toLowerCase();
  if (text === "") return rows;
  return rows.filter(
    (row) =>
      row.code.toLowerCase().includes(text) ||
      (row.display ?? "").toLowerCase().includes(text) ||
      (row.system ?? "").toLowerCase().includes(text),
  );
}

/** A code the value set is expected to hold, or not to. */
export interface CodeCheck {
  id: string;
  /** Left out, the code of any system counts. */
  system?: string;
  code: string;
  expect: "in" | "out";
}

export interface CheckOutcome {
  /** The expansion is as the check expects. */
  pass: boolean;
  /** The code is in the expansion. */
  found: boolean;
  display?: string;
}

/**
 * What an expansion makes of each check, by its id. The codes of the systems
 * in `insensitive` are the same whatever their case, as those systems say.
 */
export function runChecks(
  checks: readonly CodeCheck[],
  rows: readonly ExpansionRow[],
  insensitive: ReadonlySet<string> = new Set(),
): Record<string, CheckOutcome> {
  const bySystem = new Map<string, ExpansionRow>();
  const byCode = new Map<string, ExpansionRow>();
  // The codes of the systems that ignore case, by the code in lower case.
  const folded = new Map<string, ExpansionRow>();
  for (const row of rows) {
    const fold = row.system !== undefined && insensitive.has(row.system);
    const code = fold ? row.code.toLowerCase() : row.code;
    bySystem.set(`${row.system}|${code}`, row);
    if (!byCode.has(row.code)) byCode.set(row.code, row);
    if (fold && !folded.has(code)) folded.set(code, row);
  }
  const outcomes: Record<string, CheckOutcome> = {};
  for (const check of checks) {
    const lower = check.code.toLowerCase();
    const inSystem = `${check.system}|${
      check.system && insensitive.has(check.system) ? lower : check.code
    }`;
    const row = check.system
      ? bySystem.get(inSystem)
      : (byCode.get(check.code) ?? folded.get(lower));
    const found = row !== undefined;
    outcomes[check.id] = {
      pass: found === (check.expect === "in"),
      found,
      display: row?.display,
    };
  }
  return outcomes;
}

/** A new check of `code`, expected to be in the value set. */
export function newCheck(system: string | undefined, code = ""): CodeCheck {
  return {
    // Only what tells the checks of one value set apart.
    id: crypto.getRandomValues(new Uint32Array(2)).join("-"),
    ...(system ? { system } : {}),
    code,
    expect: "in",
  };
}

/** The code systems the rules of a value set name, each once. */
export function systemsOf(valueSet: ValueSet): string[] {
  const systems = new Set<string>();
  for (const list of ["include", "exclude"] as const) {
    for (const rule of rulesOf(valueSet, list)) {
      if (rule.system) systems.add(rule.system);
    }
  }
  return [...systems];
}

/** What a server's expansion is asked, to learn what it applies. */
const PROBE_SYSTEM = "http://hl7.org/fhir/administrative-gender";

/**
 * Value sets whose expansion shows what a server applies: they use a code
 * system every FHIR server holds. A server that applies filters leaves `female`
 * out of the first, one that applies exclusions leaves `male` out of the second,
 * and one that takes what is in both a rule's code system and its value sets
 * lists `male` alone for the third.
 */
export const PROBES: Record<
  "filters" | "exclusions" | "intersections",
  ValueSet
> = {
  filters: {
    resourceType: "ValueSet",
    status: "draft",
    compose: {
      include: [
        {
          system: PROBE_SYSTEM,
          filter: [{ property: "concept", op: "is-a", value: "male" }],
        },
      ],
    },
  },
  exclusions: {
    resourceType: "ValueSet",
    status: "draft",
    compose: {
      include: [{ system: PROBE_SYSTEM }],
      exclude: [{ system: PROBE_SYSTEM, concept: [{ code: "male" }] }],
    },
  },
  // A rule with a code system and a value set selects the codes of the system
  // that are in the value set: here none, the value set being of another
  // system. A server that lists `draft` has listed the value set as it is, and
  // one that lists `female` the code system as it is. The first rule's `male`
  // tells a server that selects none from one that expands nothing.
  intersections: {
    resourceType: "ValueSet",
    status: "draft",
    compose: {
      include: [
        { system: PROBE_SYSTEM, concept: [{ code: "male" }] },
        {
          system: PROBE_SYSTEM,
          valueSet: ["http://hl7.org/fhir/ValueSet/publication-status"],
        },
      ],
    },
  },
};

/** The code a server that applies filters, or exclusions, leaves out of its probe. */
const LEFT_OUT = { filters: "female", exclusions: "male" } as const;

/**
 * Whether the expansion of a probe shows the server applied what it probes. An
 * expansion that came back empty shows nothing.
 */
export function probed(
  probe: keyof typeof PROBES,
  rows: readonly ExpansionRow[],
): boolean {
  if (rows.length === 0) return false;
  if (probe === "intersections")
    return rows.every((row) => row.code === "male");
  return !rows.some((row) => row.code === LEFT_OUT[probe]);
}

/** The filter operators of a release. */
export function filterOperators(r5: boolean): readonly string[] {
  const shared = [
    "=",
    "is-a",
    "descendent-of",
    "is-not-a",
    "regex",
    "in",
    "not-in",
    "generalizes",
    "exists",
  ];
  return r5 ? [...shared, "child-of", "descendent-leaf"] : shared;
}

const NAME = /^[A-Z]\w{0,254}$/;

type Say = (
  severity: Problem["severity"],
  message: string,
  at?: string,
) => void;

/** What is wrong with one rule. */
/** The codes a rule lists: each is a code, and listed once. */
function lintCodes(rule: ComposeRule, at: string, say: Say): void {
  const codes = new Set<string>();
  for (const concept of rule.concept ?? []) {
    if (!concept.code) say("error", "A code of the rule is empty.", at);
    else if (codes.has(concept.code)) {
      say("warning", `The rule lists ${concept.code} twice.`, at);
    }
    codes.add(concept.code);
  }
}

function lintRule(rule: ComposeRule, at: string, r5: boolean, say: Say): void {
  const valueSets = rule.valueSet ?? [];
  if (!rule.system && valueSets.every((url) => !url)) {
    say("error", "The rule names no code system and no value set.", at);
  }
  if (valueSets.some((url) => !url) && (rule.system || valueSets.length > 1)) {
    say("error", "A value set of the rule has no URL.", at);
  }
  if (valueSets.length > 1) {
    say(
      "warning",
      r5
        ? "A rule with several value sets selects the codes that are in all of them, though some servers list the codes of any. To include the codes of each, give each its own rule."
        : "Servers read a rule with several value sets differently: R4 says in one place the codes of any of them, in another the codes in all of them. To include the codes of each, give each its own rule.",
      at,
    );
  }
  if (rule.concept?.length && rule.filter?.length) {
    say("error", "A rule lists codes or filters them, not both.", at);
  }
  if (!rule.system && (rule.concept?.length || rule.filter?.length)) {
    say(
      "error",
      "A rule that lists codes or filters them names the code system they are of.",
      at,
    );
  }
  lintCodes(rule, at, say);
  if (rule.filter?.some((filter) => !filter.property || !filter.value)) {
    say("error", "A filter needs a property, an operator and a value.", at);
  }
}

/** The codes each code system has listed in the rules, by the system. */
function listed(rules: readonly ComposeRule[]): Map<string, Set<string>> {
  const codes = new Map<string, Set<string>>();
  for (const rule of rules) {
    if (!rule.system || !rule.concept?.length) continue;
    const own = codes.get(rule.system) ?? new Set<string>();
    for (const concept of rule.concept) own.add(concept.code);
    codes.set(rule.system, own);
  }
  return codes;
}

/** Codes a rule includes by name that another leaves out by name. */
function lintConflicts(
  include: readonly ComposeRule[],
  exclude: readonly ComposeRule[],
  say: Say,
): void {
  const included = listed(include);
  exclude.forEach((rule, index) => {
    const own = rule.system ? included.get(rule.system) : undefined;
    const both = (rule.concept ?? [])
      .map((concept) => concept.code)
      .filter((code) => own?.has(code));
    if (both.length === 0) return;
    const more = both.length > 3 ? ` and ${both.length - 3} more` : "";
    const verb = both.length === 1 ? "is" : "are";
    say(
      "warning",
      `${both.slice(0, 3).join(", ")}${more} ${verb} included by one rule and left out by this one: what is left out is not in the value set.`,
      ruleKey("exclude", index),
    );
  });
}

/**
 * What is wrong with a value set as it stands. `r5` says the release it is
 * for is R5 or later, where what several value sets in a rule mean is settled.
 */
export function lintValueSet(valueSet: ValueSet, r5 = false): Problem[] {
  const problems: Problem[] = [];
  const say: Say = (severity, message, at) =>
    problems.push({ severity, message, at });

  if (!valueSet.url) say("error", "The value set has no canonical URL.");
  if (!valueSet.name) say("error", "The value set has no name.");
  else if (!NAME.test(valueSet.name)) {
    say(
      "warning",
      "The name should start with a capital and hold only letters, digits and underscores.",
    );
  }
  const include = rulesOf(valueSet, "include");
  const exclude = rulesOf(valueSet, "exclude");
  if (include.length === 0 && exclude.length > 0) {
    say(
      "error",
      "The value set only excludes codes: it needs a rule that includes some.",
    );
  } else if (include.length === 0 && valueSet.compose) {
    // What it says of its rules was kept when the last of them was removed.
    say(
      "error",
      "The value set says how its rules are read (see Details) but has no rule: add one that includes codes.",
    );
  } else if (include.length === 0) {
    say("warning", "The value set includes no codes yet.");
  }
  include.forEach((rule, index) =>
    lintRule(rule, ruleKey("include", index), r5, say),
  );
  exclude.forEach((rule, index) =>
    lintRule(rule, ruleKey("exclude", index), r5, say),
  );
  lintConflicts(include, exclude, say);
  return problems;
}

/** A value set that includes nothing yet. */
export function newValueSet(): ValueSet {
  return {
    resourceType: "ValueSet",
    url: "http://example.org/fhir/ValueSet/my-codes",
    name: "MyCodes",
    title: "My codes",
    status: "draft",
  };
}
