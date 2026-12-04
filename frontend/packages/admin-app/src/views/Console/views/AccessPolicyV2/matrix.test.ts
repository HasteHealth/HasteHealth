import assert from "node:assert/strict";
import { test } from "node:test";

import type {
  AccessPolicyV2,
  AccessPolicyV2Rule,
} from "@haste-health/fhir-types/r4/types";

import {
  FULL,
  NONE,
  READ_ONLY,
  grantedTypes,
  matrixRow,
  matrixRule,
  readMatrix,
  targetExpression,
  writeMatrix,
} from "./matrix.ts";

const policy = (rule?: AccessPolicyV2Rule[]): AccessPolicyV2 =>
  ({
    resourceType: "AccessPolicyV2",
    name: "Test",
    engine: "rule-engine",
    ...(rule ? { rule } : {}),
  }) as AccessPolicyV2;

const expression = (
  target: string,
  condition = "true",
): Pick<AccessPolicyV2Rule, "target" | "condition"> =>
  ({
    target: { expression: { language: "text/fhirpath", expression: target } },
    condition: {
      expression: { language: "text/fhirpath", expression: condition },
    },
  }) as Pick<AccessPolicyV2Rule, "target" | "condition">;

/** A rule someone wrote: it denies, so the matrix cannot show it. */
const HAND_WRITTEN = {
  name: "No deletes",
  effect: "deny",
  ...expression("%request.type = 'delete'"),
} as AccessPolicyV2Rule;

test("a target names the type and the interactions its actions cover", () => {
  assert.equal(
    targetExpression("Patient", { ...NONE, read: true, update: true }),
    "%request.resource_type.exists($this = 'Patient') and %request.type in ('read' | 'vread' | 'search' | 'history' | 'update' | 'patch')",
  );
});

test("a rule permits, and always has a condition", () => {
  const rule = matrixRule("Observation", { ...FULL, delete: false });
  assert.equal(rule.effect, "permit");
  assert.equal(rule.condition?.expression.expression, "true");
  assert.equal(
    rule.description,
    "Permits create, read and update on Observation.",
  );
});

test("a rule reads back as the row it was written from", () => {
  for (const permission of [
    FULL,
    READ_ONLY,
    { ...NONE, create: true },
    { ...NONE, update: true, delete: true },
  ]) {
    assert.deepEqual(matrixRow(matrixRule("Encounter", permission)), {
      resourceType: "Encounter",
      permission,
    });
  }
});

test("a rule the matrix cannot show is not a row", () => {
  const row = matrixRule("Patient", READ_ONLY);
  const READ = "'read' | 'vread' | 'search' | 'history'";
  const target = (interactions: string) =>
    `%request.resource_type.exists($this = 'Patient') and %request.type in (${interactions})`;
  // The matrix's own target is a row, so each case below fails for its reason.
  assert.ok(matrixRow({ ...row, ...expression(target(READ)) }));

  const notRows: AccessPolicyV2Rule[] = [
    HAND_WRITTEN,
    { ...row, effect: "deny" } as AccessPolicyV2Rule,
    { ...row, ...expression(target(READ), "false") },
    // Search without read: part of what the read action covers.
    { ...row, ...expression(target("'search'")) },
    // An interaction no action covers.
    { ...row, ...expression(target(`${READ} | 'invoke'`)) },
    // The interactions in another order than the matrix writes them.
    {
      ...row,
      ...expression(target("'vread' | 'read' | 'search' | 'history'")),
    },
    { ...row, ...expression("%request.resource_type = 'Patient'") },
    { ...row, rule: [row] },
    { ...row, combineBehavior: "all" } as AccessPolicyV2Rule,
    { name: "No target", effect: "permit" } as AccessPolicyV2Rule,
  ];

  for (const rule of notRows) {
    assert.equal(matrixRow(rule), undefined, JSON.stringify(rule));
  }
});

test("reading a policy splits its rules into the matrix and the rest", () => {
  const { matrix, otherRules } = readMatrix(
    policy([
      matrixRule("Patient", READ_ONLY),
      HAND_WRITTEN,
      matrixRule("Observation", FULL),
    ]),
  );

  assert.deepEqual(matrix, { Patient: READ_ONLY, Observation: FULL });
  assert.deepEqual(otherRules, [HAND_WRITTEN]);
});

test("two rows for one type are merged", () => {
  const { matrix } = readMatrix(
    policy([
      matrixRule("Patient", READ_ONLY),
      matrixRule("Patient", { ...NONE, create: true }),
    ]),
  );

  assert.deepEqual(matrix, { Patient: { ...READ_ONLY, create: true } });
});

test("a policy with no rules has an empty matrix", () => {
  assert.deepEqual(readMatrix(policy()), { matrix: {}, otherRules: [] });
});

test("writing replaces the matrix rules and keeps the others first", () => {
  const before = policy([matrixRule("Patient", FULL), HAND_WRITTEN]);
  const after = writeMatrix(before, {
    Observation: READ_ONLY,
    Condition: { ...NONE, create: true },
    // Grants nothing, so it gets no rule.
    Patient: NONE,
  });

  assert.deepEqual(after.rule, [
    HAND_WRITTEN,
    matrixRule("Condition", { ...NONE, create: true }),
    matrixRule("Observation", READ_ONLY),
  ]);
  assert.equal(after.name, "Test");
  // The policy passed in is not changed.
  assert.equal(before.rule?.length, 2);
});

test("writing an empty matrix leaves no empty rule array", () => {
  const after = writeMatrix(policy([matrixRule("Patient", FULL)]), {});
  assert.equal("rule" in after, false);
});

test("what is written reads back the same", () => {
  const matrix = { Patient: READ_ONLY, Observation: FULL };
  assert.deepEqual(readMatrix(writeMatrix(policy(), matrix)).matrix, matrix);
});

test("grantedTypes lists, in order, the types that grant something", () => {
  assert.deepEqual(
    grantedTypes({ Patient: READ_ONLY, Basic: NONE, Encounter: FULL }),
    ["Encounter", "Patient"],
  );
});
