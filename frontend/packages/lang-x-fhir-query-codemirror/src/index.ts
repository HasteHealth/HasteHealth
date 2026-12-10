import {
  CompletionContext,
  CompletionResult,
  CompletionSource,
} from "@codemirror/autocomplete";
import { LRLanguage, LanguageSupport, syntaxTree } from "@codemirror/language";
import { EditorState, Extension } from "@codemirror/state";
import { parseMixed } from "@lezer/common";
import { styleTags, tags as t } from "@lezer/highlight";

import {
  FHIRPathConfig,
  fhirpathCompletionSource,
  fhirpathLanguage,
  fhirpathScope,
  fhirpathSupport,
  getScope,
} from "@haste-health/lang-fp";

import { xFhirQueryLinter } from "./lint.js";
import { parser } from "./syntax.grammar.js";

/**
 * The shapes an x-fhir-query takes:
 *
 * - `Query`: a search with its type, `Patient?name={{%name}}`, or a path,
 *   `Patient/{{%id}}`.
 * - `Parameters`: a search's parameters alone, `patient={{%principal.patient}}&status=active`,
 *   as an AccessPolicyV3 constraint or search attribute holds them.
 * - `Read`: a read's target, `Practitioner/{{%principal.user}}` or an id alone.
 */
export type XFHIRQueryShape = "Query" | "Parameters" | "Read";

/** The x-fhir-query language, its `{{ }}` parsed as FHIRPath. */
export const xFhirQueryLanguage = LRLanguage.define({
  name: "x-fhir-query",
  parser: parser.configure({
    props: [
      styleTags({
        ResourceType: t.typeName,
        ParameterName: t.propertyName,
        Modifier: t.modifier,
        "ValueText SegmentText": t.string,
        '"{{" "}}"': t.special(t.brace),
        '"?" "&" "=" ":" "." "," "/"': t.separator,
      }),
    ],
    wrap: parseMixed((node) =>
      node.name === "TemplateContent"
        ? { parser: fhirpathLanguage.parser }
        : null,
    ),
  }),
  languageData: {
    closeBrackets: { brackets: ["{", "(", "[", "'"] },
  },
});

/** The language for each shape. They share their language data. */
export const xFhirQueryLanguages: Readonly<
  Record<XFHIRQueryShape, LRLanguage>
> = {
  Query: xFhirQueryLanguage,
  Parameters: xFhirQueryLanguage.configure({ top: "Parameters" }),
  Read: xFhirQueryLanguage.configure({ top: "Read" }),
};

/** A `{{ }}` and the expression between its braces. */
export interface TemplateRange {
  from: number;
  to: number;
  /** The expression's text spans `contentFrom` to `contentTo`. */
  contentFrom: number;
  contentTo: number;
  /** Whether it has its closing `}}`. */
  closed: boolean;
}

/**
 * The `{{ }}` in `text`, as the server reads them: each runs from a `{{` to the first
 * `}}` after it, or to the end when none follows.
 */
export function templateRanges(text: string): TemplateRange[] {
  const ranges: TemplateRange[] = [];
  let at = text.indexOf("{{");
  while (at !== -1) {
    const close = text.indexOf("}}", at + 2);
    const closed = close !== -1;
    const end = closed ? close + 2 : text.length;
    ranges.push({
      from: at,
      to: end,
      contentFrom: at + 2,
      contentTo: closed ? close : text.length,
      closed,
    });
    at = closed ? text.indexOf("{{", end) : -1;
  }
  return ranges;
}

/** The `{{ }}` the cursor at `pos` is inside (between its braces), if any. */
export function templateAt(
  text: string,
  pos: number,
): TemplateRange | undefined {
  return templateRanges(text).find(
    (range) => pos >= range.contentFrom && pos <= range.contentTo,
  );
}

/**
 * `text` with each `{{ }}` replaced by as many `x`s, so that a search grammar that
 * knows nothing of templates reads it with the same offsets: `patient={{%a}}`
 * becomes `patient=xxxxxx`.
 */
export function maskTemplates(text: string): string {
  let masked = "";
  let last = 0;
  for (const range of templateRanges(text)) {
    masked += text.slice(last, range.from) + "x".repeat(range.to - range.from);
    last = range.to;
  }
  return masked + text.slice(last);
}

/**
 * Runs a completion source for plain FHIR search text (`Patient?name=x`) over an
 * x-fhir-query: outside the `{{ }}`, on the text with them masked.
 */
export function outsideTemplates(source: CompletionSource): CompletionSource {
  return (context: CompletionContext) => {
    const text = context.state.doc.toString();
    if (templateAt(text, context.pos)) return null;
    const masked = new CompletionContext(
      EditorState.create({ doc: maskTemplates(text) }),
      context.pos,
      context.explicit,
    );
    return source(masked);
  };
}

/**
 * FHIRPath completions in a `{{}}` with nothing in it yet, where there is no
 * FHIRPath tree for the FHIRPath source to read: they are those of an empty
 * expression with the same scope.
 */
async function emptyTemplateCompletions(
  context: CompletionContext,
): Promise<CompletionResult | null> {
  const node = syntaxTree(context.state).resolveInner(context.pos, -1);
  const template = node.name === "Template" ? node : node.parent;
  if (template?.name !== "Template") return null;
  // Nothing between the braces: no content, so no FHIRPath tree.
  const open = template.getChild("{{");
  const close = template.getChild("}}");
  if (
    !open ||
    context.pos !== open.to ||
    (close ? close.from : template.to) !== open.to
  ) {
    return null;
  }
  const empty = EditorState.create({
    extensions: [fhirpathLanguage, fhirpathScope.of(getScope(context.state))],
  });
  const result = await fhirpathCompletionSource(
    new CompletionContext(empty, 0, true),
  );
  return (
    result && {
      ...result,
      from: context.pos,
      to: context.pos,
      validFor: undefined,
    }
  );
}

/** Options for {@link xFhirQuery}. */
export interface XFHIRQueryConfig {
  /** Which shape the query takes. Default `Query`. */
  shape?: XFHIRQueryShape;
  /**
   * The FHIRPath in the `{{ }}`: what it may read, and whether it is completed,
   * checked and shown on hover.
   */
  fhirpath?: FHIRPathConfig;
  /**
   * Completes the search outside the `{{ }}`: resource types, parameters, modifiers
   * and values. It reads the text with the templates masked; see
   * {@link outsideTemplates}.
   */
  search?: CompletionSource;
  /** Checks the query as the server reads it. Default true. */
  lint?: boolean;
}

const emptyTemplateCompletion = xFhirQueryLanguage.data.of({
  autocomplete: emptyTemplateCompletions,
});

/**
 * x-fhir-query support: the language, FHIRPath completion, checking and hover in
 * its `{{ }}`, and, given a `search` source, completion of the search around them.
 */
export function xFhirQuery(config: XFHIRQueryConfig = {}): LanguageSupport {
  const language = xFhirQueryLanguages[config.shape ?? "Query"];
  const fhirpathConfig = config.fhirpath ?? {};
  const extensions: Extension[] = [
    fhirpathSupport(fhirpathConfig),
    fhirpathConfig.completion === false ? [] : emptyTemplateCompletion,
    config.search
      ? xFhirQueryLanguage.data.of({
          autocomplete: outsideTemplates(config.search),
        })
      : [],
    config.lint === false ? [] : xFhirQueryLinter,
  ];
  return new LanguageSupport(language, extensions);
}

export default xFhirQuery;

export { xFhirQueryDiagnostics, xFhirQueryLinter } from "./lint.js";
