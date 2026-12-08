/**
 * What the FHIRPath and x-fhir-query editors share: highlighting, the frame, the
 * keys, and a view that is built once and then reconfigured in place.
 */
import {
  acceptCompletion,
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionStatus,
} from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import {
  HighlightStyle,
  bracketMatching,
  syntaxHighlighting,
} from "@codemirror/language";
import { lintKeymap } from "@codemirror/lint";
import { Compartment, EditorState, Extension, Prec } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightSpecialChars,
  keymap,
  placeholder as placeholderExtension,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { useEffect, useRef } from "react";

import {
  editorDarkChrome,
  singleLineFilter,
  useIsDarkTheme,
} from "../../base/codemirror";

/**
 * Colours for FHIRPath and x-fhir-query, those of the search input: types teal,
 * elements and parameters blue, modifiers violet, values amber.
 */
const palette = {
  light: {
    type: "#0f766e",
    property: "#1d4ed8",
    keyword: "#7c3aed",
    value: "#b45309",
    variable: "#be185d",
    muted: "#6b7280",
    literal: "#475569",
  },
  dark: {
    type: "#5eead4",
    property: "#93c5fd",
    keyword: "#c4b5fd",
    value: "#fcd34d",
    variable: "#f9a8d4",
    muted: "#9ca3af",
    literal: "#cbd5e1",
  },
};

function highlightStyle(theme: "light" | "dark") {
  const c = palette[theme];
  return HighlightStyle.define(
    [
      { tag: t.typeName, color: c.type, fontWeight: "600" },
      { tag: [t.propertyName], color: c.property },
      { tag: t.function(t.propertyName), color: c.type },
      { tag: [t.special(t.variableName), t.self], color: c.variable },
      { tag: [t.modifier, t.operatorKeyword], color: c.keyword },
      { tag: [t.string, t.unit], color: c.value },
      { tag: [t.number, t.bool, t.literal, t.null], color: c.literal },
      { tag: t.special(t.brace), color: c.variable, fontWeight: "600" },
      {
        tag: [
          t.separator,
          t.derefOperator,
          t.paren,
          t.squareBracket,
          t.brace,
          t.arithmeticOperator,
          t.compareOperator,
          t.operator,
        ],
        color: c.muted,
      },
      {
        tag: [t.lineComment, t.blockComment],
        color: c.muted,
        fontStyle: "italic",
      },
    ],
    { themeType: theme },
  );
}

/** Highlighting for both themes; each applies only in its own. */
export const fhirpathHighlighting: Extension = [
  syntaxHighlighting(highlightStyle("light")),
  syntaxHighlighting(highlightStyle("dark")),
];

const MONO = "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";

/** The editor as a text input; `bare` leaves the frame to the container. */
export function editorTheme({
  singleLine,
  bare,
}: {
  singleLine: boolean;
  bare: boolean;
}): Extension {
  return EditorView.theme({
    "&": bare
      ? { width: "100%", height: "100%" }
      : { width: "100%", fontSize: "0.875rem" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": bare
      ? {}
      : {
          fontFamily: MONO,
          lineHeight: "1.5rem",
          ...(singleLine ? { overflowX: "auto", overflowY: "hidden" } : {}),
        },
    ".cm-content": {
      ...(bare ? {} : { padding: "0.5rem 0.75rem" }),
      // A single line never wraps; it scrolls sideways instead.
      ...(singleLine ? { whiteSpace: "pre" } : {}),
    },
    ".cm-line": bare ? {} : { padding: "0" },
    ".cm-tooltip-autocomplete": { fontFamily: MONO, fontSize: "0.8125rem" },
    // Room for a structure's members and the values beside them without scrolling.
    ".cm-tooltip.cm-tooltip-autocomplete > ul": { maxHeight: "16rem" },
    // The heading of a group (Properties, Functions): a label, not code.
    ".cm-tooltip.cm-tooltip-autocomplete > ul > completion-section": {
      fontFamily: "var(--default-font-family, ui-sans-serif, system-ui)",
      fontSize: "0.6875rem",
      fontWeight: "600",
      letterSpacing: "0.04em",
      textTransform: "uppercase",
      padding: "0.375rem 0.5rem 0.125rem",
      borderBottom: "none",
      opacity: "0.6",
    },
    ".cm-completionDetail": {
      marginLeft: "0.75rem",
      fontStyle: "normal",
      opacity: "0.6",
    },
    // What a completion is, in prose; the values it takes stay in code.
    ".cm-completionInfo": {
      fontFamily: "var(--default-font-family, ui-sans-serif, system-ui)",
      fontSize: "0.8125rem",
      maxWidth: "24rem",
    },
  });
}

/** The editing basics: history, brackets, completion, and the keys for them. */
export function editingSetup({
  singleLine,
  submit,
}: {
  singleLine: boolean;
  /** Called with the text on Enter (one line) or Mod-Enter. */
  submit: (view: EditorView) => void;
}): Extension {
  return [
    highlightSpecialChars(),
    history(),
    drawSelection(),
    closeBrackets(),
    bracketMatching(),
    autocompletion({ icons: false, activateOnTyping: true }),
    singleLine ? singleLineFilter : EditorView.lineWrapping,
    // Above the default keymap, so Tab completes and Enter submits.
    Prec.high(
      keymap.of([
        { key: "Tab", run: acceptCompletion },
        {
          key: singleLine ? "Enter" : "Mod-Enter",
          run: (view) => {
            // An open completion menu takes Enter first.
            if (completionStatus(view.state) === "active") return false;
            submit(view);
            return true;
          },
        },
      ]),
    ),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...historyKeymap,
      ...lintKeymap,
    ]),
    fhirpathHighlighting,
  ];
}

export interface UseEditorOptions {
  value: string;
  /** Builds the editor anew when it changes: the language and setup. */
  extensions: Extension;
  /** Reconfigured in place when it changes, keeping text, cursor and history. */
  dynamic: Extension;
  placeholder?: string;
  readOnly: boolean;
  autoFocus?: boolean;
  ariaLabel?: string;
  onChange?: (value: string) => void;
}

/**
 * An editor view in the element the returned ref is put on. It follows `value`
 * without moving the cursor, the theme of the page, and `dynamic`, `readOnly` and
 * `placeholder` without being rebuilt.
 */
export function useEditor({
  value,
  extensions,
  dynamic,
  placeholder,
  readOnly,
  autoFocus,
  ariaLabel,
  onChange,
}: UseEditorOptions) {
  const parent = useRef<HTMLDivElement | null>(null);
  const view = useRef<EditorView | null>(null);
  const isDark = useIsDarkTheme(parent);
  const compartments = useRef({
    dynamic: new Compartment(),
    theme: new Compartment(),
    readOnly: new Compartment(),
    placeholder: new Compartment(),
  });

  // Read through a ref so a new callback does not rebuild the editor.
  const changed = useRef(onChange);
  changed.current = onChange;
  // Set while an outside `value` is adopted, which is no edit to report.
  const adopting = useRef(false);

  const readOnlyExtension = (locked: boolean) => [
    EditorState.readOnly.of(locked),
    EditorView.editable.of(!locked),
  ];
  const labelExtension = (text: string | undefined) => [
    text ? placeholderExtension(text) : [],
    ariaLabel
      ? EditorView.contentAttributes.of({ "aria-label": ariaLabel })
      : [],
  ];

  useEffect(() => {
    if (!parent.current) return undefined;
    const { current: c } = compartments;
    const editorView = new EditorView({
      state: EditorState.create({
        doc: value,
        extensions: [
          extensions,
          c.dynamic.of(dynamic),
          c.theme.of(isDark ? editorDarkChrome : []),
          c.readOnly.of(readOnlyExtension(readOnly)),
          c.placeholder.of(labelExtension(placeholder)),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) {
              if (!adopting.current) {
                changed.current?.(update.state.doc.toString());
              }
            }
          }),
        ],
      }),
      parent: parent.current,
    });
    view.current = editorView;
    if (autoFocus) editorView.focus();
    return () => {
      editorView.destroy();
      view.current = null;
    };
    // The effects below follow everything else; rebuilding would lose the cursor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [extensions]);

  useEffect(() => {
    view.current?.dispatch({
      effects: compartments.current.dynamic.reconfigure(dynamic),
    });
  }, [dynamic]);

  useEffect(() => {
    view.current?.dispatch({
      effects: compartments.current.theme.reconfigure(
        isDark ? editorDarkChrome : [],
      ),
    });
  }, [isDark]);

  useEffect(() => {
    view.current?.dispatch({
      effects: compartments.current.readOnly.reconfigure(
        readOnlyExtension(readOnly),
      ),
    });
  }, [readOnly]);

  useEffect(() => {
    view.current?.dispatch({
      effects: compartments.current.placeholder.reconfigure(
        labelExtension(placeholder),
      ),
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [placeholder, ariaLabel]);

  // Adopt an outside `value` without disturbing the cursor.
  useEffect(() => {
    const editorView = view.current;
    if (!editorView) return;
    const current = editorView.state.doc.toString();
    if (current === value) return;
    const head = Math.min(editorView.state.selection.main.head, value.length);
    // Dispatch is synchronous, so the listener sees the flag whatever filters do
    // to the transaction.
    adopting.current = true;
    try {
      editorView.dispatch({
        changes: { from: 0, to: current.length, insert: value },
        selection: { anchor: head },
      });
    } finally {
      adopting.current = false;
    }
  }, [value]);

  return { parent, view };
}

/** The frame of a standalone editor, as the search input has it. */
export const FRAMED_CLASS =
  "w-full rounded-md border border-line-strong bg-surface focus-within:border-primary focus-within:ring-1 focus-within:ring-primary";
