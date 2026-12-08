import { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import React, { useMemo, useRef } from "react";

import { FHIRPathScope, fhirpath, fhirpathScope } from "@haste-health/lang-fp";
import { FHIR_VERSION, R4 } from "@haste-health/fhir-types/versions";

import { FRAMED_CLASS, editingSetup, editorTheme, useEditor } from "./editor";
import { fhirTypeProvider } from "./types";

export interface FHIRPathEditorProps {
  /** The expression. */
  value?: string;
  /** Called on every edit. */
  onChange?: (value: string) => void;
  /** Called on Enter in a one-line editor, on Mod-Enter otherwise. */
  onSubmit?: (value: string) => void;
  /**
   * What the expression may read: its focus, `%variables` and the like. Changing it
   * reconfigures the editor in place; keep it memoized so it changes only when it
   * means to. FHIR types come from `fhirVersion` unless it sets `types`.
   */
  scope?: FHIRPathScope;
  /** The FHIR version the types come from. Default R4. */
  fhirVersion?: FHIR_VERSION;
  placeholder?: string;
  readOnly?: boolean;
  autoFocus?: boolean;
  /** One line, as an input; Enter submits. Default false: lines wrap. */
  singleLine?: boolean;
  /** Without its frame, for a container that draws one. */
  bare?: boolean;
  /** Checks against the scope. Default true. */
  lint?: boolean;
  /** Types and descriptions on hover. Default true. */
  hover?: boolean;
  /** The accessible name, when no visible label names it. */
  ariaLabel?: string;
}

/**
 * The scope with `fhirVersion`'s types under it, so that the caller's own `types`
 * win.
 */
export function useScopeExtension(
  scope: FHIRPathScope | undefined,
  fhirVersion: FHIR_VERSION,
): Extension {
  return useMemo(
    () => [
      fhirpathScope.of({ types: fhirTypeProvider(fhirVersion) }),
      scope ? fhirpathScope.of(scope) : [],
    ],
    [scope, fhirVersion],
  );
}

/**
 * An editor for one FHIRPath expression. It completes elements, functions and
 * variables from `scope`, checks the expression as the server would, and shows types
 * on hover. Use it alone or, with `scope`, for expressions with variables of their
 * own, such as an AccessPolicyV3 rule's target.
 */
export function FHIRPathEditor({
  value = "",
  onChange,
  onSubmit,
  scope,
  fhirVersion = R4,
  placeholder,
  readOnly = false,
  autoFocus,
  singleLine = false,
  bare = false,
  lint = true,
  hover = true,
  ariaLabel,
}: Readonly<FHIRPathEditorProps>) {
  const submitted = useRef(onSubmit);
  submitted.current = onSubmit;

  const extensions = useMemo(
    (): Extension => [
      editingSetup({
        singleLine,
        submit: (view: EditorView) =>
          submitted.current?.(view.state.doc.toString()),
      }),
      fhirpath({ lint, hover }),
      editorTheme({ singleLine, bare }),
    ],
    [singleLine, bare, lint, hover],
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
