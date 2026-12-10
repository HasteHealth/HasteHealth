import {
  Annotation,
  EditorState,
  Extension,
  StateEffect,
} from "@codemirror/state";
import { oneDark, oneDarkTheme } from "@codemirror/theme-one-dark";
import { EditorView, ViewUpdate } from "@codemirror/view";
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";

const SyncAnnotation = Annotation.define();

/** The dark theme's frame on the theme's roles, its background left clear. */
const editorDarkFrame: Extension = EditorView.theme(
  {
    "&": { color: "var(--hh-color-ink)", backgroundColor: "transparent" },
    ".cm-gutters": {
      backgroundColor: "transparent",
      color: "var(--hh-color-ink-subtle)",
      borderRight: "1px solid var(--hh-color-line)",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "var(--hh-color-surface-muted)",
    },
  },
  { dark: true },
);

/**
 * An editor in the dark theme: One Dark for the syntax and the editor's own
 * widgets, with the frame on the theme's roles. The background stays clear so
 * that the editor shows the surface it sits on, as it does in the light theme.
 */
export const editorDarkTheme: Extension = [editorDarkFrame, oneDark];

/**
 * {@link editorDarkTheme} without One Dark's syntax colours, for an editor that
 * brings a highlight style of its own for both themes.
 */
export const editorDarkChrome: Extension = [editorDarkFrame, oneDarkTheme];

/** Keeps the document to one line, flattening pasted lines into one. */
export const singleLineFilter: Extension = EditorState.transactionFilter.of(
  (transaction) => {
    if (!transaction.docChanged || transaction.newDoc.lines === 1) {
      return transaction;
    }
    // Flatten pasted multi-line text rather than rejecting it.
    const text = transaction.newDoc.toString().replace(/[\n\r]+/g, " ");
    return {
      changes: { from: 0, to: transaction.startState.doc.length, insert: text },
      selection: {
        anchor: Math.min(transaction.newSelection.main.head, text.length),
      },
    };
  },
);

/**
 * Whether `element` is in the dark theme. The nearest `data-theme` decides, as
 * it does for the stylesheet, and the answer follows the attribute.
 */
export function useIsDarkTheme(
  element: React.RefObject<HTMLElement | null>,
): boolean {
  const [isDark, setIsDark] = useState(false);

  // Before paint, so that an editor is created in the right theme.
  useLayoutEffect(() => {
    const read = () =>
      setIsDark(
        element.current?.closest("[data-theme]")?.getAttribute("data-theme") ===
          "dark",
      );
    read();
    // Any ancestor can carry the attribute, so the whole document is watched.
    const observer = new MutationObserver(read);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
      subtree: true,
    });
    return () => observer.disconnect();
  }, [element]);

  return isDark;
}

function getIsSyncUpdate(viewUpdate: ViewUpdate) {
  const transactions = viewUpdate.transactions;
  return transactions.reduce((isUserTriggered: boolean, transaction) => {
    const syncAnnotationExists =
      transaction.annotation(SyncAnnotation) !== undefined;
    return isUserTriggered || syncAnnotationExists;
  }, false);
}

function resync(view: EditorView | undefined, value: string | undefined = "") {
  if (view) {
    const currentValue = view.state.doc.toString();
    const currentSelection = view.state.selection.ranges[0];
    const offsetFromEnd = currentValue.length - currentSelection.head;
    if (value !== currentValue) {
      view.dispatch({
        selection: {
          anchor: Math.max(0, value.length - offsetFromEnd),
          head: Math.max(0, value.length - offsetFromEnd),
        },
        annotations: [SyncAnnotation.of("syncing")],
        changes: {
          from: 0,
          to: currentValue.length,
          insert: value,
        },
      });
    }
  }
}

function createUpdateListener(
  onChange: CodeMirrorProps["onChange"],
): Extension {
  const updateListener = EditorView.updateListener.of((update) => {
    if (update.docChanged) {
      const doc = update.state.doc;
      const newValue = doc.toString();
      const isSyncUpdate = getIsSyncUpdate(update);
      if (!isSyncUpdate && onChange) {
        onChange(newValue, update);
      }
    }
  });
  return updateListener;
}

export interface CodeMirrorProps {
  readOnly?: boolean;
  value?: string;
  autoFocus?: boolean;
  extensions?: Extension[];
  theme?: Parameters<typeof EditorView.theme>[0];
  onChange?: (value: string, viewUpdate: ViewUpdate) => void;
}

function createExtensions({
  readOnly,
  extensions,
  theme,
  isDark,
  onChange,
}: {
  readOnly: boolean;
  extensions?: Extension[];
  theme?: Parameters<typeof EditorView.theme>[0];
  isDark: boolean;
  onChange: CodeMirrorProps["onChange"];
}) {
  const extensionsToUse: Extension[] = [...(extensions || [])];
  if (theme) extensionsToUse?.push(EditorView.theme(theme));
  if (onChange) extensionsToUse?.push(createUpdateListener(onChange));
  if (readOnly) extensionsToUse?.push(EditorView.editable.of(false));
  // Last, so that the caller's extensions and theme take precedence over it.
  if (isDark) extensionsToUse?.push(editorDarkTheme);

  return extensionsToUse;
}

export const CodeMirror = ({
  readOnly = false,
  value,
  autoFocus,
  extensions = [],
  theme = {},
  onChange,
}: CodeMirrorProps) => {
  const [view, setView] = useState<EditorView>();
  const [, setState] = useState<EditorState>();
  const root = useRef<HTMLDivElement | null>(null);
  const isDark = useIsDarkTheme(root);

  // Initial view set up.
  useEffect(() => {
    if (root.current) {
      root.current.innerHTML = "";

      const state = EditorState.create({
        doc: value || "",
        extensions: createExtensions({
          readOnly,
          extensions,
          theme,
          isDark,
          onChange,
        }),
      });
      const view = new EditorView({
        state: state,
        parent: root.current,
      });
      if (autoFocus) {
        view.focus();
      }

      setView(view);
      setState(state);
    }
  }, [root, setView, setState, readOnly]);

  // Synchronization on new value passed in.
  useEffect(() => {
    resync(view, value);
  }, [view, value]);

  // Reconfiguring extensions.
  useEffect(() => {
    if (view) {
      view.dispatch({
        effects: StateEffect.reconfigure.of(
          createExtensions({
            readOnly,
            extensions,
            theme,
            isDark,
            onChange,
          }),
        ),
      });
    }
  }, [view, extensions, theme, isDark, onChange, readOnly]);

  return <div className="flex grow" ref={root} />;
};
