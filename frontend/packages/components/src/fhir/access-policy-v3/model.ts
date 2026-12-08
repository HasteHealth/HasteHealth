/**
 * Editing an AccessPolicyV3 without mutating it: rules by their path, attributes,
 * and the starting points the editor offers.
 */
import type {
  AccessPolicyV3,
  AccessPolicyV3Attribute,
  AccessPolicyV3Rule,
} from "@haste-health/fhir-types/r4/types";

/** A rule's position: `[1, 0]` is the first rule nested in the second. */
export type RulePath = readonly number[];

/** `rule[1].rule[0]`, as the server names a rule in errors and explanations. */
export function pathString(path: RulePath): string {
  return path.map((index) => `rule[${index}]`).join(".");
}

/** The path a server message names, from `AccessPolicyV3.rule[1].rule[0].target`. */
export function parsePath(text: string): RulePath | undefined {
  const indexes = [...text.matchAll(/rule\[(\d+)\]/g)].map((match) =>
    Number(match[1]),
  );
  return indexes.length > 0 ? indexes : undefined;
}

export function getRule(
  policy: AccessPolicyV3,
  path: RulePath,
): AccessPolicyV3Rule | undefined {
  let rules = policy.rule;
  let rule: AccessPolicyV3Rule | undefined;
  for (const index of path) {
    rule = rules?.[index];
    rules = rule?.rule;
  }
  return rule;
}

/** The rules at `path` (the policy's own for `[]`) replaced by `change`'s result. */
function updateRules(
  rules: AccessPolicyV3Rule[] | undefined,
  path: RulePath,
  change: (rules: AccessPolicyV3Rule[]) => AccessPolicyV3Rule[],
): AccessPolicyV3Rule[] | undefined {
  if (path.length === 0) {
    const changed = change(rules ?? []);
    return changed.length > 0 ? changed : undefined;
  }
  const [index, ...rest] = path;
  return (rules ?? []).map((rule, at) =>
    at === index
      ? { ...rule, rule: updateRules(rule.rule, rest, change) }
      : rule,
  );
}

function withRules(
  policy: AccessPolicyV3,
  parent: RulePath,
  change: (rules: AccessPolicyV3Rule[]) => AccessPolicyV3Rule[],
): AccessPolicyV3 {
  return { ...policy, rule: updateRules(policy.rule, parent, change) };
}

/** `policy` with the rule at `path` replaced by what `change` makes of it. */
export function updateRule(
  policy: AccessPolicyV3,
  path: RulePath,
  change: (rule: AccessPolicyV3Rule) => AccessPolicyV3Rule,
): AccessPolicyV3 {
  const index = path[path.length - 1];
  return withRules(policy, path.slice(0, -1), (rules) =>
    rules.map((rule, at) => (at === index ? change(rule) : rule)),
  );
}

/** `policy` with `rule` added last under `parent` (the policy itself for `[]`). */
export function addRule(
  policy: AccessPolicyV3,
  parent: RulePath,
  rule: AccessPolicyV3Rule,
): AccessPolicyV3 {
  return withRules(policy, parent, (rules) => [...rules, rule]);
}

export function removeRule(
  policy: AccessPolicyV3,
  path: RulePath,
): AccessPolicyV3 {
  const index = path[path.length - 1];
  return withRules(policy, path.slice(0, -1), (rules) =>
    rules.filter((_, at) => at !== index),
  );
}

/** `policy` with the rule at `path` moved `by` places among its siblings. */
export function moveRule(
  policy: AccessPolicyV3,
  path: RulePath,
  by: number,
): AccessPolicyV3 {
  const index = path[path.length - 1];
  return withRules(policy, path.slice(0, -1), (rules) => {
    const to = index + by;
    if (to < 0 || to >= rules.length) return rules;
    const moved = [...rules];
    moved.splice(to, 0, ...moved.splice(index, 1));
    return moved;
  });
}

/** An element set to `value`, or removed when the value is empty. */
export function setOrRemove<T extends object, K extends keyof T>(
  object: T,
  key: K,
  value: T[K] | undefined,
): T {
  const next = { ...object };
  if (value === undefined || value === "") delete next[key];
  else next[key] = value;
  return next;
}

export type Combining =
  | "deny-overrides"
  | "permit-overrides"
  | "first-applicable"
  | "deny-unless-permit"
  | "permit-unless-deny";

/** How rule decisions combine, in the words the editor shows. */
export const COMBINING: readonly {
  code: Combining;
  label: string;
  description: string;
}[] = [
  {
    code: "deny-overrides",
    label: "Deny overrides",
    description:
      "Any rule that denies wins. Otherwise a rule that permits grants the request.",
  },
  {
    code: "permit-overrides",
    label: "Permit overrides",
    description:
      "Any rule that permits wins. Otherwise a rule that denies refuses the request.",
  },
  {
    code: "first-applicable",
    label: "First applicable",
    description:
      "The first rule that applies decides, in order; the rules after it are not consulted.",
  },
  {
    code: "deny-unless-permit",
    label: "Deny unless permit",
    description:
      "As permit overrides, and when no rule applies the result is a deny rather than nothing.",
  },
  {
    code: "permit-unless-deny",
    label: "Permit unless deny",
    description:
      "As deny overrides, and when no rule applies the result is a permit: everything not denied is granted.",
  },
];

/**
 * A new decision rule, with a narrow target to edit: a rule without a target applies
 * to every request, which is not what a new permit should start as.
 */
export function newDecisionRule(): AccessPolicyV3Rule {
  return {
    kind: "decision",
    type: "permit",
    target: {
      expression:
        "%request.type = 'read' and %request.resource_type = 'Patient'",
    },
  } as unknown as AccessPolicyV3Rule;
}

/** A new constraint narrowing what searches of one type return. */
export function newConstraintRule(): AccessPolicyV3Rule {
  return {
    kind: "constraint",
    type: "permit",
    data: [{ resourceType: "Patient", search: "" }],
  } as unknown as AccessPolicyV3Rule;
}

/** An attribute id not yet used in `policy`, starting from `base`. */
export function freeAttributeId(policy: AccessPolicyV3, base: string): string {
  const used = new Set((policy.attribute ?? []).map((a) => a.attributeId));
  if (!used.has(base as never)) return base;
  let n = 2;
  while (used.has(`${base}${n}` as never)) n += 1;
  return `${base}${n}`;
}

export function newAttribute(policy: AccessPolicyV3): AccessPolicyV3Attribute {
  return {
    attributeId: freeAttributeId(policy, "attribute"),
    scope: "principal",
    operation: {
      type: "search-type",
      resourceType: "CareTeam",
      parameters: "",
    },
  } as unknown as AccessPolicyV3Attribute;
}

/** A new policy: deny-overrides, with no rules, so it grants nothing. */
export function newPolicy(): AccessPolicyV3 {
  return {
    resourceType: "AccessPolicyV3",
    name: "New access policy",
    combining: "deny-overrides",
  } as unknown as AccessPolicyV3;
}

const rule = (value: object) => value as unknown as AccessPolicyV3Rule;

/** `'Patient' | 'Observation'`, as a FHIRPath collection of strings. */
function typeList(resourceTypes: readonly string[]): string {
  return resourceTypes.map((type) => `'${type}'`).join(" | ");
}

/**
 * A change the editor offers by name, so that the common shapes of access need no
 * FHIRPath to start from. Each is ordinary rules and attributes afterwards.
 */
export interface Starter {
  id: string;
  label: string;
  description: string;
  apply: (policy: AccessPolicyV3) => AccessPolicyV3;
}

export const READ_INTERACTIONS = "'read' | 'vread' | 'search' | 'history'";

export const STARTERS: readonly Starter[] = [
  {
    id: "read-types",
    label: "Read some resource types",
    description:
      "Permits reading, searching and the history of the types listed. Edit the list in the rule's target.",
    apply: (policy) =>
      addRule(
        policy,
        [],
        rule({
          name: "Read clinical data",
          kind: "decision",
          type: "permit",
          target: {
            expression: `%request.type in (${READ_INTERACTIONS}) and %request.resource_type in (${typeList(["Patient", "Observation", "Condition"])})`,
          },
        }),
      ),
  },
  {
    id: "write-types",
    label: "Read and write some resource types",
    description:
      "Permits every interaction on the types listed, deleting included.",
    apply: (policy) =>
      addRule(
        policy,
        [],
        rule({
          name: "Manage clinical data",
          kind: "decision",
          type: "permit",
          target: {
            expression: `%request.resource_type in (${typeList(["Patient", "Observation"])})`,
          },
        }),
      ),
  },
  {
    id: "deny-delete",
    label: "Never delete",
    description:
      "Denies every delete, whatever other rules permit, under deny overrides.",
    apply: (policy) =>
      addRule(
        policy,
        [],
        rule({
          name: "No deletes",
          kind: "decision",
          type: "deny",
          target: { expression: "%request.type = 'delete'" },
        }),
      ),
  },
  {
    id: "care-team",
    label: "Only the patients of the caller's care teams",
    description:
      "Looks up the care teams the caller's practitioner is on, permits reading their patients and those patients' observations, and narrows searches of both to them.",
    apply: (policy) => {
      const id = freeAttributeId(policy, "careTeams");
      const withAttribute: AccessPolicyV3 = {
        ...policy,
        attribute: [
          ...(policy.attribute ?? []),
          {
            attributeId: id,
            scope: "principal",
            operation: {
              type: "search-type",
              resourceType: "CareTeam",
              parameters:
                "participant={{%principal.practitioner}}&status=active",
            },
          } as unknown as AccessPolicyV3Attribute,
        ],
      };
      const inTeams = (reference: string) =>
        `%${id}.subject.reference.where($this = ${reference}).exists()`;
      const rules = [
        rule({
          name: "Search care team patients' data",
          description:
            "Searches are permitted, and the constraint below narrows what they return.",
          kind: "decision",
          type: "permit",
          target: {
            expression: `%request.type = 'search' and %request.resource_type in (${typeList(["Patient", "Observation"])})`,
          },
        }),
        rule({
          name: "Read a care team patient",
          kind: "decision",
          type: "permit",
          target: {
            expression:
              "%request.type in ('read' | 'vread') and %request.resource_type = 'Patient'",
          },
          condition: { expression: inTeams("'Patient/' + %target.id") },
        }),
        rule({
          name: "Read a care team patient's observations",
          kind: "decision",
          type: "permit",
          target: {
            expression:
              "%request.type in ('read' | 'vread') and %request.resource_type = 'Observation'",
          },
          condition: { expression: inTeams("%target.subject.reference") },
        }),
        rule({
          name: "Only care team patients",
          kind: "constraint",
          type: "permit",
          data: [
            {
              resourceType: "Patient",
              search: `_id={{%principal.${id}.subject.getReferenceKey(Patient)}}`,
            },
            {
              resourceType: "Observation",
              search: `patient={{%principal.${id}.subject.reference}}`,
            },
          ],
        }),
      ];
      return rules.reduce(
        (next, added) => addRule(next, [], added),
        withAttribute,
      );
    },
  },
];

/** A few words for a rule with no name: what kind it is and what it does. */
export function ruleTitle(rule: AccessPolicyV3Rule): string {
  if (rule.name) return rule.name;
  if ((rule.kind as string) === "constraint") return "Constraint";
  if (rule.rule?.length) return "Group of rules";
  return (rule.type as string) === "deny" ? "Deny" : "Permit";
}
