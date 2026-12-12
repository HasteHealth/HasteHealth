import React, { useEffect, useRef } from "react";

import { Shortcut, modLabel } from "../hooks/useShortcuts";

export interface ShortcutHelpProps {
  shortcuts: Shortcut[];
  onClose: () => void;
}

/** Renders one binding the way the platform writes it. */
function chord(shortcut: Shortcut): string {
  return [
    shortcut.mod ? modLabel() : undefined,
    shortcut.shift ? "Shift" : undefined,
    shortcut.key === " " ? "Space" : shortcut.key.toUpperCase(),
  ]
    .filter(Boolean)
    .join(" + ");
}

/**
 * The list of shortcuts, shown over the console.
 *
 * A native `<dialog>` rather than a styled div: it traps focus, closes on Esc
 * and announces itself as a dialog without any of that being reimplemented.
 */
export function ShortcutHelp({
  shortcuts,
  onClose,
}: Readonly<ShortcutHelpProps>) {
  const dialog = useRef<HTMLDialogElement | null>(null);

  useEffect(() => {
    const element = dialog.current;
    // `showModal` is what gives the backdrop and the focus trap, so the
    // dialog is opened here rather than with the `open` attribute.
    element?.showModal();
    // Light dismiss, where the browser supports it: a click on the backdrop
    // closes the dialog without a listener on a non-interactive element.
    // Esc works regardless, and so does the Esc button in the header.
    element?.setAttribute("closedby", "any");
  }, []);

  return (
    <dialog
      ref={dialog}
      aria-label="Keyboard shortcuts"
      className="m-auto max-h-[80vh] w-full max-w-md rounded-lg border border-line bg-surface p-0 text-ink-body shadow-xl backdrop:bg-slate-900/30 dark:backdrop:bg-black/60"
      // `onClose` fires for Esc and for `close()`, so the one handler covers
      // every way the dialog goes away.
      onClose={onClose}
    >
      <div className="max-h-[80vh] overflow-auto">
        <header className="flex items-center border-b border-line px-4 py-2">
          <h2 className="flex-1 text-sm font-medium text-ink">
            Keyboard shortcuts
          </h2>
          <button
            className="rounded-sm px-2 py-1 text-xs text-ink-muted hover:bg-surface-muted"
            onClick={onClose}
            type="button"
          >
            Esc
          </button>
        </header>
        <ul className="divide-y divide-line">
          {shortcuts.map((shortcut) => (
            <li
              key={`${shortcut.key}-${shortcut.mod}-${shortcut.shift}`}
              className="flex items-center gap-3 px-4 py-2"
            >
              <span className="flex-1 text-sm text-ink-body">
                {shortcut.description}
              </span>
              <kbd className="shrink-0 rounded-sm border border-line-strong bg-surface-muted px-1.5 py-0.5 font-mono text-xs text-ink-body">
                {chord(shortcut)}
              </kbd>
            </li>
          ))}
        </ul>
      </div>
    </dialog>
  );
}
