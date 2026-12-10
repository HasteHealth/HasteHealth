/**
 * Checks a saved policy against its matrix: the requests the matrix says are
 * permitted or refused, and what the server's `$evaluate-policy` decides for
 * each.
 *
 * The evaluator is passed in, so building the requests and comparing the
 * answers is tested without a server.
 */
import type {
  BundleEntry,
  Resource,
  code,
  id,
  uri,
} from "@haste-health/fhir-types/r4/types";

import {
  NONE,
  grantedTypes,
  type Action,
  type Matrix,
  type Permission,
} from "./matrix.ts";

/** Each checked interaction, and the action whose tick decides it. */
const ACTION_OF = {
  create: "create",
  read: "read",
  search: "read",
  history: "read",
  update: "update",
  delete: "delete",
} as const satisfies Record<string, Action>;

export type CheckedInteraction = keyof typeof ACTION_OF;

export const CHECKED_INTERACTIONS = Object.keys(
  ACTION_OF,
) as CheckedInteraction[];

export interface PolicyCheck {
  resourceType: string;
  interaction: CheckedInteraction;
  /** What the matrix says the policy decides. */
  expected: boolean;
  /** The request, as `$evaluate-policy` takes it. */
  entry: BundleEntry;
}

export interface CheckResult extends PolicyCheck {
  /** What the server decided; undefined when it gave no decision. */
  permitted: boolean | undefined;
  /**
   * `error` is a check the server did not decide (it could not read the
   * request, say), which says nothing about the policy.
   */
  status: "pass" | "fail" | "error";
  message: string;
}

/** What `$evaluate-policy` answers for an AccessPolicyV2. */
const PERMITTED = "Policy approved user access.";
const REFUSED = "Policy denied user access.";

/** An id for the requests that address an instance. Nothing is read. */
const PROBE_ID = "access-check";

/**
 * The body of a create or update. The operation decides the request without
 * storing it and takes the resource type from the request's URL, so one small
 * valid body serves for every type.
 */
const PROBE_BODY = {
  resourceType: "Basic",
  code: { text: "access check" },
} as Resource;

/** What the matrix says of an interaction: search and history are read. */
export function expected(
  permission: Permission,
  interaction: CheckedInteraction,
): boolean {
  return permission[ACTION_OF[interaction]];
}

function entry(
  resourceType: string,
  interaction: CheckedInteraction,
): BundleEntry {
  const instance = `${resourceType}/${PROBE_ID}` as uri;
  switch (interaction) {
    case "create":
      return {
        request: { method: "POST" as code, url: resourceType as uri },
        resource: PROBE_BODY,
      };
    case "read":
      return { request: { method: "GET" as code, url: instance } };
    case "search":
      return {
        request: {
          method: "GET" as code,
          url: `${resourceType}?_count=1` as uri,
        },
      };
    case "history":
      return {
        request: { method: "GET" as code, url: `${instance}/_history` as uri },
      };
    case "update":
      return {
        request: { method: "PUT" as code, url: instance },
        resource: { ...PROBE_BODY, id: PROBE_ID as id },
      };
    case "delete":
      return { request: { method: "DELETE" as code, url: instance } };
  }
}

/**
 * Every interaction on every type the matrix grants something on, and a read
 * of one type it grants nothing on, so a refusal is checked even when every
 * row is fully granted.
 */
export function buildChecks(
  matrix: Matrix,
  resourceTypes: readonly string[],
): PolicyCheck[] {
  const granted = grantedTypes(matrix);
  const checks = granted.flatMap((resourceType) =>
    CHECKED_INTERACTIONS.map((interaction) => ({
      resourceType,
      interaction,
      expected: expected(matrix[resourceType], interaction),
      entry: entry(resourceType, interaction),
    })),
  );

  const ungranted = resourceTypes.find((type) => !granted.includes(type));
  if (ungranted) {
    checks.push({
      resourceType: ungranted,
      interaction: "read",
      expected: expected(NONE, "read"),
      entry: entry(ungranted, "read"),
    });
  }

  return checks;
}

function result(check: PolicyCheck, message: string): CheckResult {
  if (message !== PERMITTED && message !== REFUSED) {
    return { ...check, permitted: undefined, status: "error", message };
  }
  const permitted = message === PERMITTED;
  return {
    ...check,
    permitted,
    status: permitted === check.expected ? "pass" : "fail",
    message,
  };
}

/**
 * Runs the checks, a few at a time, and gives their results in the order of
 * `checks`. `evaluate` resolves with the operation's diagnostics; a rejection
 * becomes an `error` result rather than ending the run.
 */
export async function runChecks(args: {
  checks: PolicyCheck[];
  evaluate: (entry: BundleEntry) => Promise<string>;
  /** Called after each check with how many are done. */
  onProgress?: (done: number) => void;
  concurrency?: number;
}): Promise<CheckResult[]> {
  const { checks, evaluate, onProgress, concurrency = 6 } = args;
  const results = new Array<CheckResult>(checks.length);
  let next = 0;
  let done = 0;

  const worker = async () => {
    while (next < checks.length) {
      const index = next;
      next += 1;
      const check = checks[index];
      try {
        results[index] = result(check, await evaluate(check.entry));
      } catch (error) {
        results[index] = {
          ...check,
          permitted: undefined,
          status: "error",
          message: error instanceof Error ? error.message : String(error),
        };
      }
      done += 1;
      onProgress?.(done);
    }
  };

  await Promise.all(
    Array.from({ length: Math.min(concurrency, checks.length) }, worker),
  );
  return results;
}
