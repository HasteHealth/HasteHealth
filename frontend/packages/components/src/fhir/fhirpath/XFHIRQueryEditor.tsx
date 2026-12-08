import {
  CompletionContext,
  CompletionResult,
  CompletionSource,
} from "@codemirror/autocomplete";
import { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import React, { useMemo, useRef } from "react";

import createHTTPClient from "@haste-health/client/http";
import { FHIRPathScope } from "@haste-health/lang-fp";
import { XFHIRQueryShape, xFhirQuery } from "@haste-health/lang-x-fhir-query";
import { FHIR_VERSION, R4 } from "@haste-health/fhir-types/versions";

import {
  fhirPathCompletions as requestPathCompletions,
  fhirSearchCompletions,
} from "../search/completion";
import { SearchMetadata } from "../search/metadata";
import { useScopeExtension } from "./FHIRPathEditor";
import { FRAMED_CLASS, editingSetup, editorTheme, useEditor } from "./editor";

type HTTPClient = ReturnType<typeof createHTTPClient>;

export interface XFHIRQueryEditorProps {
  /** The query, as `Patient?general-practitioner={{%principal.practitioner}}`. */
  value?: string;
  /** Called on every edit. */
  onChange?: (value: string) => void;
  /** Called on Enter in a one-line editor, on Mod-Enter otherwise. */
  onSubmit?: (value: string) => void;
  /**
   * `Query` (default) for `Type?parameters` or `Type/id`, `Parameters` for the
   * parameters alone, `Read` for a read's target, `Type/id` or an id.
   */
  shape?: XFHIRQueryShape;
  /**
   * For `Parameters`, the resource type searched, whose parameters are offered.
   * Left out, the parameters every resource has are.
   */
  resourceType?: string;
  /**
   * What the `{{ }}` expressions may read. Changing it reconfigures the editor in
   * place; keep it memoized.
   */
  scope?: FHIRPathScope;
  /**
   * The server whose resource types and search parameters are offered outside the
   * `{{ }}`. Left out, only the expressions are completed.
   */
  client?: HTTPClient;
  /** The FHIR version of the server and the types. Default R4. */
  fhirVersion?: FHIR_VERSION;
  placeholder?: string;
  readOnly?: boolean;
  autoFocus?: boolean;
  /** One line, as an input; Enter submits. Default true. */
  singleLine?: boolean;
  /** Without its frame, for a container that draws one. */
  bare?: boolean;
  /** Checks as the server reads the query. Default true. */
  lint?: boolean;
  /** The accessible name, when no visible label names it. */
  ariaLabel?: string;
}

/** Resource types before a read's `/`; nothing completes an id. */
function readCompletions(metadata: SearchMetadata): CompletionSource {
  return async (
    context: CompletionContext,
  ): Promise<CompletionResult | null> => {
    const before = context.state.sliceDoc(0, context.pos);
    if (before.includes("/")) return null;
    const word = context.matchBefore(/[A-Za-z0-9]*$/);
    if (!context.explicit && !word?.text) return null;
    const types = await metadata.getResourceTypes();
    return {
      from: word?.from ?? context.pos,
      options: types.map((type) => ({
        label: type,
        type: "class",
        detail: "resource",
        apply: `${type}/`,
      })),
      validFor: /^[A-Za-z0-9]*$/,
    };
  };
}

/** The search completion for `shape`, from `metadata`. */
function searchSource(
  metadata: SearchMetadata,
  shape: XFHIRQueryShape,
  resourceType: string | undefined,
): CompletionSource {
  switch (shape) {
    case "Query":
      // A path as well as a search: `Patient/{{%id}}`, `Patient?name=x`.
      return requestPathCompletions({ metadata });
    case "Parameters":
      // `Resource` locks the input to parameters, those every resource has.
      return fhirSearchCompletions({
        metadata,
        resourceType: resourceType ?? "Resource",
      });
    case "Read":
      return readCompletions(metadata);
  }
}

/**
 * An editor for an x-fhir-query: a FHIR search whose values hold `{{ FHIRPath }}`.
 * The expressions are completed and checked against `scope` as in
 * {@link FHIRPathEditor}; given a `client`, the search around them completes from
 * that server as the search input does.
 */
export function XFHIRQueryEditor({
  value = "",
  onChange,
  onSubmit,
  shape = "Query",
  resourceType,
  scope,
  client,
  fhirVersion = R4,
  placeholder,
  readOnly = false,
  autoFocus,
  singleLine = true,
  bare = false,
  lint = true,
  ariaLabel,
}: Readonly<XFHIRQueryEditorProps>) {
  const submitted = useRef(onSubmit);
  submitted.current = onSubmit;

  const metadata = useMemo(
    () => (client ? new SearchMetadata(client, fhirVersion) : undefined),
    [client, fhirVersion],
  );

  const extensions = useMemo(
    (): Extension => [
      editingSetup({
        singleLine,
        submit: (view: EditorView) =>
          submitted.current?.(view.state.doc.toString()),
      }),
      xFhirQuery({
        shape,
        lint,
        search: metadata
          ? searchSource(metadata, shape, resourceType)
          : undefined,
      }),
      editorTheme({ singleLine, bare }),
    ],
    [singleLine, bare, lint, shape, metadata, resourceType],
  );

  const { parent } = useEditor({
    value,
    extensions,
    dynamic: useScopeExtension(scope, fhirVersion),
    placeholder,
    readOnly,
    autoFocus,
    ariaLabel,
    onChange,
  });

  return <div className={bare ? "flex grow" : FRAMED_CLASS} ref={parent} />;
}
