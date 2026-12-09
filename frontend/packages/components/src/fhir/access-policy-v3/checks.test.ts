import assert from "node:assert/strict";
import { describe, test } from "node:test";

import type { OperationOutcome } from "@haste-health/fhir-types/r4/types";

import {
  checkEntry,
  checkStatus,
  describeCheck,
  readEvaluation,
  runChecks,
} from "./checks.ts";
import type { EvaluationRequest, PolicyCheck } from "./checks.ts";
import { newPolicy } from "./model.ts";

const check = (change: Partial<PolicyCheck>): PolicyCheck => ({
  id: "c",
  interaction: "read",
  resourceType: "Patient",
  expect: "permitted",
  ...change,
});

const issue = (expression: string, text: string, diagnostics?: string) => ({
  severity: "information",
  code: "informational",
  expression: [expression],
  details: { text },
  diagnostics,
});

describe("a check's request", () => {
  test("by interaction", () => {
    assert.deepEqual(checkEntry(check({ resourceId: "p1" })).request, {
      method: "GET",
      url: "Patient/p1",
    });
    assert.equal(
      checkEntry(check({ interaction: "search", query: "name=x" })).request
        ?.url,
      "Patient?name=x",
    );
    const update = checkEntry(
      check({ interaction: "update", resourceId: "p1" }),
    );
    assert.deepEqual(update.request, { method: "PUT", url: "Patient/p1" });
    assert.equal(
      checkEntry(check({ interaction: "history" })).request?.url,
      "Patient/access-check/_history",
    );
  });

  test("a create or update leaves its body to the server", () => {
    // A body would need every element its type requires: `{ resourceType }` is
    // refused for an Observation, as it has no status.
    for (const interaction of ["create", "update"] as const) {
      const entry = checkEntry(
        check({ interaction, resourceType: "Observation" }),
      );
      assert.equal("resource" in entry, false);
    }
    assert.deepEqual(
      checkEntry(check({ interaction: "create", resourceType: "Observation" }))
        .request,
      { method: "POST", url: "Observation" },
    );
  });

  test("in words", () => {
    assert.equal(describeCheck(check({ resourceId: "p1" })), "read Patient/p1");
    assert.equal(
      describeCheck(check({ interaction: "search", query: "name=x" })),
      "search Patient?name=x",
    );
  });
});

describe("an explained evaluation", () => {
  const outcome = {
    resourceType: "OperationOutcome",
    issue: [
      issue("entry[0]", "permit", "Policy decision: permit."),
      issue("entry[0].rule[0]", "not-applicable", "its target is false"),
      issue("entry[0].rule[1].rule[0]", "permit"),
      issue("entry[0].attribute[0]", "value", "%careTeams holds 1 resource"),
      issue("entry[1]", "deny", "Policy decision: deny."),
      issue("entry[1].target", "no-value", "%target has no value"),
    ],
  } as unknown as OperationOutcome;

  test("is read per request, rules by path", () => {
    const [first, second, third] = readEvaluation(outcome, 3);
    assert.equal(first?.decision, "permit");
    assert.deepEqual(first?.rules["rule[0]"], {
      decision: "not-applicable",
      reason: "its target is false",
    });
    assert.equal(first?.rules["rule[1].rule[0]"].decision, "permit");
    assert.deepEqual(first?.attributes, [
      {
        where: "attribute[0]",
        state: "value",
        message: "%careTeams holds 1 resource",
      },
    ]);
    assert.equal(second?.decision, "deny");
    assert.equal(second?.attributes[0].where, "target");
    assert.equal(third, undefined);
  });

  test("only a permit lets a request through", () => {
    const [permit, deny] = readEvaluation(outcome, 2);
    assert.equal(checkStatus(check({}), permit!), "pass");
    assert.equal(checkStatus(check({ expect: "refused" }), permit!), "fail");
    assert.equal(checkStatus(check({ expect: "refused" }), deny!), "pass");
    assert.equal(
      checkStatus(check({ expect: "refused" }), {
        ...deny!,
        decision: "not-applicable",
      }),
      "pass",
    );
    // A permit with an obligation is refused: the server enforces none yet.
    const [obliged] = readEvaluation(
      {
        resourceType: "OperationOutcome",
        issue: [
          issue(
            "entry[0]",
            "permit",
            "Policy decision: permit. Obligations: max-results=10, audit-purpose.",
          ),
        ],
      } as unknown as OperationOutcome,
      1,
    );
    assert.deepEqual(obliged?.obligations, ["max-results=10", "audit-purpose"]);
    assert.equal(checkStatus(check({ expect: "refused" }), obliged!), "pass");
  });
});

describe("running checks", () => {
  test("one call per principal, each check given its answer", async () => {
    const calls: EvaluationRequest[] = [];
    const outcomes = await runChecks(
      newPolicy(),
      [
        check({ id: "a", as: "Membership/nurse" }),
        check({ id: "b" }),
        check({ id: "c", as: "Membership/nurse", expect: "refused" }),
      ],
      async (request) => {
        calls.push(request);
        return {
          resourceType: "OperationOutcome",
          issue: (request.request.entry ?? []).map((_, index) =>
            issue(`entry[${index}]`, "permit", "Policy decision: permit."),
          ),
        } as unknown as OperationOutcome;
      },
    );
    assert.deepEqual(
      Object.fromEntries(
        calls.map((c) => [c.as ?? "caller", c.request.entry?.length]),
      ),
      { "Membership/nurse": 2, caller: 1 },
    );
    assert.equal(outcomes.a.status, "pass");
    assert.equal(outcomes.b.status, "pass");
    assert.equal(outcomes.c.status, "fail");
  });

  test("a draft the server refuses gives its checks the reason", async () => {
    const outcomes = await runChecks(
      newPolicy(),
      [check({ id: "a" })],
      async () => {
        throw {
          response: {
            body: {
              issue: [{ diagnostics: "AccessPolicyV3.rule[0].target: nope." }],
            },
          },
        };
      },
    );
    assert.deepEqual(outcomes.a, {
      status: "error",
      message: "AccessPolicyV3.rule[0].target: nope.",
    });
  });
});
