/** Small pieces the profile editor's panes share. */
import classNames from "classnames";
import React from "react";

export {
  AddButton,
  Choice,
  Field,
  IconButton,
  Note,
  Section,
  Segmented,
  TextInput,
} from "../access-policy-v3/ui";

const CONTROL =
  "rounded-md border border-line-strong bg-surface px-2 py-1 text-sm text-ink placeholder-ink-subtle focus:border-primary focus:outline-hidden focus:ring-1 focus:ring-primary disabled:bg-surface-muted disabled:text-ink-muted";

/** Text of several lines; `mono` for JSON and the like. */
export function TextArea({
  mono,
  className,
  ...props
}: Readonly<
  React.TextareaHTMLAttributes<HTMLTextAreaElement> & { mono?: boolean }
>) {
  return (
    <textarea
      {...props}
      className={classNames(
        CONTROL,
        "min-h-16 w-full resize-y",
        { "font-mono text-xs": mono },
        className,
      )}
    />
  );
}

/** A labelled checkbox. */
export function Checkbox({
  label,
  hint,
  checked,
  onChange,
  disabled,
}: Readonly<{
  label: React.ReactNode;
  hint?: React.ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}>) {
  return (
    <label
      className={classNames("flex items-start gap-2 text-sm text-ink", {
        "cursor-not-allowed opacity-60": disabled,
      })}
    >
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        className="mt-0.5 h-4 w-4 rounded-sm border-line-strong accent-primary focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
      />
      <span className="min-w-0">
        {label}
        {hint && <span className="block text-xs text-ink-muted">{hint}</span>}
      </span>
    </label>
  );
}

const PILL: Record<string, string> = {
  neutral: "bg-surface-muted text-ink-body ring-1 ring-inset ring-line",
  primary: "bg-primary-soft text-primary ring-1 ring-inset ring-primary-line",
  warning:
    "bg-amber-100 text-amber-900 dark:bg-amber-500/15 dark:text-amber-300",
  error: "bg-error-soft text-error ring-1 ring-inset ring-error-line",
  success:
    "bg-green-100 text-green-800 dark:bg-green-500/15 dark:text-green-300",
};

/** A short label on a row: a flag, a count, a state. */
export function Pill({
  tone = "neutral",
  title,
  children,
}: Readonly<{
  tone?: "neutral" | "primary" | "warning" | "error" | "success";
  title?: string;
  children: React.ReactNode;
}>) {
  return (
    <span
      title={title}
      className={classNames(
        "inline-block whitespace-nowrap rounded-sm px-1.5 py-0.5 text-xs font-medium",
        PILL[tone],
      )}
    >
      {children}
    </span>
  );
}

/** A tab strip for the panes of one panel. */
export function PaneTabs<T extends string>({
  tabs,
  selected,
  onSelect,
}: Readonly<{
  tabs: readonly { id: T; label: string; badge?: React.ReactNode }[];
  selected: T;
  onSelect: (tab: T) => void;
}>) {
  return (
    <div role="tablist" className="flex gap-1 border-b border-line">
      {tabs.map((tab) => (
        <button
          key={tab.id}
          type="button"
          role="tab"
          aria-selected={selected === tab.id}
          onClick={() => onSelect(tab.id)}
          className={classNames(
            "-mb-px flex items-center gap-1.5 border-b-2 px-3 py-1.5 text-sm font-medium focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary",
            selected === tab.id
              ? "border-primary text-ink"
              : "border-transparent text-ink-muted hover:text-ink",
          )}
        >
          {tab.label}
          {tab.badge}
        </button>
      ))}
    </div>
  );
}
