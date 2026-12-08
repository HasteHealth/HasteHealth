/**
 * Checks of a policy: requests with the outcome the author expects, evaluated by the
 * server's `$evaluate-policy` against the draft as it is being written, each answer
 * explained rule by rule.
 *
 * The call is passed in, so building the requests and reading the answers is tested
 * without a server.
 */
import type {
  AccessPolicyV3,
  Bundle,
  BundleEntry,
  OperationOutcome,
  Resource,
  code,
  id,
  uri,
} from "@haste-health/fhir-types/r4/types";

/** The interactions a check can make. */
export const INTERACTIONS = [
  "read",
  "search",
  "create",
  "update",
  "delete",
  "history",
] as const;

export type Interaction = (typeof INTERACTIONS)[number];

/** A request and what the author expects the policy to decide for it. */
export interface PolicyCheck {
  /** Stable in the list: results are kept by it. */
  id: string;
  /**
   * Who makes the request: `Membership/<id>` (or `User/<id>`). Left out, the person
   * editing the policy.
   */
  as?: string;
  interaction: Interaction;
  resourceType: string;
  /** For the interactions on an instance. Left out, a placeholder id is used. */
  resourceId?: string;
  /** For a search: its parameters, `name=Smith&active=true`. */
  query?: string;
  /** Whether the request should go through. */
  expect: "permitted" | "refused";
}

/** What a policy decides. Only `permit` lets a request through. */
export type Decision = "permit" | "deny" | "not-applicable" | "indeterminate";

/** What one rule did for a request. */
export interface RuleOutcome {
  decision: Decision;
  /** Why, when it is not the rule's own type that decided. */
  reason?: string;
}

/** The state of an attribute for a request. */
export interface AttributeOutcome {
  /** `attribute[0]`, or `target` for `%target`. */
  where: string;
  state: "value" | "no-value" | "unused";
  message: string;
}

/** The server's answer for one check. */
export interface CheckResult {
  decision: Decision;
  /** `Policy decision: permit. Obligations: max-results=10.` */
  summary: string;
  /**
   * The obligations a permit carries. The server enforces none yet, so it refuses a
   * request permitted with one.
   */
  obligations: string[];
  /** The rules that were evaluated, by path (`rule[1].rule[0]`). */
  rules: Record<string, RuleOutcome>;
  attributes: AttributeOutcome[];
}

/** A check with what came back for it. */
export type CheckOutcome =
  | { status: "pass" | "fail"; result: CheckResult }
  /** The server gave no decision: the draft is refused, or the call failed. */
  | { status: "error"; message: string };

/** An id for the requests that address an instance when the check names none. */
const PROBE_ID = "access-check";

/** `read Patient/123`, `search Observation?code=1234`. */
export function describeCheck(check: PolicyCheck): string {
  const instance = `${check.resourceType}/${check.resourceId || "…"}`;
  switch (check.interaction) {
    case "search":
      return `search ${check.resourceType}${check.query ? `?${check.query}` : ""}`;
    case "create":
      return `create ${check.resourceType}`;
    case "history":
      return `history of ${instance}`;
    default:
      return `${check.interaction} ${instance}`;
  }
}

/** The request of `check`, as an entry of the batch `$evaluate-policy` takes. */
export function checkEntry(check: PolicyCheck): BundleEntry {
  const resourceId = check.resourceId || PROBE_ID;
  const instance = `${check.resourceType}/${resourceId}` as uri;
  // The request is evaluated, not run, and decided by its URL: a minimal body of
  // the type is enough.
  const body = { resourceType: check.resourceType } as unknown as Resource;
  switch (check.interaction) {
    case "read":
      return { request: { method: "GET" as code, url: instance } };
    case "search":
      return {
        request: {
          method: "GET" as code,
          url: `${check.resourceType}?${check.query ?? ""}` as uri,
        },
      };
    case "create":
      return {
        request: { method: "POST" as code, url: check.resourceType as uri },
        resource: body,
      };
    case "update":
      return {
        request: { method: "PUT" as code, url: instance },
        resource: { ...body, id: resourceId as id },
      };
    case "delete":
      return { request: { method: "DELETE" as code, url: instance } };
    case "history":
      return {
        request: { method: "GET" as code, url: `${instance}/_history` as uri },
      };
  }
}

const DECISIONS: readonly string[] = [
  "permit",
  "deny",
  "not-applicable",
  "indeterminate",
];

function asDecision(text: string | undefined): Decision {
  return DECISIONS.includes(text ?? "") ? (text as Decision) : "indeterminate";
}

/**
 * The answer for each of `count` requests, from an explained evaluation: its issues
 * are located by `entry[n]`, `entry[n].rule[…]` and `entry[n].attribute[k]`.
 */
export function readEvaluation(
  outcome: OperationOutcome,
  count: number,
): (CheckResult | undefined)[] {
  const results: (CheckResult | undefined)[] = Array.from(
    { length: count },
    () => undefined,
  );
  for (const issue of outcome.issue ?? []) {
    const located = /^entry\[(\d+)\](?:\.(.+))?$/.exec(
      issue.expression?.[0] ?? "",
    );
    if (!located) continue;
    const index = Number(located[1]);
    if (index >= count) continue;
    const result = (results[index] ??= {
      decision: "indeterminate",
      summary: "",
      obligations: [],
      rules: {},
      attributes: [],
    });
    const where = located[2];
    const state = issue.details?.text;
    if (!where) {
      result.decision = asDecision(state);
      result.summary = issue.diagnostics ?? "";
      const obligations = /Obligations: (.*)\.$/.exec(result.summary)?.[1];
      result.obligations = obligations ? obligations.split(", ") : [];
    } else if (where.startsWith("rule[")) {
      result.rules[where] = {
        decision: asDecision(state),
        reason: issue.diagnostics,
      };
    } else {
      result.attributes.push({
        where,
        state: (state as AttributeOutcome["state"]) ?? "no-value",
        message: issue.diagnostics ?? "",
      });
    }
  }
  return results;
}

/**
 * Whether the request goes through: only on a permit, and one without obligations,
 * as the server refuses a permit whose obligations it cannot enforce.
 */
export function goesThrough(result: CheckResult): boolean {
  return result.decision === "permit" && result.obligations.length === 0;
}

/** Whether what the policy decided is what the check expects. */
export function checkStatus(
  check: PolicyCheck,
  result: CheckResult,
): "pass" | "fail" {
  return goesThrough(result) === (check.expect === "permitted")
    ? "pass"
    : "fail";
}

/** What `$evaluate-policy` is asked: a draft, who to evaluate as, the requests. */
export interface EvaluationRequest {
  policy: AccessPolicyV3;
  /** `Membership/<id>` or `User/<id>`; left out, the caller. */
  as?: string;
  request: Bundle;
}

/** Calls `$evaluate-policy` with `explain`; rejects with the server's message. */
export type Evaluate = (
  request: EvaluationRequest,
) => Promise<OperationOutcome>;

function messageOf(error: unknown): string {
  const outcome = (error as { response?: { body?: OperationOutcome } })
    ?.response?.body;
  const diagnostics = (outcome?.issue ?? [])
    .map((issue) => issue.diagnostics)
    .filter(Boolean)
    .join(" ");
  if (diagnostics) return diagnostics;
  return error instanceof Error ? error.message : String(error);
}

/**
 * The outcome of every check against `policy`, by check id. The checks of each
 * principal go in one call; a call that fails gives each of its checks its message,
 * which for a draft the server would not save is why.
 */
export async function runChecks(
  policy: AccessPolicyV3,
  checks: readonly PolicyCheck[],
  evaluate: Evaluate,
): Promise<Record<string, CheckOutcome>> {
  const groups = new Map<string, PolicyCheck[]>();
  for (const check of checks) {
    const key = check.as ?? "";
    groups.set(key, [...(groups.get(key) ?? []), check]);
  }

  const outcomes: Record<string, CheckOutcome> = {};
  await Promise.all(
    [...groups].map(async ([as, group]) => {
      try {
        const outcome = await evaluate({
          policy,
          as: as || undefined,
          request: {
            resourceType: "Bundle",
            type: "batch" as code,
            entry: group.map(checkEntry),
          } as Bundle,
        });
        const results = readEvaluation(outcome, group.length);
        group.forEach((check, index) => {
          const result = results[index];
          outcomes[check.id] = result
            ? { status: checkStatus(check, result), result }
            : { status: "error", message: "The server gave no decision." };
        });
      } catch (error) {
        const message = messageOf(error);
        for (const check of group) {
          outcomes[check.id] = { status: "error", message };
        }
      }
    }),
  );
  return outcomes;
}

/** A new check: a read of a Patient, expected to go through. */
export function newCheck(as?: string): PolicyCheck {
  return {
    id: Math.random().toString(36).slice(2, 10),
    as,
    interaction: "read",
    resourceType: "Patient",
    expect: "permitted",
  };
}
