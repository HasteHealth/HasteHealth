import assert from "node:assert/strict";
import { describe, test } from "node:test";

import {
  draftOf,
  messageOf,
  newExample,
  readOutcome,
  runExamples,
} from "./examples.ts";
import type { ProfileExample } from "./examples.ts";
import type { Generated, Profile } from "./types.ts";

const profile: Profile = {
  resourceType: "StructureDefinition",
  url: "http://example.org/p",
  type: "Patient",
};

const example = (change: Partial<ProfileExample>): ProfileExample => ({
  ...newExample("Patient", 0),
  ...change,
});

describe("reading an outcome", () => {
  test("a resource that conforms", () => {
    assert.deepEqual(
      readOutcome({
        issue: [
          { severity: "information", diagnostics: "The resource conforms." },
        ],
      }),
      { conforms: true, issues: [] },
    );
  });

  test("each finding names its element and its place", () => {
    const { conforms, issues } = readOutcome({
      issue: [
        {
          severity: "error",
          diagnostics:
            "Element: 'Patient.identifier:mrn' Minimum number of required values not met. Required: 1, Found: 0",
          location: ["/identifier"],
        },
      ],
    });
    assert.equal(conforms, false);
    assert.deepEqual(issues, [
      {
        severity: "error",
        message:
          "Element: 'Patient.identifier:mrn' Minimum number of required values not met. Required: 1, Found: 0",
        location: "/identifier",
        element: "Patient.identifier:mrn",
      },
    ]);
  });

  test("warnings do not stop a resource from conforming", () => {
    const { conforms, issues } = readOutcome({
      issue: [{ severity: "warning", diagnostics: "Something to look at." }],
    });
    assert.equal(conforms, true);
    assert.equal(issues.length, 1);
    assert.equal(issues[0].element, undefined);
  });
});

describe("running examples", () => {
  const failing = async () => ({
    issue: [
      { severity: "error", diagnostics: "Element: 'Patient.name' missing" },
    ],
  });
  const conforming = async () => ({ issue: [] });

  test("an example passes when the answer is the one it expects", async () => {
    const examples = [
      example({ id: "a", expect: "conforms" }),
      example({ id: "b", expect: "fails" }),
    ];
    const whenFailing = await runExamples(profile, examples, failing);
    assert.equal(whenFailing.a.status, "fail");
    assert.equal(whenFailing.b.status, "pass");
    const whenConforming = await runExamples(profile, examples, conforming);
    assert.equal(whenConforming.a.status, "pass");
    assert.equal(whenConforming.b.status, "fail");
  });

  test("text that is not JSON is not sent", async () => {
    let sent = 0;
    const outcomes = await runExamples(
      profile,
      [example({ id: "a", resource: "{ not json" })],
      async () => {
        sent++;
        return {};
      },
    );
    assert.equal(sent, 0);
    assert.equal(outcomes.a.status, "error");
  });

  test("a request the server refuses says why", async () => {
    const outcomes = await runExamples(
      profile,
      [example({ id: "a" })],
      async () => {
        throw Object.assign(new Error("400"), {
          response: {
            body: {
              resourceType: "OperationOutcome",
              issue: [{ diagnostics: "Unsupported discriminator type" }],
            },
          },
        });
      },
    );
    assert.deepEqual(outcomes.a, {
      status: "error",
      message: "Unsupported discriminator type",
    });
  });

  test("the profile is sent with each resource", async () => {
    const seen: unknown[] = [];
    await runExamples(
      profile,
      [example({ id: "a", resource: '{"resourceType":"Patient","id":"1"}' })],
      async (request) => {
        seen.push(request);
        return {};
      },
    );
    assert.deepEqual(seen, [
      { profile, resource: { resourceType: "Patient", id: "1" } },
    ]);
  });
});

test("the draft carries the generated snapshot and not what the server keeps", () => {
  const elements = [{ id: "Patient", path: "Patient" }];
  const draft = draftOf(
    { ...profile, meta: { versionId: "3" }, text: { status: "generated" } },
    { elements } as unknown as Generated,
  );
  assert.deepEqual(draft, { ...profile, snapshot: { element: elements } });
});

test("an error without an outcome is its own message", () => {
  assert.equal(messageOf(new Error("Network down")), "Network down");
  assert.equal(messageOf("plain"), "plain");
});
