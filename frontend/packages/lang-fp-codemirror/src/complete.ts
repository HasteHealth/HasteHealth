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
  CompletionSection,
  snippetCompletion,
} from "@codemirror/autocomplete";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { SyntaxNode } from "@lezer/common";

import { FHIRPathFunction, signature } from "./functions.js";
import { fhirpathLanguage } from "./language.js";
import {
  InferContext,
  comparedWith,
  enclosingCall,
  fhirpathRoot,
  focusAt,
  inArguments,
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
  membersLabel,
  stringLiteral,
  typeLabel,
  valuesLabel,
} from "./scope.js";

const IDENTIFIER = /^[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * The groups of a completion list, in the order they are shown: what the
 * expression can read first, what it can call after.
 */
export const COMPLETION_SECTIONS = {
  values: { name: "Values", rank: 0 },
  properties: { name: "Properties", rank: 1 },
  variables: { name: "Variables", rank: 2 },
  functions: { name: "Functions", rank: 3 },
  types: { name: "Types", rank: 4 },
  keywords: { name: "Keywords", rank: 5 },
} as const satisfies Record<string, CompletionSection>;

const SECTION = COMPLETION_SECTIONS;

/**
 * Ranks the items of a list that has an order of its own (a structure's members as
 * they are declared, the values a member takes) in that order, where the editor
 * would otherwise sort them by name.
 */
function inOrder(index: number): number {
  return Math.max(0, 90 - index);
}

/** The longest list of values shown beside a member's name. */
const VALUES_IN_DETAIL = 44;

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
  // The values it takes say more than `String` does.
  const values = valuesLabel(member.values, VALUES_IN_DETAIL);
  if (values) return values;
  const label = typeLabel(member.type);
  return member.many && label ? `${label}[]` : label;
}

/**
 * What the info panel says of a member: what it is, then every value it takes, or
 * the members it has.
 */
function memberInfo(member: FHIRPathMember): Completion["info"] {
  const values = valuesLabel(member.values) || membersLabel(member.type);
  if (!values) return member.documentation;
  return () => {
    const dom = document.createElement("div");
    if (member.documentation) {
      const text = document.createElement("div");
      text.textContent = member.documentation;
      dom.appendChild(text);
    }
    const list = document.createElement("code");
    list.className = "cm-fhirpath-values";
    list.textContent = values;
    dom.appendChild(list);
    return dom;
  };
}

/**
 * The members of `type`: those of a structure described in the scope in the order
 * it declares them, a FHIR type's elements by name.
 */
async function memberCompletions(
  cx: InferContext,
  type: FHIRPathType | undefined,
): Promise<Completion[]> {
  const members = await membersOf(cx, type);
  if (!members) return [];
  const declared = type?.kind === "object";
  return [...members]
    .filter(([, member]) => !member.unavailable)
    .map(([name, member], index) => ({
      label: memberLabel(name),
      type: "property",
      detail: memberDetail(member),
      info: memberInfo(member),
      section: SECTION.properties,
      boost: declared ? inOrder(index) : 0,
    }));
}

/**
 * The variables. `bare` is where an expression starts and no `%` is written yet:
 * they are then matched by their name alone, so that `req` finds `%request`.
 */
function variableCompletions(cx: InferContext, bare = false): Completion[] {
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
    .map(([name, member], index) => ({
      ...(bare
        ? {
            label: name,
            displayLabel: variableLabel(name),
            apply: variableLabel(name),
          }
        : { label: variableLabel(name) }),
      type: "variable",
      detail: memberDetail(member),
      info: memberInfo(member),
      section: SECTION.variables,
      // Declared variables first, as they are declared; the environment's after.
      boost: cx.scope.variables?.[name] ? Math.max(1, inOrder(index)) : -1,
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
    section: SECTION.functions,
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
      section: SECTION.types,
    })),
    ...data.map((name) => ({
      label: name,
      type: "type",
      detail: "type",
      section: SECTION.types,
    })),
  ];
  const system: Completion[] = SYSTEM_TYPES.map((name) => ({
    label: name,
    type: "type",
    detail: "System",
    section: SECTION.types,
  }));
  if (qualifier === "FHIR") return fhir;
  if (qualifier === "System") return system;
  // Unqualified, a name FHIR also has (`Quantity`) is FHIR's.
  const fhirNames = new Set(fhir.map((completion) => completion.label));
  return [
    ...fhir,
    ...system.filter((completion) => !fhirNames.has(completion.label)),
    { label: "FHIR", type: "namespace", boost: -1, section: SECTION.types },
    { label: "System", type: "namespace", boost: -1, section: SECTION.types },
  ];
}

/** Resource types that may start an expression at the top level. */
async function rootTypeCompletions(
  cx: InferContext,
  focus: FHIRPathType | undefined,
): Promise<Completion[]> {
  if (focus?.kind === "fhir") {
    return (await cx.scope.types?.resourceTypes?.())?.includes(focus.name)
      ? [
          {
            label: focus.name,
            type: "class",
            detail: "resource",
            section: SECTION.types,
          },
        ]
      : [];
  }
  if (focus !== undefined) return [];
  const types = (await cx.scope.types?.resourceTypes?.()) ?? [];
  return types.map((name) => ({
    label: name,
    type: "class",
    detail: "resource",
    section: SECTION.types,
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
  const values = (await comparedWith(cx, node))?.member.values;
  if (!values?.length) return null;
  return {
    from: node.from + 1,
    to: node.to - 1,
    options: values.map((value, index) => ({
      label: value,
      type: "constant",
      section: SECTION.values,
      boost: inOrder(index),
    })),
    validFor: /^[^'\\]*$/,
  };
}

/** What a value can follow: `=`, `in`, a `|` in a list of values, and its `(`. */
const BEFORE_A_VALUE = new Set(["EqualityOp", "in", "UnionOp", "("]);

/**
 * The values of what a string written at `at` would be compared with, each as the
 * string to write: `'read'` after `%request.type = `. The text is read as if an
 * empty string stood there.
 */
async function expectedValues(
  state: EditorState,
  from: number,
  at: number,
): Promise<Completion[]> {
  const text = state.sliceDoc(from, at);
  const filled = EditorState.create({
    doc: `${text}''`,
    extensions: [fhirpathLanguage, fhirpathScope.of(getScope(state))],
  });
  const tree = ensureSyntaxTree(filled, filled.doc.length, 50);
  if (!tree) return [];
  const string = tree.resolveInner(text.length + 1, -1);
  if (string.name !== "String" || string.from !== text.length) return [];
  const cx: InferContext = { state: filled, scope: getScope(filled) };
  const values = (await comparedWith(cx, string))?.member.values ?? [];
  return values.map((value, index) => ({
    label: value,
    displayLabel: stringLiteral(value),
    apply: stringLiteral(value),
    type: "constant",
    section: SECTION.values,
    boost: inOrder(index),
  }));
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

  // After `=` or `in`, the values of the other side, when it has any.
  const values =
    previous && BEFORE_A_VALUE.has(previous.name)
      ? await expectedValues(state, root.from, from)
      : [];

  if (
    !word &&
    !context.explicit &&
    previousChar !== "." &&
    values.length === 0
  ) {
    return null;
  }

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
    const receiverType =
      parent?.name === "MemberExpression" && receiver
        ? await typeOf(cx, receiver, await focusAt(cx, parent))
        : undefined;
    return {
      from,
      to,
      options: [
        ...(await memberCompletions(cx, receiverType)),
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
        section: SECTION.keywords,
      })),
      validFor: /^\w*$/,
    };
  }
  if (previous && EXPRESSION_ENDS.has(previous.name) && !word) return null;

  // Where an expression starts: the focus's elements, functions on it, variables.
  const focus = await focusAt(cx, here);
  const options: Completion[] = [
    ...values,
    ...(await memberCompletions(cx, focus)),
    ...variableCompletions(cx, true),
    ...functionCompletions(cx, hasParens),
    {
      label: "$this",
      type: "keyword",
      detail: typeLabel(focus),
      section: SECTION.keywords,
    },
    { label: "true", type: "constant", section: SECTION.keywords },
    { label: "false", type: "constant", section: SECTION.keywords },
  ];
  if (inArguments(here)) {
    options.push({
      label: "$index",
      type: "keyword",
      detail: "Integer",
      section: SECTION.keywords,
    });
  } else {
    options.push(...(await rootTypeCompletions(cx, focus)));
  }
  return { from, to, options, validFor: /^\w*$/ };
}
