import { fileTests } from "@lezer/generator/test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, test } from "node:test";

import { syntaxTree } from "@codemirror/language";

import { CompletionContext } from "@codemirror/autocomplete";

import {
  fhirType,
  fhirpathCompletionSource,
  fhirpathLanguage,
  objectType,
  focusAt,
  getScope,
  typeLabel,
  typeOf,
} from "../lib/index.js";
import { complete, lint, principal, stateOf, types } from "./support.ts";

describe("grammar", () => {
  const file = new URL("./grammar.txt", import.meta.url);
  for (const { name, run } of fileTests(
    readFileSync(file, "utf8"),
    "grammar.txt",
  )) {
    test(name, () => run(fhirpathLanguage.parser));
  }
});

const patient = { focus: fhirType("Patient"), types };

describe("completion", () => {
  test("a member after a dot, from the receiver's type", async () => {
    const result = await complete("Patient.name.|", patient);
    assert.ok(result);
    assert.deepEqual(result.labels.slice(0, 3), ["use", "family", "given"]);
    assert.ok(result.labels.includes("where"));
  });

  test("the focus's elements at the top level, and its type", async () => {
    const result = await complete("gen|", patient);
    assert.ok(result?.labels.includes("generalPractitioner"));
    assert.ok(result?.labels.includes("Patient"));
    assert.ok(!result?.labels.includes("Observation"));
  });

  test("a function's arguments see its input as the focus", async () => {
    const result = await complete("name.where(|", patient, true);
    assert.ok(result?.labels.includes("given"));
    assert.ok(result?.labels.includes("$index"));
    assert.ok(!result?.labels.includes("generalPractitioner"));
  });

  test("a backbone element's elements", async () => {
    const result = await complete("Patient.contact.|", patient);
    assert.deepEqual(result?.labels.slice(0, 2), ["name", "gender"]);
  });

  test("resolve() yields the reference's targets", async () => {
    const result = await complete(
      "Patient.generalPractitioner.resolve().|",
      patient,
    );
    assert.ok(result?.labels.includes("active"));
    assert.ok(result?.labels.includes("name"));
  });

  test("ofType() narrows a choice element", async () => {
    const result = await complete("Observation.value.ofType(Quantity).|", {
      focus: fhirType("Observation"),
      types,
    });
    assert.deepEqual(result?.labels.slice(0, 2), ["value", "unit"]);
  });

  test("type names in ofType() and after is", async () => {
    const inOfType = await complete("value.ofType(|", patient, true);
    assert.ok(inOfType?.labels.includes("Quantity"));
    assert.ok(inOfType?.labels.includes("String"));
    const afterIs = await complete("value is Qu|", patient);
    assert.ok(afterIs?.labels.includes("Quantity"));
    const qualified = await complete("value is FHIR.|", patient);
    assert.ok(qualified?.labels.includes("Patient"));
    assert.ok(!qualified?.labels.includes("String"));
  });

  test("variables after %, and their members", async () => {
    const scope = { types, variables: { principal: { type: principal } } };
    const variables = await complete("%|", scope);
    assert.equal(variables?.from, 0);
    assert.deepEqual(variables?.labels.slice(0, 1), ["%principal"]);
    assert.ok(variables?.labels.includes("%sct"));
    const members = await complete("%principal.|", scope);
    assert.deepEqual(members?.labels.slice(0, 2), ["user", "practitioner"]);
  });

  test("operators after a complete expression", async () => {
    const result = await complete("name.exists() a|", patient);
    assert.ok(result?.labels.includes("and"));
    assert.ok(result?.labels.includes("as"));
    assert.ok(!result?.labels.includes("name"));
  });

  test("a function name with its parentheses is replaced whole", async () => {
    const pos = "name.wh".length;
    const doc = "name.where(use = 'official')";
    const state = stateOf(doc, patient);
    const result = await fhirpathCompletionSource(
      new CompletionContext(state, pos, false),
    );
    assert.equal(result?.from, 5);
    assert.equal(result?.to, 10);
    const where = result?.options.find((o) => o.label === "where");
    assert.equal(where?.apply, undefined);
  });

  test("inside arguments, in the space before the closing parenthesis", async () => {
    const result = await complete("name.where( |)", patient, true);
    assert.ok(result?.labels.includes("given"));
    assert.ok(result?.labels.includes("$index"));
    assert.ok(!result?.labels.includes("Patient"));
  });

  test("an apostrophe in a block comment opens no string", async () => {
    const result = await complete("/* don't */ name.|", patient);
    assert.ok(result?.labels.includes("given"));
  });

  test("nothing inside a string or a comment", async () => {
    assert.equal(await complete("name.where(use = 'off|", patient), null);
    assert.equal(await complete("// name.|", patient), null);
  });

  test("$this and $index", async () => {
    const result = await complete("name.where($|", patient);
    assert.deepEqual(result?.labels, ["$this", "$index"]);
  });

  test("known values inside a compared string", async () => {
    const request = objectType(
      { type: { values: ["read", "search"] } },
      "Request",
    );
    const result = await complete("%request.type = 're|'", {
      variables: { request: { type: request } },
    });
    assert.deepEqual(result?.labels, ["read", "search"]);
    assert.equal(result?.from, 17);
    // Not closed yet, as without closeBrackets.
    const unclosed = await complete("%request.type = 're|", {
      variables: { request: { type: request } },
    });
    assert.deepEqual(unclosed?.labels, ["read", "search"]);
    assert.equal(unclosed?.from, 17);
  });

  test("what cannot be read here is not offered", async () => {
    const scope = {
      variables: {
        principal: { type: principal },
        target: {
          unavailable:
            "A rule target cannot use the request-scope attribute 'target'.",
        },
      },
    };
    const result = await complete("%|", scope);
    assert.ok(result?.labels.includes("%principal"));
    assert.ok(!result?.labels.includes("%target"));
  });

  test("the scope can change without a new editor", async () => {
    const before = await complete("%|", { variables: { a: {} } });
    const after = await complete("%|", { variables: { b: {} } });
    assert.ok(before?.labels.includes("%a"));
    assert.ok(after?.labels.includes("%b") && !after.labels.includes("%a"));
  });
});

describe("lint", () => {
  test("a valid expression has no diagnostics", async () => {
    assert.deepEqual(
      await lint(
        "Patient.name.where(use = 'official').given.first().exists()",
        patient,
      ),
      [],
    );
  });

  test("syntax errors", async () => {
    assert.deepEqual(await lint("Patient.name.", patient), [
      "error: The expression is incomplete.",
    ]);
  });

  test("unknown variables, when the scope declares variables", async () => {
    const scope = { variables: { principal: { type: principal } } };
    assert.deepEqual(
      await lint("%principal.user | %sct | %`vs-x` | %nope", scope),
      ["error: Unknown variable %nope."],
    );
    // Without declared variables, any name goes.
    assert.deepEqual(await lint("%nope", {}), []);
  });

  test("what cannot be read here, with the reason", async () => {
    const reason =
      "A rule target cannot use the request-scope attribute 'target'.";
    const restricted = objectType(
      {
        user: {},
        careTeams: {
          unavailable:
            "An attribute cannot depend on the attribute 'careTeams'.",
        },
      },
      "Principal",
    );
    assert.deepEqual(
      await lint("%target | %principal.careTeams", {
        variables: {
          target: { unavailable: reason },
          principal: { type: restricted },
        },
      }),
      [
        `error: ${reason}`,
        "error: An attribute cannot depend on the attribute 'careTeams'.",
      ],
    );
  });

  test("unknown members and elements", async () => {
    const scope = { ...patient, variables: { principal: { type: principal } } };
    assert.deepEqual(await lint("%principal.nope | name.nope", scope), [
      "error: 'nope' is not a member of Principal.",
      "warning: 'nope' is not an element of HumanName.",
    ]);
  });

  test("type names in arguments are not elements", async () => {
    assert.deepEqual(
      await lint(
        "Observation.value.ofType(Quantity).exists() and value.ofType(FHIR.Quantity).exists() and subject.getReferenceKey(Patient).exists() and value.as(Quantity).exists()",
        { focus: fhirType("Observation"), types },
      ),
      [],
    );
  });

  test("any resource has any element", async () => {
    assert.deepEqual(
      await lint("anything.resolve().status | contained.status", patient),
      [],
    );
  });

  test("what the server's parser refuses", async () => {
    assert.deepEqual(
      await lint(
        "name .given | name. given | name [0] | name.where (true) | { } | trueValue",
        patient,
      ),
      [
        "error: The server allows no space or comment before '.'.",
        "error: The server allows no space or comment after '.'.",
        "error: The server allows no space or comment before '['.",
        "error: The server allows no space or comment between a function's name and '('.",
        "error: Write the empty collection as {}, with nothing between the braces.",
        "error: The server reads 'true' at the start of 'trueValue' as a boolean; write it as `trueValue`.",
        "warning: 'trueValue' is not an element of Patient.",
      ],
    );
    assert.deepEqual(await lint("Patient.name\n  .given", patient), [
      "error: The server allows no space or comment before '.'.",
    ]);
    assert.deepEqual(await lint("// nothing", patient), [
      "error: There is no expression here, only comments.",
    ]);
    assert.deepEqual(await lint("", patient), []);
  });

  test("unknown functions and the wrong number of arguments", async () => {
    assert.deepEqual(await lint("nope() | where() | substring(1, 2, 3)"), [
      "error: Unknown function 'nope'.",
      "error: where(criteria) takes 1 argument, not 0.",
      "error: substring(start[, length]) takes 1 to 2 arguments, not 3.",
    ]);
  });

  test("special variables", async () => {
    assert.deepEqual(await lint("$index | $total | name.where($index > 0)"), [
      "error: $index is only defined in a function's arguments.",
      "error: $total is not supported.",
    ]);
  });
});

describe("types", () => {
  async function typeAt(doc: string, scope = patient) {
    const state = stateOf(doc, scope);
    const top = syntaxTree(state).topNode.firstChild!;
    const cx = { state, scope: getScope(state) };
    return typeLabel(await typeOf(cx, top, await focusAt(cx, top)));
  }

  test("of navigation, functions and operators", async () => {
    assert.equal(await typeAt("Patient.name.given"), "string");
    assert.equal(
      await typeAt("name.where(use = 'official').first()"),
      "HumanName",
    );
    assert.equal(await typeAt("name.exists()"), "Boolean");
    assert.equal(await typeAt("name.count() + 1"), "Integer");
    assert.equal(await typeAt("'a' & 'b'"), "String");
    assert.equal(await typeAt("name.select(given)"), "string");
    assert.equal(
      await typeAt("iif(true, name, contact)"),
      "HumanName | BackboneElement",
    );
    assert.equal(await typeAt("(name as FHIR.HumanName)"), "HumanName");
    assert.equal(await typeAt("@2024-01-01"), "Date");
    assert.equal(
      await typeAt("(generalPractitioner | link).resolve()"),
      "Practitioner | Organization | Observation",
    );
    assert.equal(
      await typeAt("generalPractitioner"),
      "Reference(Practitioner | Organization)",
    );
  });
});
