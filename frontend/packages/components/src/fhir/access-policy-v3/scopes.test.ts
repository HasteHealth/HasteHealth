import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";

import { fhirpath, fhirpathDiagnostics } from "@haste-health/lang-fp";
import type { FHIRPathScope } from "@haste-health/lang-fp";
import {
  xFhirQuery,
  xFhirQueryDiagnostics,
} from "@haste-health/lang-x-fhir-query";
import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";

import { accessPolicyV3OperationQuery, accessPolicyV3Scope } from "./scopes.ts";
import type { AccessPolicyV3Site } from "./scopes.ts";

const policy = {
  resourceType: "AccessPolicyV3",
  combining: "deny-overrides",
  attribute: [
    {
      attributeId: "careTeams",
      scope: "principal",
      operation: {
        type: "search-type",
        resourceType: "CareTeam",
        parameters: "participant={{%principal.practitioner}}",
      },
    },
    {
      attributeId: "encounter",
      scope: "request",
      operation: { type: "read", parameters: "Encounter/{{%request.id}}" },
    },
    {
      attributeId: "patient",
      scope: "request",
      operation: {
        type: "read",
        resourceType: "Patient",
        parameters: "{{%encounter.subject.reference}}",
      },
    },
  ],
} as unknown as AccessPolicyV3;

async function lintExpression(expression: string, site: AccessPolicyV3Site) {
  const scope: FHIRPathScope = accessPolicyV3Scope(policy, site);
  const state = EditorState.create({
    doc: expression,
    extensions: [fhirpath({ scope })],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  return (await fhirpathDiagnostics(state)).map((d) => d.message);
}

async function lintQuery(query: string, site: AccessPolicyV3Site) {
  const scope = accessPolicyV3Scope(policy, site);
  const shape =
    site.kind === "operation"
      ? accessPolicyV3OperationQuery(policy.attribute?.[site.attribute]).shape
      : "Parameters";
  const state = EditorState.create({
    doc: query,
    extensions: [xFhirQuery({ shape, fhirpath: { scope } })],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  return [
    ...(await xFhirQueryDiagnostics(state)),
    ...(await fhirpathDiagnostics(state)),
  ].map((d) => d.message);
}

describe("AccessPolicyV3 scopes", () => {
  test("a target reads %request, %principal and principal-scope attributes", async () => {
    assert.deepEqual(
      await lintExpression(
        "%request.type = 'read' and %principal.careTeams.exists() and %careTeams.exists()",
        { kind: "target" },
      ),
      [],
    );
    assert.deepEqual(
      await lintExpression("%target.exists() or %patient.exists()", {
        kind: "target",
      }),
      [
        "A rule target cannot use the request-scope attribute 'target'.",
        "A rule target cannot use the request-scope attribute 'patient'.",
      ],
    );
  });

  test("a condition reads everything", async () => {
    assert.deepEqual(
      await lintExpression(
        "%target.id = %patient.id and %principal.user.exists()",
        {
          kind: "condition",
        },
      ),
      [],
    );
  });

  test("request-scope attributes are not %principal members", async () => {
    assert.deepEqual(
      await lintExpression("%principal.patient", { kind: "condition" }),
      [
        "'patient' is a request-scope attribute, not a %principal attribute; read it as %patient.",
      ],
    );
  });

  test("a constraint substitutes %principal values alone", async () => {
    assert.deepEqual(
      await lintQuery("subject={{%principal.careTeams.subject.reference}}", {
        kind: "data",
      }),
      [],
    );
    assert.deepEqual(
      await lintQuery("subject={{%request.id}}&b={{%target.id}}", {
        kind: "data",
      }),
      [
        "A constraint can only substitute %principal values, not %request.",
        "A constraint cannot use the request-scope attribute 'target'.",
      ],
    );
  });

  test("a %name outside {{ }} is refused, as on save", async () => {
    assert.deepEqual(
      await lintQuery("patient=%principal.practitioner", { kind: "data" }),
      [
        "'%principal.practitioner' outside {{ }} is not substituted; write {{%principal.practitioner}}.",
      ],
    );
  });

  test("a principal-scope attribute's operation reads built-ins alone", async () => {
    const site = { kind: "operation", attribute: 0 } as const;
    assert.deepEqual(
      await lintQuery("participant={{%principal.practitioner}}", site),
      [],
    );
    assert.deepEqual(
      await lintQuery("a={{%request.id}}&b={{%principal.careTeams}}", site),
      [
        "A principal-scope attribute cannot use %request.",
        "An attribute cannot depend on the attribute 'careTeams'.",
      ],
    );
  });

  test("a request-scope attribute's operation reads one hop", async () => {
    // `patient` reads `encounter`, which reads no attribute.
    assert.deepEqual(
      await lintQuery("{{%encounter.subject.reference}}", {
        kind: "operation",
        attribute: 2,
      }),
      [],
    );
    // `encounter` cannot read `patient`, which reads another.
    assert.deepEqual(
      await lintQuery("{{%patient.id}}", { kind: "operation", attribute: 1 }),
      [
        "'patient' reads another attribute, and a request-scope attribute may read only one that reads none.",
      ],
    );
    assert.deepEqual(
      await lintQuery("Encounter/{{%encounter.id}}", {
        kind: "operation",
        attribute: 1,
      }),
      ["An attribute cannot read itself."],
    );
  });

  test("attributes are typed by their operation", () => {
    const variables = accessPolicyV3Scope(policy, {
      kind: "condition",
    }).variables!;
    assert.deepEqual(variables.careTeams.type, {
      kind: "fhir",
      name: "CareTeam",
    });
    assert.equal(variables.careTeams.many, true);
    assert.deepEqual(variables.encounter.type, {
      kind: "fhir",
      name: "Encounter",
    });
    assert.deepEqual(variables.patient.type, { kind: "fhir", name: "Patient" });
  });

  test("an operation's query shape", () => {
    assert.deepEqual(accessPolicyV3OperationQuery(policy.attribute?.[0]), {
      shape: "Parameters",
      resourceType: "CareTeam",
    });
    assert.deepEqual(accessPolicyV3OperationQuery(policy.attribute?.[1]), {
      shape: "Read",
    });
  });
});
