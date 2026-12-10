/**
 * Checks of the FHIRPath in an editor, standalone or inside an x-fhir-query:
 * syntax, and what the server would reject when it evaluates the expression (an
 * unknown `%variable` or function, the wrong number of arguments), against the
 * scope in the state.
 */
import { syntaxTree } from "@codemirror/language";
import { Diagnostic, linter } from "@codemirror/lint";
import { EditorState, Extension } from "@codemirror/state";
import { SyntaxNode } from "@lezer/common";

import { arity, signature } from "./functions.js";
import {
  InferContext,
  argumentsOf,
  childrenOf,
  comparedWith,
  enclosingCall,
  focusAt,
  identifierName,
  inArguments,
  lookupVariable,
  membersOf,
  textOf,
  typeOf,
  variableName,
} from "./infer.js";
import {
  fhirpathScope,
  getScope,
  stringLiteral,
  typeLabel,
  valuesLabel,
} from "./scope.js";

/** The FHIRPath roots in `state`, including those inside other languages. */
function fhirpathRoots(state: EditorState): SyntaxNode[] {
  const roots: SyntaxNode[] = [];
  syntaxTree(state).iterate({
    enter(node) {
      if (node.name === "FHIRPath") {
        roots.push(node.node);
        return false;
      }
      return undefined;
    },
  });
  return roots;
}

function syntaxDiagnostics(state: EditorState, root: SyntaxNode): Diagnostic[] {
  const diagnostics: Diagnostic[] = [];
  root.cursor().iterate((node) => {
    if (!node.type.isError) return undefined;
    const text = state.sliceDoc(node.from, node.to).trim();
    let message: string;
    if (text)
      message = `Unexpected '${text.length > 20 ? `${text.slice(0, 20)}…` : text}'.`;
    else if (node.from >= root.to) message = "The expression is incomplete.";
    else message = "An expression is missing here.";
    diagnostics.push({
      from: node.from,
      to: node.to,
      severity: "error",
      source: "FHIRPath",
      message,
    });
    return false;
  });
  return diagnostics;
}

/**
 * What the server's parser refuses although the grammar here, which reads the
 * specification, accepts it: space or comments around `.`, before `[` and before a
 * function's `(`; `{ }`; a name at the start of a term that begins with `true` or
 * `false`; and an expression that is only comments.
 */
function strictDiagnostics(state: EditorState, root: SyntaxNode): Diagnostic[] {
  const diagnostics: Diagnostic[] = [];
  const gap = (from: number, to: number, message: string) => {
    if (to > from) diagnostics.push(range(from, to, message));
  };
  if (
    !childrenOf(root).some((child) => child.type.is("Expression")) &&
    state.sliceDoc(root.from, root.to).trim() !== "" &&
    !hasError(root)
  ) {
    diagnostics.push(
      range(root.from, root.to, "There is no expression here, only comments."),
    );
  }
  root.cursor().iterate((ref) => {
    const node = ref.node;
    switch (node.name) {
      case "MemberExpression": {
        const [receiver] = childrenOf(node);
        const dot = node.getChild(".");
        if (!receiver || !dot) break;
        gap(
          receiver.to,
          dot.from,
          "The server allows no space or comment before '.'.",
        );
        const member = dot.nextSibling;
        if (member && !member.type.isError) {
          gap(
            dot.to,
            member.from,
            "The server allows no space or comment after '.'.",
          );
        }
        break;
      }
      case "IndexExpression": {
        const [receiver] = childrenOf(node);
        const bracket = node.getChild("[");
        if (receiver && bracket) {
          gap(
            receiver.to,
            bracket.from,
            "The server allows no space or comment before '['.",
          );
        }
        break;
      }
      case "FunctionCall": {
        const name = node.getChild("FunctionName");
        const args = node.getChild("ArgList");
        if (name && args) {
          gap(
            name.to,
            args.from,
            "The server allows no space or comment between a function's name and '('.",
          );
        }
        const parent = node.parent;
        const afterDot =
          parent?.name === "MemberExpression" && node.from > parent.from;
        if (name && !afterDot) literalPrefix(state, name, diagnostics);
        break;
      }
      case "Identifier":
        literalPrefix(state, node, diagnostics);
        break;
      case "Null":
        if (state.sliceDoc(node.from, node.to) !== "{}") {
          diagnostics.push(
            range(
              node.from,
              node.to,
              "Write the empty collection as {}, with nothing between the braces.",
            ),
          );
        }
        break;
    }
  });
  return diagnostics;
}

/**
 * The server reads `true` or `false` at the start of a term as the boolean, so a name
 * there that begins with one (`trueValue`) does not parse.
 */
function literalPrefix(
  state: EditorState,
  node: SyntaxNode,
  diagnostics: Diagnostic[],
) {
  const text = state.sliceDoc(node.from, node.to);
  const literal = /^(true|false)[A-Za-z0-9_]/.exec(text);
  if (literal) {
    diagnostics.push(
      range(
        node.from,
        node.to,
        `The server reads '${literal[1]}' at the start of '${text}' as a boolean; write it as \`${text}\`.`,
      ),
    );
  }
}

/** Whether `node` is in an argument that names a type, as in `ofType(Quantity)`. */
function inTypeArgument(cx: InferContext, node: SyntaxNode): boolean {
  const call = enclosingCall(cx, node, node.from);
  const parameters = call?.fn?.parameters;
  if (!call || !parameters?.length) return false;
  return (
    parameters[Math.min(call.index, parameters.length - 1)].typeSpecifier ===
    true
  );
}

async function semanticDiagnostics(
  cx: InferContext,
  root: SyntaxNode,
): Promise<Diagnostic[]> {
  const diagnostics: Diagnostic[] = [];
  const nodes: SyntaxNode[] = [];
  root.cursor().iterate((node) => {
    nodes.push(node.node);
  });

  for (const node of nodes) {
    switch (node.name) {
      case "ExternalConstant": {
        const text = textOf(cx.state, node);
        if (text === "%") {
          diagnostics.push(
            error(node, "A variable name is missing after '%'."),
          );
          break;
        }
        const variable = lookupVariable(cx.scope, variableName(text));
        if (variable?.unavailable) {
          diagnostics.push(error(node, variable.unavailable));
        } else if (cx.scope.variables && !variable) {
          // Without declared variables, any name is accepted.
          diagnostics.push(error(node, `Unknown variable ${text}.`));
        }
        break;
      }

      case "SpecialVariable": {
        const text = textOf(cx.state, node);
        if (text === "$this") break;
        if (text === "$index") {
          if (!inArguments(node)) {
            diagnostics.push(
              error(node, "$index is only defined in a function's arguments."),
            );
          }
          break;
        }
        diagnostics.push(
          error(
            node,
            text === "$total"
              ? "$total is not supported."
              : `Unknown special variable ${text}; use $this or $index.`,
          ),
        );
        break;
      }

      case "FunctionCall": {
        const [nameNode, argList] = childrenOf(node);
        if (!nameNode) break;
        const name = identifierName(textOf(cx.state, nameNode));
        const fn = cx.scope.functionsByName.get(name);
        if (!fn) {
          diagnostics.push(error(nameNode, `Unknown function '${name}'.`));
          break;
        }
        if (!argList || hasError(argList)) break;
        const count = argumentsOf(argList).length;
        const [min, max] = arity(fn);
        if (count < min || count > max) {
          diagnostics.push(
            error(
              nameNode,
              `${signature(fn)} takes ${describeArity(min, max)}, not ${count}.`,
            ),
          );
        }
        break;
      }

      case "PropertyName": {
        const member = node.parent;
        const receiver = member?.firstChild;
        if (member?.name !== "MemberExpression" || !receiver) break;
        if (inTypeArgument(cx, node)) break;
        const receiverType = await typeOf(
          cx,
          receiver,
          await focusAt(cx, member),
        );
        await checkMember(cx, node, receiverType, diagnostics);
        break;
      }

      case "String": {
        const compared = await comparedWith(cx, node);
        const values = compared?.member.values;
        if (!compared || !values?.length) break;
        const value = stringValue(textOf(cx.state, node));
        if (values.includes(value)) break;
        const close = values.find(
          (other) => other.toLowerCase() === value.toLowerCase(),
        );
        // `~` compares without regard to case.
        if (close && compared.operator.endsWith("~")) break;
        diagnostics.push({
          from: node.from,
          to: node.to,
          // It is valid FHIRPath; the comparison is just never true.
          severity: "warning",
          source: "FHIRPath",
          message: close
            ? `${textOf(cx.state, compared.other)} is never ${stringLiteral(value)}; did you mean ${stringLiteral(close)}?`
            : `${textOf(cx.state, compared.other)} is never ${stringLiteral(value)}. It is one of ${valuesLabel(values, 120)}.`,
        });
        break;
      }

      case "Identifier": {
        // A type name, not an element: `Quantity` in `ofType(Quantity)`.
        if (inTypeArgument(cx, node)) break;
        // A bare name at the top level reads the focus, unless it names its type.
        const focus = await focusAt(cx, node);
        if (await typeOf(cx, node, focus)) break;
        await checkMember(cx, node, focus, diagnostics);
        break;
      }
    }
  }
  return diagnostics;
}

async function checkMember(
  cx: InferContext,
  node: SyntaxNode,
  type: Parameters<typeof membersOf>[1],
  diagnostics: Diagnostic[],
) {
  // Any resource: its elements are those of whichever it turns out to be.
  if (isAbstractResource(type)) return;
  const members = await membersOf(cx, type);
  // Unknown members, or a type without any (a primitive's value): nothing to check.
  if (!members || members.size === 0) return;
  const name = identifierName(textOf(cx.state, node));
  const member = members.get(name);
  if (member?.unavailable) {
    diagnostics.push(error(node, member.unavailable));
    return;
  }
  if (member) return;
  diagnostics.push({
    from: node.from,
    to: node.to,
    // A FHIR type's elements come from a provider that may lag the server; a
    // structure described in the scope is exactly what the server evaluates.
    severity: type?.kind === "object" ? "error" : "warning",
    source: "FHIRPath",
    message: `'${name}' is not ${type?.kind === "object" ? "a member" : "an element"} of ${typeLabel(type)}.`,
  });
}

/** The text of a string literal, without its quotes and escapes. */
function stringValue(literal: string): string {
  return literal.slice(1, -1).replace(/\\(.)/g, "$1");
}

const ABSTRACT_RESOURCES = new Set(["Resource", "DomainResource"]);

/** Whether `type` is, or may be, a resource of any type. */
function isAbstractResource(type: Parameters<typeof membersOf>[1]): boolean {
  if (type?.kind === "fhir") return ABSTRACT_RESOURCES.has(type.name);
  if (type?.kind === "union") return type.types.some(isAbstractResource);
  return false;
}

function hasError(node: SyntaxNode): boolean {
  let found = false;
  node.cursor().iterate((child) => {
    if (child.type.isError) found = true;
    return !found;
  });
  return found;
}

function describeArity(min: number, max: number): string {
  const plural = (n: number) => (n === 1 ? "argument" : "arguments");
  if (max === Infinity) return `at least ${min} ${plural(min)}`;
  if (min === max) return `${min} ${plural(min)}`;
  return `${min} to ${max} arguments`;
}

function range(from: number, to: number, message: string): Diagnostic {
  return { from, to, severity: "error", source: "FHIRPath", message };
}

function error(node: SyntaxNode, message: string): Diagnostic {
  return range(node.from, node.to, message);
}

/** The diagnostics for every FHIRPath expression in `state`. */
export async function fhirpathDiagnostics(
  state: EditorState,
): Promise<Diagnostic[]> {
  const cx: InferContext = { state, scope: getScope(state) };
  const diagnostics: Diagnostic[] = [];
  for (const root of fhirpathRoots(state)) {
    diagnostics.push(...syntaxDiagnostics(state, root));
    diagnostics.push(...strictDiagnostics(state, root));
    diagnostics.push(...(await semanticDiagnostics(cx, root)));
  }
  return diagnostics.sort((a, b) => a.from - b.from);
}

/**
 * The FHIRPath linter. One instance, so that it runs once however many language
 * supports include it; it runs again when the scope changes.
 */
export const fhirpathLinter: Extension = linter(
  (view) => fhirpathDiagnostics(view.state),
  {
    delay: 300,
    needsRefresh: (update) =>
      update.startState.facet(fhirpathScope) !==
      update.state.facet(fhirpathScope),
  },
);
