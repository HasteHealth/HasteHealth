/** Pieces shared by the per-type views. */
import { json } from "@codemirror/lang-json";
import { basicSetup } from "codemirror";
import React from "react";

export const JSON_EXTENSIONS = [basicSetup, json()];

/** Fills the editor's container, which supplies the height. */
export const EDITOR_THEME = { "&": { height: "100%", width: "100%" } };

/** A one line note above a panel saying what it is for. */
export function PanelHint({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <div className="mb-2 rounded-md border border-line bg-surface-muted px-3 py-2 text-xs text-ink-body">
      {children}
    </div>
  );
}

/** A warning the user must act on, e.g. input that will not be sent. */
export function PanelWarning({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <div className="mb-2 rounded-md border border-amber-300 dark:border-amber-500/30 bg-amber-50 dark:bg-amber-500/10 px-3 py-2 text-xs text-amber-900 dark:text-amber-300">
      {children}
    </div>
  );
}

/** An inline code chip, for parameter and field names. */
export function Chip({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <code className="mr-1 rounded-sm bg-surface px-1 py-0.5 font-mono">
      {children}
    </code>
  );
}
