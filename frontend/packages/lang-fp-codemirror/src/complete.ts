/**
 * Completion for FHIRPath, from the scope in the state (see `fhirpathScope`):
 * elements of the type before a `.`, of the focus elsewhere, functions,
 * `%variables`, `$this` and `$index`, type names after `is`, `as` and in
 * `ofType()`, and the word operators after a complete expression.
 */
import {
  Completion,
  CompletionContext,
  CompletionResult,
  snippetCompletion,
} from "@codemirror/autocomplete";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { SyntaxNode } from "@lezer/common";

import { FHIRPathFunction, signature } from "./functions.js";
import { fhirpathLanguage } from "./language.js";
import {
  InferContext,
  childrenOf,
  enclosingCall,
  fhirpathRoot,
  focusAt,
  inArguments,
  memberAt,
  membersOf,
  typeOf,
} from "./infer.js";
import {
  FHIRPathMember,
  FHIRPathType,
  FHIR_ENVIRONMENT_VARIABLES,
  SYSTEM_TYPES,
  fhirpathScope,
  getScope,
  typeLabel,
} from "./scope.js";

const IDENTIFIER = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** Names that are always operators where an operator can stand. */
const OPERATOR_KEYWORDS: readonly { label: string; info: string }[] = [
  { label: "and", info: "True when both sides are true." },
  { label: "or", info: "True when either side is true." },
  { label: "xor", info: "True when exactly one side is true." },
  {
    label: "implies",
    info: "True unless the left side is true and the right false.",
  },
  { label: "is", info: "True when the left side is of the type on the right." },
  { label: "as", info: "The left side when it is of the type on the right." },
  { label: "in", info: "True when the left side's item is in the right side." },
  {
    label: "contains",
    info: "True when the right side's item is in the left side.",
  },
  { label: "div", info: "Integer division." },
  { label: "mod", info: "The remainder of integer division." },
];

/** Nodes after which an expression is complete, so an operator can follow. */
const EXPRESSION_ENDS = new Set([
  "Identifier",
  "PropertyName",
  "String",
  "Number",
  "Boolean",
  "DateTime",
  "CalendarUnit",
  "ExternalConstant",
  "SpecialVariable",
  "TypeSpecifier",
  ")",
  "]",
  "}",
]);

/** The `%name` a variable is written as. */
function variableLabel(name: string): string {
  return IDENTIFIER.test(name) ? `%${name}` : `%\`${name}\``;
}

/** An element or member name as written, backticked when it is not plain. */
function memberLabel(name: string): string {
  return IDENTIFIER.test(name) ? name : `\`${name}\``;
}

function memberDetail(member: FHIRPathMember): string {
  if (member.detail) return member.detail;
  const label = typeLabel(member.type);
  return member.many && label ? `${label}[]` : label;
}

function memberCompletions(
  members: ReadonlyMap<string, FHIRPathMember> | undefined,
): Completion[] {
  if (!members) return [];
  return [...members]
    .filter(([, member]) => !member.unavailable)
    .map(([name, member]) => ({
      label: memberLabel(name),
      type: "property",
      detail: memberDetail(member),
      info: member.documentation,
      boost: 2,
    }));
}

function variableCompletions(cx: InferContext): Completion[] {
  const variables: [string, FHIRPathMember][] = [
    ...Object.entries(cx.scope.variables ?? {}),
    ...(cx.scope.environment
      ? Object.entries(FHIR_ENVIRONMENT_VARIABLES).filter(
          ([name]) => !cx.scope.variables?.[name],
        )
      : []),
  ];
  return variables
    .filter(([, member]) => !member.unavailable)
    .map(([name, member]) => ({
      label: variableLabel(name),
      type: "variable",
      detail: memberDetail(member),
      info: member.documentation,
      // Declared variables first, the environment's after.
      boost: cx.scope.variables?.[name] ? 1 : -1,
    }));
}

/**
 * A function, inserted with its parentheses and the cursor in them, unless the
 * text already has them.
 */
function functionCompletion(
  fn: FHIRPathFunction,
  hasParens: boolean,
): Completion {
  const base: Completion = {
    label: fn.name,
    type: "function",
    detail: signature(fn).slice(fn.name.length),
    info: fn.documentation,
  };
  if (hasParens) return base;
  const required = fn.parameters.filter((parameter) => !parameter.optional);
  if (fn.parameters.length === 0) return { ...base, apply: `${fn.name}()` };
  const fields =
    required.length > 0
      ? required.map((parameter) => `\${${parameter.name}}`).join(", ")
      : "${}";
  return snippetCompletion(`${fn.name}(${fields})`, base);
}

function functionCompletions(
  cx: InferContext,
  hasParens: boolean,
): Completion[] {
  return cx.scope.functions.map((fn) => functionCompletion(fn, hasParens));
}

async function typeNameCompletions(
  cx: InferContext,
  qualifier: string | undefined,
): Promise<Completion[]> {
  const provider = cx.scope.types;
  const [resources, data] = await Promise.all([
    Promise.resolve(provider?.resourceTypes?.() ?? []),
    Promise.resolve(provider?.dataTypes?.() ?? []),
  ]);
  const fhir: Completion[] = [
    ...resources.map((name) => ({
      label: name,
      type: "class",
      detail: "resource",
    })),
    ...data.map((name) => ({ label: name, type: "type", detail: "type" })),
  ];
  const system: Completion[] = SYSTEM_TYPES.map((name) => ({
    label: name,
    type: "type",
    detail: "System",
  }));
  if (qualifier === "FHIR") return fhir;
  if (qualifier === "System") return system;
  // Unqualified, a name FHIR also has (`Quantity`) is FHIR's.
  const fhirNames = new Set(fhir.map((completion) => completion.label));
  return [
    ...fhir,
    ...system.filter((completion) => !fhirNames.has(completion.label)),
    { label: "FHIR", type: "namespace", boost: -1 },
    { label: "System", type: "namespace", boost: -1 },
  ];
}

/** Resource types that may start an expression at the top level. */
async function rootTypeCompletions(
  cx: InferContext,
  focus: FHIRPathType | undefined,
): Promise<Completion[]> {
  if (focus?.kind === "fhir") {
    return (await cx.scope.types?.resourceTypes?.())?.includes(focus.name)
      ? [{ label: focus.name, type: "class", detail: "resource", boost: 1 }]
      : [];
  }
  if (focus !== undefined) return [];
  const types = (await cx.scope.types?.resourceTypes?.()) ?? [];
  return types.map((name) => ({
    label: name,
    type: "class",
    detail: "resource",
    boost: -1,
  }));
}

/**
 * The values of what a string is compared with, as `'read'` in
 * `%request.type = 'read'`, when the cursor is inside that string.
 */
async function comparedValues(
  cx: InferContext,
  node: SyntaxNode,
  pos: number,
): Promise<CompletionResult | null> {
  if (node.name !== "String" || pos <= node.from || pos >= node.to) return null;
  const comparison = node.parent;
  if (comparison?.name !== "BinaryExpression") return null;
  const [left, operator, right] = childrenOf(comparison);
  if (operator?.name !== "EqualityOp" || !left || !right) return null;
  const other = right.from === node.from ? left : right;
  const member = await memberAt(cx, other, await focusAt(cx, comparison));
  if (!member?.values?.length) return null;
  return {
    from: node.from + 1,
    to: node.to - 1,
    options: member.values.map((value) => ({ label: value, type: "constant" })),
    validFor: /^[^'\\]*$/,
  };
}

/**
 * {@link comparedValues} in a string not closed yet, `%request.type = 're`: read as
 * if it were closed there.
 */
async function unclosedComparedValues(
  state: EditorState,
  from: number,
  pos: number,
): Promise<CompletionResult | null> {
  const text = state.sliceDoc(from, pos);
  const quote = text.lastIndexOf("'");
  if (quote === -1) return null;
  const closed = EditorState.create({
    doc: `${text}'`,
    extensions: [fhirpathLanguage, fhirpathScope.of(getScope(state))],
  });
  const tree = ensureSyntaxTree(closed, closed.doc.length, 50);
  if (!tree) return null;
  const string = tree.resolveInner(text.length, -1);
  const cx: InferContext = { state: closed, scope: getScope(closed) };
  const result = await comparedValues(cx, string, text.length);
  return result && { ...result, from: from + result.from, to: pos };
}

/** Whether `pos` is inside a string, a comment or a delimited name. */
function inLiteral(node: SyntaxNode, pos: number): boolean {
  switch (node.name) {
    case "String":
    case "DelimitedIdentifier":
      return pos > node.from && (pos < node.to || node.to - node.from === 1);
    case "LineComment":
    case "BlockComment":
      return pos > node.from;
    default:
      return false;
  }
}

/**
 * What the text before the cursor, from the expression's start, leaves open: a
 * string or delimited name, or a comment.
 */
function openLiteral(text: string): "string" | "comment" | undefined {
  let quote: string | undefined;
  for (let index = 0; index < text.length; index++) {
    const char = text[index];
    if (quote) {
      if (char === "\\") index++;
      else if (char === quote) quote = undefined;
    } else if (char === "'" || char === "`") {
      quote = char;
    } else if (char === "/" && text[index + 1] === "/") {
      const end = text.indexOf("\n", index);
      if (end === -1) return "comment";
      index = end;
    } else if (char === "/" && text[index + 1] === "*") {
      const end = text.indexOf("*/", index + 2);
      if (end === -1) return "comment";
      index = end + 1;
    }
  }
  return quote ? "string" : undefined;
}

/**
 * The FHIRPath completion source. Registered as language data by `fhirpath()`, so
 * it also completes the `{{ }}` in an x-fhir-query.
 */
export async function fhirpathCompletionSource(
  context: CompletionContext,
): Promise<CompletionResult | null> {
  const { state, pos } = context;
  const tree = syntaxTree(state);
  const here = tree.resolveInner(pos, -1);
  const root = fhirpathRoot(here);
  if (!root) return null;
  const cx: InferContext = { state, scope: getScope(state) };
  if (inLiteral(here, pos)) return comparedValues(cx, here, pos);
  const open = openLiteral(state.sliceDoc(root.from, pos));
  if (open === "comment") return null;
  if (open === "string") return unclosedComparedValues(state, root.from, pos);

  // `%name`.
  const variable = context.matchBefore(
    /%(?:[A-Za-z_][A-Za-z0-9_]*|`[^`]*|'[^']*)?$/,
  );
  if (variable && variable.from >= root.from) {
    return {
      from: variable.from,
      options: variableCompletions(cx),
      validFor: /^%[A-Za-z0-9_]*$/,
    };
  }

  // `$this`, `$index`.
  const special = context.matchBefore(/\$[A-Za-z]*$/);
  if (special && special.from >= root.from) {
    const options: Completion[] = [
      {
        label: "$this",
        type: "keyword",
        detail: typeLabel(await focusAt(cx, here)),
      },
    ];
    if (inArguments(here)) {
      options.push({ label: "$index", type: "keyword", detail: "Integer" });
    }
    return { from: special.from, options, validFor: /^\$[A-Za-z]*$/ };
  }

  const word = context.matchBefore(/[A-Za-z_][A-Za-z0-9_]*$/);
  const from = word && word.from >= root.from ? word.from : pos;
  // A function name being edited may already have its parentheses: then the whole
  // name is replaced and the parentheses kept.
  const rest = state.sliceDoc(pos, Math.min(state.doc.length, pos + 200));
  const hasParens = /^[A-Za-z0-9_]*\s*\(/.test(rest);
  const to = hasParens
    ? pos + (/^[A-Za-z0-9_]*/.exec(rest)?.[0].length ?? 0)
    : pos;

  // What stands before the word, whitespace skipped: the node holding the last
  // character there (a zero-width error node may also end at that point).
  let before = from;
  while (before > root.from && /\s/.test(state.sliceDoc(before - 1, before)))
    before--;
  const previous = before > root.from ? tree.resolveInner(before - 1, 1) : null;
  const previousChar = state.sliceDoc(before - 1, before);

  if (!word && !context.explicit && previousChar !== ".") return null;

  const call = enclosingCall(cx, here, pos);
  const inTypeArgument =
    call?.fn?.parameters[call.index]?.typeSpecifier === true;

  // After a `.`: the receiver's members and functions, or a qualified type name.
  if (previousChar === "." && previous?.name === ".") {
    const parent = previous.parent;
    const receiver = parent?.firstChild;
    // What comes before the dot: `FHIR` in `is FHIR.` or `ofType(FHIR.`.
    const receiverText = parent
      ? state.sliceDoc(parent.from, previous.from).trim()
      : "";
    if (
      parent?.name === "TypeSpecifier" ||
      (inTypeArgument && (receiverText === "FHIR" || receiverText === "System"))
    ) {
      return {
        from,
        to,
        options: await typeNameCompletions(cx, receiverText),
        validFor: /^\w*$/,
      };
    }
    let members: ReadonlyMap<string, FHIRPathMember> | undefined;
    if (parent?.name === "MemberExpression" && receiver) {
      const receiverType = await typeOf(
        cx,
        receiver,
        await focusAt(cx, parent),
      );
      members = await membersOf(cx, receiverType);
    }
    return {
      from,
      to,
      options: [
        ...memberCompletions(members),
        ...functionCompletions(cx, hasParens),
      ],
      validFor: /^\w*$/,
    };
  }
  if (previousChar === ".") return null;

  // After `is` or `as`, or in `ofType(`: a type name.
  if (
    (inTypeArgument && (previous?.name === "(" || previous?.name === ",")) ||
    previous?.name === "is" ||
    previous?.name === "as"
  ) {
    return {
      from,
      to,
      options: await typeNameCompletions(cx, undefined),
      validFor: /^\w*$/,
    };
  }

  // After a complete expression: an operator.
  if (previous && EXPRESSION_ENDS.has(previous.name) && before < from) {
    return {
      from,
      to,
      options: OPERATOR_KEYWORDS.map((keyword) => ({
        label: keyword.label,
        type: "keyword",
        info: keyword.info,
      })),
      validFor: /^\w*$/,
    };
  }
  if (previous && EXPRESSION_ENDS.has(previous.name) && !word) return null;

  // Where an expression starts: the focus's elements, functions on it, variables.
  const focus = await focusAt(cx, here);
  const options: Completion[] = [
    ...memberCompletions(await membersOf(cx, focus)),
    ...variableCompletions(cx),
    ...functionCompletions(cx, hasParens),
    { label: "$this", type: "keyword", detail: typeLabel(focus), boost: -1 },
    { label: "true", type: "constant", boost: -2 },
    { label: "false", type: "constant", boost: -2 },
  ];
  if (inArguments(here)) {
    options.push({
      label: "$index",
      type: "keyword",
      detail: "Integer",
      boost: -1,
    });
  } else {
    options.push(...(await rootTypeCompletions(cx, focus)));
  }
  return { from, to, options, validFor: /^\w*$/ };
}
