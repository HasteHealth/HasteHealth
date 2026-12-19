import { expect, test } from "@jest/globals";

import { typedPointer } from "@haste-health/fhir-pointer";
import { FHIR_VERSION, R4, R5 } from "@haste-health/fhir-types/versions";

import { ElementDefinition, ValidationCTX } from "../../types.js";
import { conformsToPattern, validatePattern } from "./pattern.js";

test("pattern validation", () => {
  // Test number primitives
  expect(conformsToPattern(1, 1)).toBeTruthy();
  expect(conformsToPattern(1, 2)).toBeFalsy();

  // Test string primitives
  expect(conformsToPattern("1", "1")).toBeTruthy();
  expect(conformsToPattern("1", "2")).toBeFalsy();

  // Test complex with different values on keys
  expect(conformsToPattern({ a: 1 }, { a: 1 })).toBeTruthy();
  expect(conformsToPattern({ a: 1 }, { a: 2 })).toBeFalsy();

  // Test complex with additional keys
  expect(conformsToPattern({ a: 1 }, { a: 1, b: 2 })).toBeTruthy();
  expect(conformsToPattern({ a: 1, b: 2 }, { a: 1 })).toBeFalsy();

  // Test nested logic
  expect(conformsToPattern({ a: { a: 1, b: 2 } }, { a: {} })).toBeFalsy();
  expect(
    conformsToPattern({ a: { a: 1, b: 2 } }, { a: { a: 1, b: 2 } }),
  ).toBeTruthy();
  // Test nested additional keys
  expect(
    conformsToPattern({ a: { a: 1, b: 2 } }, { a: { a: 1, b: 2, c: 3 } }),
  ).toBeTruthy();
  expect(conformsToPattern({ a: { a: 1, b: 2 } }, { a: { a: 1 } })).toBeFalsy();

  expect(
    conformsToPattern(
      { coding: [{ system: "http://loinc.org", code: "8480-6" }] },
      {
        coding: [
          {
            system: "http://loinc.org",
            code: "8462-4",
            display: "Diastolic blood pressure",
          },
        ],
        text: "Diastolic blood pressure",
      },
    ),
  ).toBeFalsy();
});

test("an element's pattern is read as the context's version", async () => {
  // CodeableReference is a type of pattern[x] in R5 only.
  const expected = { concept: { text: "fever" } };
  const element = {
    path: "Encounter.reason.value",
    patternCodeableReference: expected,
  } as ElementDefinition;
  const validate = (fhirVersion: FHIR_VERSION, value: unknown) =>
    validatePattern(
      { fhirVersion } as ValidationCTX,
      element,
      value,
      typedPointer(fhirVersion),
    );

  const other = { concept: { text: "cough" } };
  expect(await validate(R5, other)).toHaveLength(1);
  expect(await validate(R5, expected)).toEqual([]);
  // R4's ElementDefinition has no such element, so it asks for nothing.
  expect(await validate(R4, other)).toEqual([]);
});
