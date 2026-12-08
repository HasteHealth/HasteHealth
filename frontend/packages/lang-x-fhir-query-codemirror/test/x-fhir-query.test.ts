import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { CompletionContext } from "@codemirror/autocomplete";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";

import {
  fhirpathDiagnostics,
  fhirType,
  objectType,
} from "@haste-health/lang-fp";
import type { FHIRPathScope } from "@haste-health/lang-fp";

import {
  maskTemplates,
  outsideTemplates,
  templateAt,
  xFhirQuery,
  xFhirQueryDiagnostics,
  xFhirQueryLanguages,
} from "../lib/index.js";
import type { XFHIRQueryShape } from "../lib/index.js";

const principal = objectType(
  {
    user: { type: fhirType("System.String") },
    practitioner: { type: fhirType("System.String") },
  },
  "Principal",
);
const scope: FHIRPathScope = {
  variables: { principal: { type: principal } },
  types: {
    elements: () => undefined,
    resourceTypes: () => ["Patient", "Practitioner"],
  },
};

function stateOf(doc: string, shape: XFHIRQueryShape = "Query") {
  const state = EditorState.create({
    doc,
    extensions: [xFhirQuery({ shape, fhirpath: { scope } })],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  return state;
}

/** The tree, with the FHIRPath mounted in each template. */
function treeOf(doc: string, shape: XFHIRQueryShape = "Query"): string {
  const state = stateOf(doc, shape);
  let out = "";
  syntaxTree(state).iterate({
    enter(node) {
      out += (out && !out.endsWith("(") ? "," : "") + node.name;
      if (node.node.firstChild) out += "(";
    },
    leave(node) {
      if (node.node.firstChild) out += ")";
    },
  });
  return out;
}

describe("grammar", () => {
  test("a search with a type, its values holding FHIRPath", () => {
    assert.equal(
      treeOf(
        "Patient?general-practitioner:Practitioner={{%principal.practitioner}},x&_count=5",
      ),
      "Query(ResourcePath(ResourceType),?,Parameter(ParameterName,:,Modifier,=,Value(Template({{,FHIRPath(MemberExpression(ExternalConstant,.,PropertyName)),}}),,,ValueText)),&,Parameter(ParameterName,=,Value(ValueText)))",
    );
  });

  test("a path with a template", () => {
    assert.equal(
      treeOf("Patient/{{%principal.user}}"),
      "Query(ResourcePath(ResourceType,/,PathSegment(Template({{,FHIRPath(MemberExpression(ExternalConstant,.,PropertyName)),}}))))",
    );
  });

  test("parameters alone, chained", () => {
    assert.equal(
      treeOf(
        "subject:Patient.name=a\\,b&code=http://loinc.org|1234-5",
        "Parameters",
      ),
      "Parameters(Parameter(ParameterName,:,Modifier,.,ParameterName,=,Value(ValueText)),&,Parameter(ParameterName,=,Value(ValueText)))",
    );
  });

  test("a read target", () => {
    assert.equal(
      treeOf("Practitioner/{{%principal.user}}", "Read"),
      "Read(PathSegment(SegmentText),/,PathSegment(Template({{,FHIRPath(MemberExpression(ExternalConstant,.,PropertyName)),}})))",
    );
  });

  test("a template ends at the first }}, as on the server", () => {
    assert.equal(
      treeOf("a={{ {} | x }}", "Parameters"),
      "Parameters(Parameter(ParameterName,=,Value(Template({{,FHIRPath(BinaryExpression(Null({,}),UnionOp,Identifier)),}}))))",
    );
  });

  test("each shape has its own top", () => {
    for (const shape of ["Query", "Parameters", "Read"] as const) {
      const state = EditorState.create({
        doc: "",
        extensions: [xFhirQueryLanguages[shape]],
      });
      assert.equal(syntaxTree(state).topNode.name, shape);
    }
  });
});

async function lint(doc: string, shape: XFHIRQueryShape = "Parameters") {
  const state = stateOf(doc, shape);
  const diagnostics = [
    ...(await xFhirQueryDiagnostics(state)),
    ...(await fhirpathDiagnostics(state)),
  ];
  return diagnostics.map((d) => `${d.source}: ${d.message}`);
}

describe("lint", () => {
  test("a valid query", async () => {
    assert.deepEqual(
      await lint("patient={{%principal.practitioner}}&status=active"),
      [],
    );
    assert.deepEqual(await lint(""), []);
    assert.deepEqual(
      await lint("Practitioner/{{%principal.user}}", "Read"),
      [],
    );
  });

  test("what the server rejects", async () => {
    assert.deepEqual(await lint("a={{ }}"), [
      "x-fhir-query: An expression is empty.",
    ]);
    assert.deepEqual(await lint("a=1}}"), [
      "x-fhir-query: This '}}' is not opened by '{{'.",
    ]);
    assert.deepEqual(await lint("a"), ["x-fhir-query: 'a' is not name=value."]);
    assert.deepEqual(await lint("a=1&&b=2"), [
      "x-fhir-query: An empty parameter: '&' needs name=value on each side.",
    ]);
    assert.deepEqual(await lint("a=1&"), [
      "x-fhir-query: An empty parameter: nothing follows this '&'.",
    ]);
    assert.ok(
      (await lint("a={{%principal")).includes(
        "x-fhir-query: This '{{' is not closed by '}}'.",
      ),
    );
  });

  test("the FHIRPath inside, against the scope", async () => {
    assert.deepEqual(await lint("a={{%nope}}&b={{%principal.nope}}"), [
      "FHIRPath: Unknown variable %nope.",
      "FHIRPath: 'nope' is not a member of Principal.",
    ]);
  });

  test("a %name outside {{ }} is not substituted", async () => {
    assert.deepEqual(await lint("patient=%principal.practitioner&code=%25"), [
      "x-fhir-query: '%principal.practitioner' outside {{ }} is not substituted; write {{%principal.practitioner}}.",
    ]);
  });

  test("a read is trimmed, and a templated type checked once substituted", async () => {
    assert.deepEqual(
      await lint(" Practitioner/{{%principal.user}} ", "Read"),
      [],
    );
    assert.deepEqual(
      await lint("{{%principal.user}}/{{%principal.practitioner}}", "Read"),
      [],
    );
    assert.deepEqual(await lint("", "Read"), []);
  });

  test("a read target", async () => {
    assert.deepEqual(await lint("Nope/{{%principal.user}}", "Read"), [
      "x-fhir-query: 'Nope' is not a resource type.",
    ]);
    assert.deepEqual(await lint("Patient/a?b", "Read"), [
      "x-fhir-query: A read names Type/id or an id, not a search or a longer path.",
    ]);
    assert.deepEqual(await lint("Patient/a_b", "Read"), [
      "x-fhir-query: A read's text can hold only letters, digits, '-' and '.'.",
    ]);
  });
});

describe("completion", () => {
  async function completeAt(
    text: string,
    shape: XFHIRQueryShape = "Parameters",
  ) {
    const pos = text.indexOf("|");
    const doc = text.slice(0, pos) + text.slice(pos + 1);
    const state = stateOf(doc, shape);
    const context = new CompletionContext(state, pos, true);
    const sources = state.languageDataAt<(c: CompletionContext) => unknown>(
      "autocomplete",
      pos,
    );
    for (const source of sources) {
      const result = (await source(context)) as {
        options: { label: string; displayLabel?: string }[];
      } | null;
      // As the list shows them: a variable is matched by its name, shown as `%name`.
      if (result) {
        return result.options.map(
          (option) => option.displayLabel ?? option.label,
        );
      }
    }
    return null;
  }

  test("the FHIRPath inside a template", async () => {
    const labels = await completeAt("a={{%principal.|}}");
    assert.deepEqual(labels?.slice(0, 2), ["user", "practitioner"]);
    assert.ok(labels?.includes("exists"));
  });

  test("an empty template offers what an expression starts with", async () => {
    const labels = await completeAt("a={{|}}");
    assert.ok(labels?.includes("%principal"));
    assert.ok(labels?.includes("exists"));
  });
});

describe("templates", () => {
  test("masking keeps offsets", () => {
    assert.equal(
      maskTemplates("a={{%x}}&b=Patient/{{%y"),
      "a=xxxxxx&b=Patient/xxxx",
    );
    assert.equal(templateAt("a={{%x}}", 4)?.contentFrom, 4);
    assert.equal(templateAt("a={{%x}}", 1), undefined);
  });

  test("a search source runs outside templates, on the masked text", async () => {
    const seen: string[] = [];
    const source = outsideTemplates((context) => {
      seen.push(context.state.doc.toString());
      return null;
    });
    const state = stateOf("a={{%x}}&b=");
    await source(new CompletionContext(state, state.doc.length, true));
    await source(new CompletionContext(state, 5, true));
    assert.deepEqual(seen, ["a=xxxxxx&b="]);
  });
});
