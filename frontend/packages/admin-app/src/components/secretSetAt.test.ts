import assert from "node:assert/strict";
import { test } from "node:test";

import type { Element } from "@haste-health/fhir-types/r4/types";

import { secretSetAt } from "./secretSetAt.ts";

const masked = (setAt?: string) =>
  ({
    extension: [
      {
        url: "http://hl7.org/fhir/StructureDefinition/data-absent-reason",
        valueCode: "masked",
      },
      ...(setAt
        ? [
            {
              url: "https://haste.health/fhir/StructureDefinition/secret-set-at",
              valueInstant: setAt,
            },
          ]
        : []),
    ],
  }) as Element;

test("a masked secret says when it was set", () => {
  assert.equal(
    secretSetAt(masked("2026-12-15T22:08:56.158821+00:00"))?.toISOString(),
    "2026-12-15T22:08:56.158Z",
  );
});

test("no secret is set without the element, the mask or a readable date", () => {
  assert.equal(secretSetAt(undefined), undefined);
  assert.equal(secretSetAt({}), undefined);
  assert.equal(secretSetAt(masked()), undefined);
  assert.equal(secretSetAt(masked("not a date")), undefined);
  assert.equal(
    secretSetAt({
      extension: [
        {
          url: "https://haste.health/fhir/StructureDefinition/secret-set-at",
          valueInstant: "2026-12-15T22:08:56Z",
        },
      ],
    } as Element),
    undefined,
  );
});
