import { LanguageSupport } from "@codemirror/language";
import { Extension } from "@codemirror/state";

import { fhirpathCompletionSource } from "./complete.js";
import { fhirpathHover } from "./hover.js";
import { valuesTheme } from "./theme.js";
import { fhirpathLanguage } from "./language.js";
import { fhirpathLinter } from "./lint.js";
import { FHIRPathScope, fhirpathScope } from "./scope.js";

export { fhirpathLanguage } from "./language.js";

/** @deprecated The same language as {@link fhirpathLanguage}. */
export const FPLanguage = fhirpathLanguage;

/** Options for {@link fhirpath}. */
export interface FHIRPathConfig {
  /**
   * What the expressions may read. Change it at runtime by putting
   * `fhirpathScope.of(scope)` in a `Compartment` instead.
   */
  scope?: FHIRPathScope;
  /** Completion from the scope. Default true. */
  completion?: boolean;
  /** Checks against the scope, shown as diagnostics. Default true. */
  lint?: boolean;
  /** Types and descriptions on hover. Default true. */
  hover?: boolean;
}

/** The completion source, as language data so that it also works when nested. */
const completion: Extension = [
  fhirpathLanguage.data.of({ autocomplete: fhirpathCompletionSource }),
  valuesTheme,
];

/**
 * The editor extensions for FHIRPath, without the language: completion, linting and
 * hover, each on unless turned off. An embedding language (x-fhir-query) uses this.
 */
export function fhirpathSupport(config: FHIRPathConfig = {}): Extension[] {
  return [
    config.scope ? fhirpathScope.of(config.scope) : [],
    config.completion === false ? [] : completion,
    config.lint === false ? [] : fhirpathLinter,
    config.hover === false ? [] : fhirpathHover,
  ];
}

/**
 * FHIRPath support: the language with completion, checking and hover from the
 * scope.
 *
 * ```ts
 * new EditorView({
 *   extensions: [
 *     basicSetup,
 *     fhirpath({ scope: { variables: { principal: { type: objectType({ user: {} }) } } } }),
 *   ],
 * });
 * ```
 */
export function fhirpath(config: FHIRPathConfig = {}): LanguageSupport {
  return new LanguageSupport(fhirpathLanguage, fhirpathSupport(config));
}

export default fhirpath;

export { COMPLETION_SECTIONS, fhirpathCompletionSource } from "./complete.js";
export { fhirpathDiagnostics, fhirpathLinter } from "./lint.js";
export { fhirpathHover } from "./hover.js";
export {
  ANY,
  FHIR_ENVIRONMENT_VARIABLES,
  SYSTEM_TYPES,
  fhirType,
  fhirpathScope,
  getScope,
  isEnvironmentVariable,
  membersLabel,
  objectType,
  stringLiteral,
  systemType,
  typeLabel,
  unionType,
  valuesLabel,
} from "./scope.js";
export type {
  FHIRPathElement,
  FHIRPathMember,
  FHIRPathScope,
  FHIRPathType,
  FHIRTypeProvider,
  ResolvedFHIRPathScope,
} from "./scope.js";
export { FHIRPATH_FUNCTIONS, arity, signature } from "./functions.js";
export type {
  FHIRPathFunction,
  FHIRPathParameter,
  FHIRPathReturn,
} from "./functions.js";
export {
  fhirpathRoot,
  focusAt,
  identifierName,
  membersOf,
  resolveTypeName,
  typeOf,
  variableName,
} from "./infer.js";
export type { InferContext } from "./infer.js";
