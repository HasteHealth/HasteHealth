import assert from "node:assert/strict";
import { describe, test } from "node:test";

import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";

import {
  STARTERS,
  addRule,
  getRule,
  moveRule,
  newDecisionRule,
  newPolicy,
  parsePath,
  pathString,
  removeRule,
  updateRule,
} from "./model.ts";

const named = (name: string, nested: object[] = []) =>
  ({
    ...newDecisionRule(),
    name,
    rule: nested.length ? nested : undefined,
  }) as never;

const policy = {
  ...newPolicy(),
  rule: [named("a"), named("b", [named("b0"), named("b1")]), named("c")],
} as AccessPolicyV3;

const names = (p: AccessPolicyV3) => (p.rule ?? []).map((r) => r.name);

describe("rule paths", () => {
  test("as the server writes them", () => {
    assert.equal(pathString([1, 0]), "rule[1].rule[0]");
    assert.deepEqual(
      parsePath("AccessPolicyV3.rule[1].rule[0].target: nope"),
      [1, 0],
    );
    assert.equal(parsePath("AccessPolicyV3: nope"), undefined);
  });

  test("read, update, add, remove and move without changing the original", () => {
    assert.equal(getRule(policy, [1, 1])?.name, "b1");

    const renamed = updateRule(policy, [1, 0], (rule) => ({
      ...rule,
      name: "x" as never,
    }));
    assert.equal(getRule(renamed, [1, 0])?.name, "x");
    assert.equal(getRule(policy, [1, 0])?.name, "b0");

    assert.equal(
      getRule(addRule(policy, [1], named("b2")), [1, 2])?.name,
      "b2",
    );
    assert.deepEqual(names(addRule(policy, [], named("d"))), [
      "a",
      "b",
      "c",
      "d",
    ]);

    assert.deepEqual(names(removeRule(policy, [0])), ["b", "c"]);
    // A group left without rules has no `rule` element, not an empty one.
    const emptied = removeRule(removeRule(policy, [1, 0]), [1, 0]);
    assert.equal(getRule(emptied, [1])?.rule, undefined);

    assert.deepEqual(names(moveRule(policy, [2], -1)), ["a", "c", "b"]);
    assert.deepEqual(names(moveRule(policy, [0], -1)), ["a", "b", "c"]);
  });
});

describe("starters", () => {
  test("each adds rules to a new policy and keeps what is there", () => {
    for (const starter of STARTERS) {
      const made = starter.apply(policy);
      assert.ok((made.rule?.length ?? 0) > 3, starter.id);
      assert.deepEqual(names(made).slice(0, 3), ["a", "b", "c"]);
    }
  });

  test("the care team starter takes an attribute id that is free", () => {
    const starter = STARTERS.find((s) => s.id === "care-team")!;
    const twice = starter.apply(starter.apply(newPolicy()));
    assert.deepEqual(
      twice.attribute?.map((a) => a.attributeId),
      ["careTeams", "careTeams2"],
    );
    assert.match(
      twice.rule?.at(-1)?.data?.[0].search as string,
      /%principal\.careTeams2\./,
    );
  });
});
