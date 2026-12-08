/**
 * Static types over the syntax tree: what an expression yields and what the focus
 * is at a position. Completion, hover and linting share it.
 *
 * It is best effort. A type it cannot work out is `undefined`, which offers no
 * elements and flags none.
 */
import { EditorState } from "@codemirror/state";
import { SyntaxNode } from "@lezer/common";

import { FHIRPathFunction } from "./functions.js";
import {
  ANY,
  FHIRPathMember,
  FHIRPathType,
  FHIRTypeProvider,
  FHIR_ENVIRONMENT_VARIABLES,
  ResolvedFHIRPathScope,
  SYSTEM_TYPES,
  fhirType,
  isEnvironmentVariable,
  systemType,
  unionType,
} from "./scope.js";

/** What inference reads: the document and the scope. */
export interface InferContext {
  state: EditorState;
  scope: ResolvedFHIRPathScope;
}

const SKIPPED = new Set(["LineComment", "BlockComment"]);

/** The children of `node`, without comments. */
export function childrenOf(node: SyntaxNode): SyntaxNode[] {
  const children: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (!SKIPPED.has(child.name)) children.push(child);
  }
  return children;
}

/** The argument expressions of an `ArgList`. */
export function argumentsOf(argList: SyntaxNode): SyntaxNode[] {
  return childrenOf(argList).filter(
    (child) => child.type.isError || child.type.is("Expression"),
  );
}

/** The text of `node`. */
export function textOf(state: EditorState, node: SyntaxNode): string {
  return state.sliceDoc(node.from, node.to);
}

/** A name as written, `given` or `` `given` ``, without its backticks. */
export function identifierName(text: string): string {
  if (!text.startsWith("`")) return text;
  const inner =
    text.endsWith("`") && text.length > 1 ? text.slice(1, -1) : text.slice(1);
  return inner.replace(/\\(.)/g, "$1");
}

/** The name of `%name`, %`name` or %'name', without the `%` and quotes. */
export function variableName(text: string): string {
  const name = text.slice(1);
  if (name.startsWith("'")) {
    const inner =
      name.endsWith("'") && name.length > 1 ? name.slice(1, -1) : name.slice(1);
    return inner.replace(/\\(.)/g, "$1");
  }
  return identifierName(name);
}

/** The FHIRPath root that holds `node`, which may be inside an x-fhir-query. */
export function fhirpathRoot(node: SyntaxNode | null): SyntaxNode | null {
  for (let current = node; current; current = current.parent) {
    if (current.name === "FHIRPath") return current;
  }
  return null;
}

/** The variable `%name`, from the scope or the environment. */
export function lookupVariable(
  scope: ResolvedFHIRPathScope,
  name: string,
): FHIRPathMember | undefined {
  const declared = scope.variables?.[name];
  if (declared) return declared;
  if (scope.environment && isEnvironmentVariable(name)) {
    return FHIR_ENVIRONMENT_VARIABLES[name] ?? { type: systemType("String") };
  }
  return undefined;
}

/**
 * A type as `is`, `as` and `ofType()` name it: `FHIR.Patient` is `Patient`,
 * `String` the system type, `string` the FHIR primitive.
 */
export function resolveTypeName(text: string): FHIRPathType {
  const name = text.replace(/\s+/g, "");
  if (name.startsWith("System.")) return { kind: "fhir", name };
  if (name.startsWith("FHIR.")) return fhirType(name.slice(5));
  // A FHIR type of the same name comes first, so `Quantity` is FHIR's.
  if (
    name !== "Quantity" &&
    (SYSTEM_TYPES as readonly string[]).includes(name)
  ) {
    return { kind: "fhir", name: `System.${name}` };
  }
  return fhirType(name);
}

const elementCache = new WeakMap<
  FHIRTypeProvider,
  Map<string, Promise<ReadonlyMap<string, FHIRPathMember> | undefined>>
>();

/** The elements of the FHIR type `name` as members, cached per provider. */
function fhirMembers(
  provider: FHIRTypeProvider,
  name: string,
): Promise<ReadonlyMap<string, FHIRPathMember> | undefined> {
  let cache = elementCache.get(provider);
  if (!cache) {
    cache = new Map();
    elementCache.set(provider, cache);
  }
  let members = cache.get(name);
  if (!members) {
    members = Promise.resolve(provider.elements(name))
      .then((elements) => {
        if (!elements) return undefined;
        return new Map(
          elements.map((element): [string, FHIRPathMember] => [
            element.name,
            {
              type: unionType(
                element.types.map((type) =>
                  type === "Reference" && element.targets?.length
                    ? fhirType(type, element.targets)
                    : fhirType(type),
                ),
              ),
              many: element.many,
              documentation: element.documentation,
            },
          ]),
        );
      })
      .catch(() => undefined);
    cache.set(name, members);
  }
  return members;
}

/**
 * The members of `type`: an object's members, or a FHIR type's elements.
 * `undefined` when they are not known, an empty map when there are none.
 */
export async function membersOf(
  cx: InferContext,
  type: FHIRPathType | undefined,
): Promise<ReadonlyMap<string, FHIRPathMember> | undefined> {
  if (!type) return undefined;
  switch (type.kind) {
    case "any":
      return undefined;
    case "object":
      return new Map(Object.entries(type.members));
    case "fhir": {
      if (type.name.startsWith("System.")) return new Map();
      const provider = cx.scope.types;
      return provider ? fhirMembers(provider, type.name) : undefined;
    }
    case "union": {
      const all = await Promise.all(type.types.map((t) => membersOf(cx, t)));
      const known = all.filter(
        (members): members is ReadonlyMap<string, FHIRPathMember> =>
          members !== undefined,
      );
      if (known.length < all.length) return undefined;
      const merged = new Map<string, FHIRPathMember>();
      for (const members of known) {
        for (const [name, member] of members) {
          const existing = merged.get(name);
          merged.set(
            name,
            existing
              ? {
                  ...existing,
                  many: existing.many || member.many,
                  type:
                    existing.type && member.type
                      ? unionType([existing.type, member.type])
                      : undefined,
                }
              : member,
          );
        }
      }
      return merged;
    }
  }
}

/** Whether `type` is a resource type, as far as the provider says. */
async function isResourceType(
  cx: InferContext,
  name: string,
): Promise<boolean> {
  const types = await cx.scope.types?.resourceTypes?.();
  return Boolean(types?.includes(name));
}

/**
 * The type of what the function call `call` yields when evaluated on `input`.
 * Its arguments see `input` as their focus.
 */
async function callType(
  cx: InferContext,
  call: SyntaxNode,
  input: FHIRPathType | undefined,
): Promise<FHIRPathType | undefined> {
  const [nameNode, argList] = childrenOf(call);
  if (!nameNode) return undefined;
  const fn = cx.scope.functionsByName.get(
    identifierName(textOf(cx.state, nameNode)),
  );
  if (!fn) return undefined;
  const args = argList ? argumentsOf(argList) : [];
  return returnType(cx, fn, input, args);
}

async function returnType(
  cx: InferContext,
  fn: FHIRPathFunction,
  input: FHIRPathType | undefined,
  args: SyntaxNode[],
): Promise<FHIRPathType | undefined> {
  const returns = fn.returns;
  if ("input" in returns) return input;
  if ("type" in returns) {
    if (returns.type === "any") return ANY;
    return resolveTypeName(returns.type);
  }
  if ("typeArgument" in returns) {
    const argument = args[0];
    return argument && !argument.type.isError
      ? resolveTypeName(textOf(cx.state, argument))
      : undefined;
  }
  if ("resolve" in returns) {
    const targets = referenceTargets(input);
    // `Reference(Any)` names Resource: what it resolves to is not known.
    return targets.length > 0 &&
      !targets.some((t) => t === "Resource" || t === "DomainResource")
      ? unionType(targets.map((t) => fhirType(t)))
      : ANY;
  }
  const first = args[returns.argument];
  const firstType = first ? await typeOf(cx, first, input) : undefined;
  if (returns.or === undefined) return firstType;
  const second = args[returns.or];
  if (!second) return firstType;
  const secondType = await typeOf(cx, second, input);
  return firstType && secondType
    ? unionType([firstType, secondType])
    : undefined;
}

/** The resource types the references of `type` point to. */
function referenceTargets(type: FHIRPathType | undefined): string[] {
  if (!type) return [];
  if (type.kind === "fhir") return [...(type.targets ?? [])];
  if (type.kind === "union") return type.types.flatMap(referenceTargets);
  return [];
}

const BOOLEAN_OPERATORS = new Set([
  "and",
  "or",
  "xor",
  "implies",
  "in",
  "contains",
  "EqualityOp",
  "CompareOp",
]);

/**
 * The type of the expression `node`, evaluated against `focus`. `undefined` when it
 * cannot be told.
 */
export async function typeOf(
  cx: InferContext,
  node: SyntaxNode,
  focus: FHIRPathType | undefined,
): Promise<FHIRPathType | undefined> {
  switch (node.name) {
    case "String":
      return systemType("String");
    case "Number":
      return systemType(
        textOf(cx.state, node).includes(".") ? "Decimal" : "Integer",
      );
    case "Quantity":
      return systemType("Quantity");
    case "Boolean":
      return systemType("Boolean");
    case "DateTime": {
      const text = textOf(cx.state, node);
      if (text.startsWith("@T")) return systemType("Time");
      return systemType(text.includes("T") ? "DateTime" : "Date");
    }
    case "Null":
      return undefined;
    case "Identifier": {
      const name = identifierName(textOf(cx.state, node));
      const member = (await membersOf(cx, focus))?.get(name);
      if (member) return member.type;
      // `Patient` in `Patient.name` names the focus's type.
      if (focus?.kind === "fhir" && focus.name === name) return focus;
      if (
        (focus === undefined || focus.kind === "any") &&
        (await isResourceType(cx, name))
      ) {
        return fhirType(name);
      }
      return undefined;
    }
    case "FunctionCall":
      return callType(cx, node, focus);
    case "MemberExpression": {
      const [receiver, , member] = childrenOf(node);
      if (!receiver || !member) return undefined;
      const receiverType = await typeOf(cx, receiver, focus);
      switch (member.name) {
        case "PropertyName": {
          const name = identifierName(textOf(cx.state, member));
          return (await membersOf(cx, receiverType))?.get(name)?.type;
        }
        case "FunctionCall":
          return callType(cx, member, receiverType);
        case "SpecialVariable":
          return receiverType;
        default:
          return undefined;
      }
    }
    case "ExternalConstant":
      return lookupVariable(cx.scope, variableName(textOf(cx.state, node)))
        ?.type;
    case "SpecialVariable": {
      const text = textOf(cx.state, node);
      if (text === "$this") return focus;
      if (text === "$index") return systemType("Integer");
      return undefined;
    }
    case "ParenthesizedExpression": {
      const inner = childrenOf(node).find((child) =>
        child.type.is("Expression"),
      );
      return inner ? typeOf(cx, inner, focus) : undefined;
    }
    case "IndexExpression":
    case "UnaryExpression": {
      const operand = childrenOf(node).find((child) =>
        child.type.is("Expression"),
      );
      return operand ? typeOf(cx, operand, focus) : undefined;
    }
    case "BinaryExpression": {
      const [left, operator, right] = childrenOf(node);
      if (!left || !operator) return undefined;
      if (BOOLEAN_OPERATORS.has(operator.name)) return systemType("Boolean");
      if (operator.name === "UnionOp") {
        const leftType = await typeOf(cx, left, focus);
        const rightType = right ? await typeOf(cx, right, focus) : undefined;
        return leftType && rightType
          ? unionType([leftType, rightType])
          : undefined;
      }
      if (textOf(cx.state, operator) === "&") return systemType("String");
      return typeOf(cx, left, focus);
    }
    case "TypeExpression": {
      const [, operator, specifier] = childrenOf(node);
      if (operator?.name === "is") return systemType("Boolean");
      return specifier?.name === "TypeSpecifier"
        ? resolveTypeName(textOf(cx.state, specifier))
        : undefined;
    }
    default:
      return undefined;
  }
}

/**
 * The member or variable the expression `node` reads by name, if it is one:
 * `%request.type`, `%principal`, `name`.
 */
export async function memberAt(
  cx: InferContext,
  node: SyntaxNode,
  focus: FHIRPathType | undefined,
): Promise<FHIRPathMember | undefined> {
  switch (node.name) {
    case "ExternalConstant":
      return lookupVariable(cx.scope, variableName(textOf(cx.state, node)));
    case "Identifier":
      return (await membersOf(cx, focus))?.get(
        identifierName(textOf(cx.state, node)),
      );
    case "MemberExpression": {
      const [receiver, , member] = childrenOf(node);
      if (!receiver || member?.name !== "PropertyName") return undefined;
      const receiverType = await typeOf(cx, receiver, focus);
      return (await membersOf(cx, receiverType))?.get(
        identifierName(textOf(cx.state, member)),
      );
    }
    case "ParenthesizedExpression": {
      const inner = childrenOf(node).find((child) =>
        child.type.is("Expression"),
      );
      return inner ? memberAt(cx, inner, focus) : undefined;
    }
    default:
      return undefined;
  }
}

/**
 * What the literal `node` is compared with, when that is read by name: `%request.type`
 * for the string in `%request.type = 'read'`, and for each one in
 * `%request.type in ('read' | 'search')`.
 */
export async function comparedWith(
  cx: InferContext,
  node: SyntaxNode,
): Promise<
  { member: FHIRPathMember; other: SyntaxNode; operator: string } | undefined
> {
  let operand = node;
  let parent = operand.parent;
  // A list of literals, `'read' | 'search'`, and the parentheses around it.
  while (
    parent &&
    (parent.name === "ParenthesizedExpression" ||
      (parent.name === "BinaryExpression" &&
        childrenOf(parent)[1]?.name === "UnionOp"))
  ) {
    operand = parent;
    parent = parent.parent;
  }
  if (parent?.name !== "BinaryExpression") return undefined;
  const [left, operator, right] = childrenOf(parent);
  if (!left || !operator || !right) return undefined;
  const onRight = right.from === operand.from && right.to === operand.to;
  let other: SyntaxNode | undefined;
  if (operator.name === "EqualityOp") {
    // A list is equal to a single value only when it holds just that one.
    if (operand === node) other = onRight ? left : right;
  } else if (operator.name === "in") {
    if (onRight) other = left;
  } else if (operator.name === "contains") {
    if (!onRight) other = right;
  }
  if (!other) return undefined;
  const member = await memberAt(cx, other, await focusAt(cx, parent));
  return member && { member, other, operator: textOf(cx.state, operator) };
}

/**
 * The input of the function call `call`: its receiver's type, or the focus when it
 * is called on the focus (`exists()` at the top level).
 */
export async function inputOf(
  cx: InferContext,
  call: SyntaxNode,
): Promise<FHIRPathType | undefined> {
  const outer = await focusAt(cx, call);
  const parent = call.parent;
  if (parent?.name === "MemberExpression" && call.from > parent.from) {
    const receiver = parent.firstChild;
    return receiver ? typeOf(cx, receiver, outer) : undefined;
  }
  return outer;
}

/**
 * The focus at `node`: inside a function's arguments, the function's input (each of
 * its items, for `where` and `select`); elsewhere, the scope's focus.
 */
export async function focusAt(
  cx: InferContext,
  node: SyntaxNode,
): Promise<FHIRPathType | undefined> {
  // From the node itself: in the space inside `where( )` it is the ArgList.
  for (
    let current: SyntaxNode | null = node;
    current;
    current = current.parent
  ) {
    if (current.name === "FHIRPath") break;
    if (current.name === "ArgList" && current.parent?.name === "FunctionCall") {
      return inputOf(cx, current.parent);
    }
  }
  return cx.scope.focus;
}

/** Whether `node` is inside the arguments of a function call. */
export function inArguments(node: SyntaxNode): boolean {
  for (
    let current: SyntaxNode | null = node;
    current;
    current = current.parent
  ) {
    if (current.name === "FHIRPath") return false;
    if (current.name === "ArgList") return true;
  }
  return false;
}

/** The function the `ArgList` around `node` belongs to, and which argument it is in. */
export function enclosingCall(
  cx: InferContext,
  node: SyntaxNode,
  pos: number,
):
  | { fn: FHIRPathFunction | undefined; call: SyntaxNode; index: number }
  | undefined {
  for (
    let current: SyntaxNode | null = node;
    current;
    current = current.parent
  ) {
    if (current.name === "FHIRPath") return undefined;
    if (current.name === "ArgList" && current.parent?.name === "FunctionCall") {
      const call = current.parent;
      const nameNode = call.firstChild;
      const fn = nameNode
        ? cx.scope.functionsByName.get(
            identifierName(textOf(cx.state, nameNode)),
          )
        : undefined;
      let index = 0;
      for (let child = current.firstChild; child; child = child.nextSibling) {
        if (child.name === "," && child.to <= pos) index++;
      }
      return { fn, call, index };
    }
  }
  return undefined;
}
