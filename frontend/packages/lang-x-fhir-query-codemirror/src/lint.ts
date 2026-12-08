/**
 * Checks of an x-fhir-query outside its `{{ }}`, matching what the server rejects
 * when it reads one. The FHIRPath inside is checked by lang-fp's linter.
 */
import { syntaxTree } from "@codemirror/language";
import { Diagnostic, linter } from "@codemirror/lint";
import { EditorState, Extension } from "@codemirror/state";
import { IterMode, SyntaxNode } from "@lezer/common";

import { fhirpathScope, getScope } from "@haste-health/lang-fp";

function diagnostic(
  from: number,
  to: number,
  message: string,
  severity: Diagnostic["severity"] = "error",
): Diagnostic {
  return { from, to, severity, source: "x-fhir-query", message };
}

/**
 * Whether a template's expression is blank. Read from the text: the FHIRPath tree
 * mounted on its content takes the content node's place.
 */
function isEmptyTemplate(state: EditorState, template: SyntaxNode): boolean {
  const open = template.getChild("{{");
  const close = template.getChild("}}");
  if (!open) return false;
  return (
    state.sliceDoc(open.to, close ? close.from : template.to).trim() === ""
  );
}

/** Pairs without a `=`, and pairs left empty by a stray `&`. */
function parameterDiagnostics(
  state: EditorState,
  top: SyntaxNode,
): Diagnostic[] {
  const diagnostics: Diagnostic[] = [];
  // What is waiting for a parameter: the start of the list, a `&`, or nothing.
  let waiting: "start" | SyntaxNode | null =
    top.name === "Parameters" ? "start" : null;
  for (let child = top.firstChild; child; child = child.nextSibling) {
    if (child.name === "?") {
      waiting = "start";
    } else if (child.name === "&") {
      if (waiting !== null) {
        diagnostics.push(
          diagnostic(
            child.from,
            child.to,
            "An empty parameter: '&' needs name=value on each side.",
          ),
        );
      }
      waiting = child;
    } else if (child.name === "Parameter") {
      waiting = null;
      if (!child.getChild("=")) {
        const text = state.sliceDoc(child.from, child.to);
        diagnostics.push(
          diagnostic(child.from, child.to, `'${text}' is not name=value.`),
        );
      }
    }
  }
  // A trailing `&`; an empty list (nothing, or a `?` alone) is fine.
  if (waiting !== null && waiting !== "start") {
    diagnostics.push(
      diagnostic(
        waiting.from,
        waiting.to,
        "An empty parameter: nothing follows this '&'.",
      ),
    );
  }
  return diagnostics;
}

const READ_TEXT = /^[A-Za-z0-9.\-/]*$/;

/**
 * A read target is `Type/id` or an id, its text letters, digits, `-` and `.`. The
 * server trims it first, so space around the whole is allowed; a type written as an
 * expression is checked only once it is substituted, as there.
 */
async function readDiagnostics(
  state: EditorState,
  top: SyntaxNode,
): Promise<Diagnostic[]> {
  const doc = state.doc.toString();
  // Nothing written yet: not an error until something is.
  if (doc === "") return [];
  const trimFrom = doc.length - doc.trimStart().length;
  const trimTo = doc.trimEnd().length;
  if (trimTo <= trimFrom) {
    return [diagnostic(0, doc.length, "A read names Type/id or an id.")];
  }
  const diagnostics: Diagnostic[] = [];
  top.cursor(IterMode.IgnoreMounts).iterate((node) => {
    if (node.name !== "SegmentText") return undefined;
    const from = Math.max(node.from, trimFrom);
    const to = Math.min(node.to, trimTo);
    if (to > from && !READ_TEXT.test(state.sliceDoc(from, to))) {
      diagnostics.push(
        diagnostic(
          from,
          to,
          "A read's text can hold only letters, digits, '-' and '.'.",
        ),
      );
    }
    return false;
  });
  const segments = top.getChildren("PathSegment");
  const typeSegment = segments.length === 2 ? segments[0] : undefined;
  if (typeSegment && !typeSegment.getChild("Template")) {
    const name = state.sliceDoc(typeSegment.from, typeSegment.to).trim();
    const resourceTypes = await getScope(state).types?.resourceTypes?.();
    if (resourceTypes && !resourceTypes.includes(name)) {
      diagnostics.push(
        diagnostic(
          typeSegment.from,
          typeSegment.to,
          `'${name}' is not a resource type.`,
        ),
      );
    }
  }
  return diagnostics;
}

/** `%name` (and its members) as the server finds one in literal text. */
const LITERAL_VARIABLE = /%([A-Za-z_][A-Za-z0-9_.]*)/g;

/**
 * A `%name` outside `{{ }}` is text, not substituted. The server refuses it in a
 * policy's queries, so it is an error where the scope declares variables, and a
 * warning otherwise (it may be meant as text).
 */
function literalVariableDiagnostics(
  state: EditorState,
  node: SyntaxNode,
): Diagnostic[] {
  const text = state.sliceDoc(node.from, node.to);
  const severity = getScope(state).variables ? "error" : "warning";
  return [...text.matchAll(LITERAL_VARIABLE)].map((match) => {
    const written = `%${match[1].replace(/\.+$/, "")}`;
    const from = node.from + (match.index ?? 0);
    return diagnostic(
      from,
      from + written.length,
      `'${written}' outside {{ }} is not substituted; write {{${written}}}.`,
      severity,
    );
  });
}

/** The diagnostics for the x-fhir-query in `state`, outside its `{{ }}`. */
export async function xFhirQueryDiagnostics(
  state: EditorState,
): Promise<Diagnostic[]> {
  const tree = syntaxTree(state);
  const top = tree.topNode;
  // A read with nothing written yet is not an error until something is.
  if (top.name === "Read" && state.doc.length === 0) return [];
  const diagnostics: Diagnostic[] = [];

  top.cursor(IterMode.IgnoreMounts).iterate((ref) => {
    const node = ref.node;
    if (node.type.isError) {
      const parent = node.parent;
      const text = state.sliceDoc(node.from, node.to);
      if (parent?.name === "Template" && !parent.getChild("}}")) {
        diagnostics.push(
          diagnostic(
            parent.from,
            parent.from + 2,
            "This '{{' is not closed by '}}'.",
          ),
        );
      } else if (text.includes("}}")) {
        const at = node.from + text.indexOf("}}");
        diagnostics.push(
          diagnostic(at, at + 2, "This '}}' is not opened by '{{'."),
        );
      } else if (text.includes("{{")) {
        diagnostics.push(
          diagnostic(
            node.from,
            node.to,
            "An expression can only stand in a value.",
          ),
        );
      } else if (top.name === "Read") {
        diagnostics.push(
          diagnostic(
            node.from,
            node.to,
            "A read names Type/id or an id, not a search or a longer path.",
          ),
        );
      } else {
        diagnostics.push(
          diagnostic(
            node.from,
            node.to,
            text ? `Unexpected '${text}'.` : "Something is missing here.",
          ),
        );
      }
      return false;
    }
    switch (node.name) {
      case "Template":
        if (!node.getChild("}}")) {
          diagnostics.push(
            diagnostic(
              node.from,
              node.from + 2,
              "This '{{' is not closed by '}}'.",
            ),
          );
        } else if (isEmptyTemplate(state, node)) {
          diagnostics.push(
            diagnostic(node.from, node.to, "An expression is empty."),
          );
        }
        return false;
      case "ValueText":
      case "SegmentText": {
        diagnostics.push(...literalVariableDiagnostics(state, node));
        const text = state.sliceDoc(node.from, node.to);
        const at = text.indexOf("}}");
        if (at >= 0) {
          diagnostics.push(
            diagnostic(
              node.from + at,
              node.from + at + 2,
              "This '}}' is not opened by '{{'.",
            ),
          );
        }
        return false;
      }
      default:
        return undefined;
    }
  });

  if (top.name === "Read")
    diagnostics.push(...(await readDiagnostics(state, top)));
  else diagnostics.push(...parameterDiagnostics(state, top));

  return diagnostics.sort((a, b) => a.from - b.from);
}

/** The x-fhir-query linter; one instance, however many supports include it. */
export const xFhirQueryLinter: Extension = linter(
  (view) => xFhirQueryDiagnostics(view.state),
  {
    delay: 300,
    // A read's type is checked against the scope's types.
    needsRefresh: (update) =>
      update.startState.facet(fhirpathScope) !==
      update.state.facet(fhirpathScope),
  },
);
