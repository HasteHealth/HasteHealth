import assert from "node:assert/strict";
import { test } from "node:test";

import type { BundleEntry } from "@haste-health/fhir-types/r4/types";

import { buildChecks, expected, runChecks } from "./checks.ts";
import { FULL, NONE, READ_ONLY } from "./matrix.ts";

const PERMITTED = "Policy approved user access.";
const REFUSED = "Policy denied user access.";

const request = (entry: BundleEntry) =>
  `${entry.request?.method} ${entry.request?.url}`;

test("search and history are expected of read", () => {
  assert.equal(expected(READ_ONLY, "search"), true);
  assert.equal(expected(READ_ONLY, "history"), true);
  assert.equal(expected(READ_ONLY, "update"), false);
  assert.equal(expected({ ...NONE, create: true }, "search"), false);
});

test("every interaction is checked on each granted type", () => {
  const checks = buildChecks({ Patient: READ_ONLY, Basic: NONE }, ["Patient"]);

  assert.deepEqual(
    checks.map((check) => [request(check.entry), check.expected]),
    [
      ["POST Patient", false],
      ["GET Patient/access-check", true],
      ["GET Patient?_count=1", true],
      ["GET Patient/access-check/_history", true],
      ["PUT Patient/access-check", false],
      ["DELETE Patient/access-check", false],
    ],
  );
  // A write carries a body; a read does not.
  assert.ok(checks[0].entry.resource);
  assert.equal(checks[4].entry.resource?.id, "access-check");
  assert.equal(checks[1].entry.resource, undefined);
});

test("a type that grants nothing is read, and expected to be refused", () => {
  const checks = buildChecks({ Patient: FULL }, ["Patient", "Observation"]);
  const last = checks[checks.length - 1];

  assert.equal(checks.length, 7);
  assert.equal(request(last.entry), "GET Observation/access-check");
  assert.equal(last.expected, false);
});

test("a check passes when the server decides what the matrix says", async () => {
  const checks = buildChecks({ Patient: READ_ONLY }, ["Patient"]);
  const results = await runChecks({
    checks,
    // A server that permits every GET.
    evaluate: async (entry) =>
      entry.request?.method === "GET" ? PERMITTED : REFUSED,
  });

  assert.deepEqual(
    results.map((result) => result.status),
    ["pass", "pass", "pass", "pass", "pass", "pass"],
  );
  assert.deepEqual(
    results.map((result) => result.permitted),
    [false, true, true, true, false, false],
  );
});

test("a check fails when the server decides otherwise", async () => {
  const [create, read] = await runChecks({
    checks: buildChecks({ Patient: READ_ONLY }, ["Patient"]).slice(0, 2),
    evaluate: async (entry) =>
      entry.request?.method === "GET" ? REFUSED : PERMITTED,
  });

  assert.equal(create.status, "fail");
  assert.equal(create.permitted, true);
  assert.equal(read.status, "fail");
  assert.equal(read.permitted, false);
});

test("no decision is an error, not a refusal", async () => {
  const checks = buildChecks({ Patient: FULL }, ["Patient"]).slice(0, 3);
  const results = await runChecks({
    checks,
    evaluate: async (entry) => {
      if (entry.request?.method === "POST") throw new Error("Bad request");
      return entry.request?.url === "Patient?_count=1"
        ? "Target expression did not evaluate to a single value."
        : PERMITTED;
    },
  });

  assert.deepEqual(
    results.map((result) => [result.status, result.permitted, result.message]),
    [
      ["error", undefined, "Bad request"],
      ["pass", true, PERMITTED],
      [
        "error",
        undefined,
        "Target expression did not evaluate to a single value.",
      ],
    ],
  );
});

test("results keep the order of the checks, however they finish", async () => {
  const checks = buildChecks({ Patient: FULL, Observation: FULL }, []);
  const progress: number[] = [];
  let running = 0;
  let mostRunning = 0;

  const results = await runChecks({
    checks,
    concurrency: 3,
    onProgress: (done) => progress.push(done),
    evaluate: async () => {
      running += 1;
      mostRunning = Math.max(mostRunning, running);
      // Later checks finish sooner.
      await new Promise((resolve) => setTimeout(resolve, Math.random() * 5));
      running -= 1;
      return PERMITTED;
    },
  });

  assert.deepEqual(
    results.map((result) => `${result.resourceType} ${result.interaction}`),
    checks.map((check) => `${check.resourceType} ${check.interaction}`),
  );
  assert.deepEqual(
    progress,
    checks.map((_, index) => index + 1),
  );
  assert.equal(mostRunning, 3);
});

test("no checks, no work", async () => {
  assert.deepEqual(
    await runChecks({ checks: [], evaluate: async () => "" }),
    [],
  );
});
