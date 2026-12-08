/**
 * The FHIRPath functions the Haste Health server evaluates, for completion, hover
 * and checking. A scope can replace the list (see `FHIRPathScope.functions`).
 */

/** One parameter of a {@link FHIRPathFunction}. */
export interface FHIRPathParameter {
  name: string;
  /** May be left out. Every parameter after an optional one is optional too. */
  optional?: boolean;
  /** Takes a type name, as `ofType(Quantity)`, rather than an expression. */
  typeSpecifier?: boolean;
  /** Can be given any number of times (`sort`). */
  variadic?: boolean;
}

/**
 * What a function returns: the type of its input, of one of its arguments, of the
 * type its argument names, or a fixed type (the name of a FHIRPath system type, as
 * `Boolean`, or `any`).
 */
export type FHIRPathReturn =
  | { input: true }
  | { argument: number; or?: number }
  | { typeArgument: true }
  | { resolve: true }
  | { type: string };

export interface FHIRPathFunction {
  name: string;
  parameters: readonly FHIRPathParameter[];
  returns: FHIRPathReturn;
  /** Markdown-free, one or two sentences. */
  documentation: string;
  /** Section of the specification it is in, for grouping. */
  category: string;
}

const input = { input: true } as const;
const typeArgument = { typeArgument: true } as const;
const boolean = { type: "Boolean" } as const;
const integer = { type: "Integer" } as const;
const decimal = { type: "Decimal" } as const;
const string = { type: "String" } as const;
const any = { type: "any" } as const;

function p(
  name: string,
  options: Omit<FHIRPathParameter, "name"> = {},
): FHIRPathParameter {
  return { name, ...options };
}

function fn(
  category: string,
  name: string,
  parameters: readonly FHIRPathParameter[],
  returns: FHIRPathReturn,
  documentation: string,
): FHIRPathFunction {
  return { name, parameters, returns, documentation, category };
}

const opt = { optional: true } as const;

/** The functions the Haste Health FHIRPath engine implements. */
export const FHIRPATH_FUNCTIONS: readonly FHIRPathFunction[] = [
  // Existence
  fn("existence", "empty", [], boolean, "True when the input is empty."),
  fn(
    "existence",
    "exists",
    [p("criteria", opt)],
    boolean,
    "True when the input has any item, or any item for which criteria is true.",
  ),
  fn(
    "existence",
    "all",
    [p("criteria")],
    boolean,
    "True when criteria is true for every item of the input, or the input is empty.",
  ),
  fn("existence", "allTrue", [], boolean, "True when every item is true."),
  fn("existence", "anyTrue", [], boolean, "True when any item is true."),
  fn("existence", "allFalse", [], boolean, "True when every item is false."),
  fn("existence", "anyFalse", [], boolean, "True when any item is false."),
  fn(
    "existence",
    "subsetOf",
    [p("other")],
    boolean,
    "True when every item of the input is in other.",
  ),
  fn(
    "existence",
    "supersetOf",
    [p("other")],
    boolean,
    "True when every item of other is in the input.",
  ),
  fn("existence", "count", [], integer, "The number of items in the input."),
  fn("existence", "distinct", [], input, "The input without duplicate items."),
  fn(
    "existence",
    "isDistinct",
    [],
    boolean,
    "True when the input has no duplicate items.",
  ),

  // Filtering and projection
  fn(
    "filtering",
    "where",
    [p("criteria")],
    input,
    "The items of the input for which criteria is true. Inside it, $this is each item and $index its position.",
  ),
  fn(
    "filtering",
    "select",
    [p("projection")],
    { argument: 0 },
    "projection evaluated for each item of the input, the results flattened into one collection.",
  ),
  fn(
    "filtering",
    "repeat",
    [p("projection")],
    { argument: 0 },
    "projection applied to the input, then to its results, until no new items appear.",
  ),
  fn(
    "filtering",
    "ofType",
    [p("type", { typeSpecifier: true })],
    typeArgument,
    "The items of the input of the given type, or a type derived from it.",
  ),

  // Subsetting
  fn(
    "subsetting",
    "single",
    [],
    input,
    "The input's only item. An error when it has more than one.",
  ),
  fn("subsetting", "first", [], input, "The input's first item."),
  fn("subsetting", "last", [], input, "The input's last item."),
  fn("subsetting", "tail", [], input, "Every item of the input but the first."),
  fn(
    "subsetting",
    "skip",
    [p("num")],
    input,
    "The input without its first num items.",
  ),
  fn("subsetting", "take", [p("num")], input, "The input's first num items."),
  fn(
    "subsetting",
    "intersect",
    [p("other")],
    input,
    "The items that are both in the input and in other, without duplicates.",
  ),
  fn(
    "subsetting",
    "exclude",
    [p("other")],
    input,
    "The items of the input that are not in other, order and duplicates kept.",
  ),

  // Combining
  fn(
    "combining",
    "union",
    [p("other")],
    input,
    "The items of the input and of other, without duplicates. The same as the | operator.",
  ),
  fn(
    "combining",
    "combine",
    [p("other")],
    input,
    "The items of the input and of other, duplicates kept.",
  ),

  // Conversion
  fn(
    "conversion",
    "iif",
    [p("criterion"), p("true-result"), p("otherwise-result", opt)],
    { argument: 1, or: 2 },
    "true-result when criterion is true, otherwise otherwise-result (or empty).",
  ),
  fn("conversion", "toBoolean", [], boolean, "The input as a Boolean."),
  fn(
    "conversion",
    "convertsToBoolean",
    [],
    boolean,
    "True when the input can be converted to a Boolean.",
  ),
  fn("conversion", "toInteger", [], integer, "The input as an Integer."),
  fn(
    "conversion",
    "convertsToInteger",
    [],
    boolean,
    "True when the input can be converted to an Integer.",
  ),
  fn("conversion", "toDecimal", [], decimal, "The input as a Decimal."),
  fn(
    "conversion",
    "convertsToDecimal",
    [],
    boolean,
    "True when the input can be converted to a Decimal.",
  ),
  fn("conversion", "toString", [], string, "The input as a String."),
  fn(
    "conversion",
    "convertsToString",
    [],
    boolean,
    "True when the input can be converted to a String.",
  ),
  fn("conversion", "toDate", [], { type: "Date" }, "The input as a Date."),
  fn(
    "conversion",
    "convertsToDate",
    [],
    boolean,
    "True when the input can be converted to a Date.",
  ),
  fn(
    "conversion",
    "toDateTime",
    [],
    { type: "DateTime" },
    "The input as a DateTime.",
  ),
  fn(
    "conversion",
    "convertsToDateTime",
    [],
    boolean,
    "True when the input can be converted to a DateTime.",
  ),
  fn("conversion", "toTime", [], { type: "Time" }, "The input as a Time."),
  fn(
    "conversion",
    "convertsToTime",
    [],
    boolean,
    "True when the input can be converted to a Time.",
  ),
  fn(
    "conversion",
    "toQuantity",
    [p("unit", opt)],
    { type: "Quantity" },
    "The input as a Quantity, converted to unit when one is given.",
  ),
  fn(
    "conversion",
    "convertsToQuantity",
    [p("unit", opt)],
    boolean,
    "True when the input can be converted to a Quantity (in unit, when given).",
  ),

  // Strings
  fn(
    "string",
    "indexOf",
    [p("substring")],
    integer,
    "The 0-based position of substring in the input, or -1.",
  ),
  fn(
    "string",
    "substring",
    [p("start"), p("length", opt)],
    string,
    "The part of the input from start (0-based), length characters long or to the end.",
  ),
  fn(
    "string",
    "startsWith",
    [p("prefix")],
    boolean,
    "True when the input starts with prefix.",
  ),
  fn(
    "string",
    "endsWith",
    [p("suffix")],
    boolean,
    "True when the input ends with suffix.",
  ),
  fn(
    "string",
    "contains",
    [p("substring")],
    boolean,
    "True when substring is in the input. Distinct from the contains operator, which tests membership.",
  ),
  fn("string", "upper", [], string, "The input in upper case."),
  fn("string", "lower", [], string, "The input in lower case."),
  fn(
    "string",
    "replace",
    [p("pattern"), p("substitution")],
    string,
    "The input with every occurrence of pattern replaced by substitution.",
  ),
  fn(
    "string",
    "matches",
    [p("regex")],
    boolean,
    "True when regex matches anywhere in the input.",
  ),
  fn(
    "string",
    "matchesFull",
    [p("regex")],
    boolean,
    "True when regex matches the whole input.",
  ),
  fn(
    "string",
    "replaceMatches",
    [p("regex"), p("substitution")],
    string,
    "The input with every match of regex replaced by substitution.",
  ),
  fn("string", "length", [], integer, "The number of characters in the input."),
  fn("string", "toChars", [], string, "The input's characters, one item each."),
  fn(
    "string",
    "split",
    [p("separator")],
    string,
    "The input split at each separator.",
  ),
  fn(
    "string",
    "join",
    [p("separator", opt)],
    string,
    "The input's strings joined into one, with separator between them.",
  ),
  fn(
    "string",
    "trim",
    [],
    string,
    "The input without leading and trailing whitespace.",
  ),
  fn(
    "string",
    "encode",
    [p("format")],
    string,
    "The input encoded as format: hex, base64 or urlbase64.",
  ),
  fn(
    "string",
    "decode",
    [p("format")],
    string,
    "The input decoded from format: hex, base64 or urlbase64.",
  ),
  fn(
    "string",
    "escape",
    [p("target")],
    string,
    "The input escaped for target: html or json.",
  ),
  fn(
    "string",
    "unescape",
    [p("target")],
    string,
    "The input unescaped from target: html or json.",
  ),

  // Math
  fn("math", "abs", [], input, "The absolute value of the input."),
  fn(
    "math",
    "ceiling",
    [],
    integer,
    "The smallest integer not less than the input.",
  ),
  fn("math", "exp", [], decimal, "e raised to the power of the input."),
  fn(
    "math",
    "floor",
    [],
    integer,
    "The largest integer not greater than the input.",
  ),
  fn("math", "ln", [], decimal, "The natural logarithm of the input."),
  fn(
    "math",
    "log",
    [p("base")],
    decimal,
    "The logarithm of the input in base.",
  ),
  fn("math", "power", [p("exponent")], input, "The input raised to exponent."),
  fn(
    "math",
    "round",
    [p("precision", opt)],
    decimal,
    "The input rounded to precision decimal places (0 when left out).",
  ),
  fn("math", "sqrt", [], decimal, "The square root of the input."),
  fn("math", "truncate", [], integer, "The integer part of the input."),

  // Tree navigation
  fn(
    "navigation",
    "children",
    [],
    any,
    "Every child element of each item of the input.",
  ),
  fn(
    "navigation",
    "descendants",
    [],
    any,
    "Every descendant element of each item of the input.",
  ),

  // Utility
  fn(
    "utility",
    "trace",
    [p("name"), p("projection", opt)],
    input,
    "The input, unchanged; logs it (or projection of it) under name.",
  ),
  fn("utility", "now", [], { type: "DateTime" }, "The current date and time."),
  fn("utility", "timeOfDay", [], { type: "Time" }, "The current time."),
  fn("utility", "today", [], { type: "Date" }, "The current date."),
  fn(
    "utility",
    "precision",
    [],
    integer,
    "The number of digits of precision of the input: decimal places, or date and time components.",
  ),
  fn(
    "utility",
    "sort",
    [p("key", { optional: true, variadic: true })],
    input,
    "The input sorted by each key in turn; prefix a key with - to sort descending.",
  ),

  // Boolean logic
  fn(
    "boolean",
    "not",
    [],
    boolean,
    "True when the input is false, false when it is true.",
  ),

  // Types
  fn(
    "types",
    "is",
    [p("type", { typeSpecifier: true })],
    boolean,
    "True when the input is of the given type. The same as the is operator.",
  ),
  fn(
    "types",
    "as",
    [p("type", { typeSpecifier: true })],
    typeArgument,
    "The input when it is of the given type, otherwise empty. The same as the as operator.",
  ),
  fn("types", "type", [], any, "The type of each item of the input."),

  // FHIR
  fn(
    "fhir",
    "extension",
    [p("url")],
    { type: "Extension" },
    "The extensions of the input with the given url.",
  ),
  fn(
    "fhir",
    "hasValue",
    [],
    boolean,
    "True when the input is a single primitive that has a value, not just extensions.",
  ),
  fn(
    "fhir",
    "getValue",
    [],
    any,
    "The system value of a single primitive input.",
  ),
  fn(
    "fhir",
    "resolve",
    [],
    { resolve: true },
    "The resources the input's references point to.",
  ),
  fn(
    "fhir",
    "memberOf",
    [p("valueset")],
    boolean,
    "True when the input's code is in the value set with the given canonical URL.",
  ),
  fn(
    "fhir",
    "subsumes",
    [p("code")],
    boolean,
    "True when the input's code subsumes code.",
  ),
  fn(
    "fhir",
    "subsumedBy",
    [p("code")],
    boolean,
    "True when the input's code is subsumed by code.",
  ),
  fn(
    "fhir",
    "conformsTo",
    [p("structure")],
    boolean,
    "True when the input conforms to the StructureDefinition with the given URL.",
  ),
  fn(
    "fhir",
    "htmlChecks",
    [],
    boolean,
    "True when the input's narrative XHTML holds only what FHIR allows.",
  ),
  fn(
    "fhir",
    "getResourceKey",
    [],
    string,
    "A key that identifies the input resource (SQL on FHIR).",
  ),
  fn(
    "fhir",
    "getReferenceKey",
    [p("type", { optional: true, typeSpecifier: true })],
    string,
    "The key of the resource the input reference points to, when it is of type (SQL on FHIR).",
  ),
];

/** The fewest and most arguments `fn` accepts; `Infinity` when it is variadic. */
export function arity(fn: FHIRPathFunction): [number, number] {
  const required = fn.parameters.filter(
    (parameter) => !parameter.optional,
  ).length;
  const variadic = fn.parameters.some((parameter) => parameter.variadic);
  return [required, variadic ? Infinity : fn.parameters.length];
}

/** `where(criteria)`, `substring(start [, length])`. */
export function signature(fn: FHIRPathFunction): string {
  let text = "";
  fn.parameters.forEach((parameter, index) => {
    const name = parameter.variadic ? `${parameter.name}...` : parameter.name;
    const separator = index === 0 ? "" : ", ";
    text += parameter.optional
      ? `[${separator}${name}]`
      : `${separator}${name}`;
  });
  return `${fn.name}(${text})`;
}
