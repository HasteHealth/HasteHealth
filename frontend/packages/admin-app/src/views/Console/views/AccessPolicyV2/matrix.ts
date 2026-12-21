/**
 * An access policy's rules as a matrix: for each resource type, which of
 * create, read, update and delete the policy permits.
 *
 * The matrix is a view of the policy, not a second copy of it. It is read
 * from the rules that have the shape written here, and writing it replaces
 * only those; a rule written by hand is left as it is.
 *
 * Free of React and of the FHIR client, so the mapping is tested on its own.
 */
import type {
  AccessPolicyV2,
  AccessPolicyV2Rule,
  code,
} from "@haste-health/fhir-types/r4/types";

export const ACTIONS = ["create", "read", "update", "delete"] as const;

export type Action = (typeof ACTIONS)[number];

/** What the matrix grants on one resource type. */
export type Permission = Record<Action, boolean>;

/** Permissions by resource type. A type that is absent grants nothing. */
export type Matrix = Record<string, Permission>;

/** The engine whose policies are made of rules. */
export const RULE_ENGINE = "rule-engine";

/**
 * The interactions (`%request.type`) an action stands for. Reading a
 * resource, its versions and its history, and finding it, are one permission
 * here; so are replacing and patching it.
 */
export const INTERACTIONS: Record<Action, readonly string[]> = {
  create: ["create"],
  read: ["read", "vread", "search", "history"],
  update: ["update", "patch"],
  delete: ["delete"],
};

export const NONE: Permission = {
  create: false,
  read: false,
  update: false,
  delete: false,
};

export const READ_ONLY: Permission = { ...NONE, read: true };

export const FULL: Permission = {
  create: true,
  read: true,
  update: true,
  delete: true,
};

export function grantsAnything(permission: Permission | undefined): boolean {
  return permission !== undefined && ACTIONS.some((a) => permission[a]);
}

/** The types the matrix grants something on, in order. */
export function grantedTypes(matrix: Matrix): string[] {
  return Object.keys(matrix)
    .filter((resourceType) => grantsAnything(matrix[resourceType]))
    .sort((a, b) => a.localeCompare(b));
}

/** Writes `create, read and update`, for a rule's description. */
const LIST = new Intl.ListFormat("en-GB");

/**
 * When a rule applies: a request for this type with one of these
 * interactions.
 *
 * `exists(...)` rather than `=`, so the expression is false, not empty, for a
 * request that names no resource type (a search across all types, a batch).
 * To the engine a target that is not a single boolean is an error in the
 * policy, where this is only a rule that does not apply.
 */
export function targetExpression(
  resourceType: string,
  permission: Permission,
): string {
  const interactions = ACTIONS.filter((action) => permission[action])
    .flatMap((action) => INTERACTIONS[action])
    .map((interaction) => `'${interaction}'`)
    .join(" | ");
  return `%request.resource_type.exists($this = '${resourceType}') and %request.type in (${interactions})`;
}

/** A target as written above: the type, then the quoted interactions. */
const TARGET =
  /^%request\.resource_type\.exists\(\$this = '(\w+)'\) and %request\.type in \((.*)\)$/;

const ALWAYS = "true";

/**
 * The rule for one row. Its target decides whether it applies and its
 * condition is always true: the engine rejects a rule that applies and has no
 * condition.
 */
export function matrixRule(
  resourceType: string,
  permission: Permission,
): AccessPolicyV2Rule {
  const actions = LIST.format(ACTIONS.filter((action) => permission[action]));
  return {
    name: `${resourceType} permissions`,
    description: `Permits ${actions} on ${resourceType}.`,
    effect: "permit" as code,
    target: {
      expression: {
        language: "text/fhirpath" as code,
        expression: targetExpression(resourceType, permission),
      },
    },
    condition: {
      expression: {
        language: "text/fhirpath" as code,
        expression: ALWAYS,
      },
    },
  };
}

/**
 * The row a rule stands for, or undefined when the matrix cannot show it: a
 * rule that denies, has a condition, holds other rules, or whose target is
 * not one the matrix writes (search without read, say).
 */
export function matrixRow(
  rule: AccessPolicyV2Rule,
): { resourceType: string; permission: Permission } | undefined {
  if (rule.effect !== "permit" || rule.combineBehavior || rule.rule?.length) {
    return undefined;
  }
  if (rule.condition?.expression?.expression !== ALWAYS) return undefined;

  const target = rule.target?.expression?.expression ?? "";
  const [, resourceType, interactions] = TARGET.exec(target) ?? [];
  if (!resourceType) return undefined;

  const permission = { ...NONE };
  for (const action of ACTIONS) {
    permission[action] = INTERACTIONS[action].every((interaction) =>
      interactions.includes(`'${interaction}'`),
    );
  }
  // A row only if writing it back gives this very target.
  return targetExpression(resourceType, permission) === target
    ? { resourceType, permission }
    : undefined;
}

/** A policy's rules, split into the matrix and the rest. */
export interface PolicyMatrix {
  matrix: Matrix;
  /** Rules the matrix cannot show, in the policy's order. They still apply. */
  otherRules: AccessPolicyV2Rule[];
}

/**
 * Reads the matrix out of a policy. Two rows for one type are merged: either
 * rule permitting a request permits it.
 */
export function readMatrix(policy: AccessPolicyV2): PolicyMatrix {
  const matrix: Matrix = {};
  const otherRules: AccessPolicyV2Rule[] = [];

  for (const rule of policy.rule ?? []) {
    const row = matrixRow(rule);
    if (!row) {
      otherRules.push(rule);
      continue;
    }
    const current = matrix[row.resourceType] ?? NONE;
    matrix[row.resourceType] = {
      create: current.create || row.permission.create,
      read: current.read || row.permission.read,
      update: current.update || row.permission.update,
      delete: current.delete || row.permission.delete,
    };
  }

  return { matrix, otherRules };
}

/**
 * The policy with its matrix rules replaced by `matrix`: the other rules
 * first, as they were, then one rule per type that grants something.
 */
export function writeMatrix(
  policy: AccessPolicyV2,
  matrix: Matrix,
): AccessPolicyV2 {
  const { otherRules } = readMatrix(policy);
  const rules = [
    ...otherRules,
    ...grantedTypes(matrix).map((resourceType) =>
      matrixRule(resourceType, matrix[resourceType]),
    ),
  ];

  const { rule: _replaced, ...rest } = policy;
  // FHIR has no empty arrays: a policy with no rules has no `rule` at all.
  return rules.length > 0 ? { ...rest, rule: rules } : rest;
}
