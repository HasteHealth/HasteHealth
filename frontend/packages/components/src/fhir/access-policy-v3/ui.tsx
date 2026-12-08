/** Small pieces the AccessPolicyV3 editor's panes share. */
import classNames from "classnames";
import React from "react";

import type { Decision } from "./checks";

/** A titled block of the editor, with what it is for and its actions. */
export function Section({
  title,
  description,
  actions,
  children,
}: Readonly<{
  title: string;
  description?: React.ReactNode;
  actions?: React.ReactNode;
  children: React.ReactNode;
}>) {
  return (
    <section className="flex flex-col gap-2">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3 className="text-sm font-semibold text-ink">{title}</h3>
          {description && (
            <p className="mt-0.5 text-xs text-ink-muted">{description}</p>
          )}
        </div>
        {actions && (
          <div className="flex shrink-0 items-center gap-2">{actions}</div>
        )}
      </div>
      {children}
    </section>
  );
}

/** A label above a field, as the base inputs draw theirs. */
export function Field({
  label,
  hint,
  children,
  className,
}: Readonly<{
  label: string;
  hint?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}>) {
  return (
    <div className={classNames("flex min-w-0 flex-col gap-0.5", className)}>
      <span className="block text-xs font-medium leading-4 text-ink-body">
        {label}
        {hint && (
          <span className="ml-1 font-normal text-ink-muted">{hint}</span>
        )}
      </span>
      {children}
    </div>
  );
}

const CONTROL =
  "min-h-8 rounded-md border border-line-strong bg-surface px-2 py-1 text-sm text-ink placeholder-ink-subtle focus:border-primary focus:outline-hidden focus:ring-1 focus:ring-primary disabled:bg-surface-muted disabled:text-ink-muted";

/** A text input in the editor's own compact rows; the caller gives its width. */
export function TextInput({
  mono,
  className,
  ...props
}: Readonly<React.InputHTMLAttributes<HTMLInputElement> & { mono?: boolean }>) {
  return (
    <input
      {...props}
      className={classNames(CONTROL, { "font-mono": mono }, className)}
    />
  );
}

/** A choice among a few fixed values. */
export function Choice<T extends string>({
  value,
  options,
  onChange,
  disabled,
  ariaLabel,
  className,
}: Readonly<{
  value: T | undefined;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  disabled?: boolean;
  ariaLabel?: string;
  className?: string;
}>) {
  return (
    <select
      aria-label={ariaLabel}
      disabled={disabled}
      value={value ?? ""}
      onChange={(event) => onChange(event.target.value as T)}
      className={classNames(CONTROL, "pr-7", className)}
    >
      {value !== undefined && !options.some((o) => o.value === value) && (
        <option value={value}>{value}</option>
      )}
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  );
}

/** Two or three exclusive options side by side, the chosen one filled. */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  disabled,
  ariaLabel,
}: Readonly<{
  value: T;
  options: readonly { value: T; label: string; tone?: "permit" | "deny" }[];
  onChange: (value: T) => void;
  disabled?: boolean;
  ariaLabel: string;
}>) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className="inline-flex shrink-0 overflow-hidden rounded-md border border-line-strong"
    >
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={selected}
            disabled={disabled}
            onClick={() => onChange(option.value)}
            className={classNames(
              "px-2.5 py-1 text-xs font-medium focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary",
              selected
                ? {
                    "bg-primary text-on-primary": !option.tone,
                    "bg-green-600 text-white": option.tone === "permit",
                    "bg-red-600 text-white": option.tone === "deny",
                  }
                : "bg-surface text-ink-body hover:bg-surface-muted",
              { "cursor-not-allowed opacity-60": disabled },
            )}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

/** A button that is only an icon, named for assistive technology. */
export function IconButton({
  label,
  children,
  ...props
}: Readonly<
  React.ButtonHTMLAttributes<HTMLButtonElement> & {
    label: string;
    children: React.ReactNode;
  }
>) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      {...props}
      className={classNames(
        "rounded-md p-1 text-ink-muted hover:bg-surface-muted hover:text-ink focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary disabled:cursor-not-allowed disabled:opacity-40",
        props.className,
      )}
    >
      {children}
    </button>
  );
}

/** A text button for adding to a list. */
export function AddButton({
  children,
  ...props
}: Readonly<React.ButtonHTMLAttributes<HTMLButtonElement>>) {
  return (
    <button
      type="button"
      {...props}
      className={classNames(
        "rounded-md border border-dashed border-line-strong px-2.5 py-1 text-xs font-medium text-ink-body hover:border-primary hover:text-primary focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary disabled:cursor-not-allowed disabled:opacity-50",
        props.className,
      )}
    >
      {children}
    </button>
  );
}

const DECISION_STYLE: Record<Decision | "not-evaluated", string> = {
  permit:
    "bg-green-100 text-green-800 dark:bg-green-500/15 dark:text-green-300",
  deny: "bg-red-100 text-red-800 dark:bg-red-500/15 dark:text-red-300",
  indeterminate:
    "bg-amber-100 text-amber-900 dark:bg-amber-500/15 dark:text-amber-300",
  "not-applicable":
    "bg-surface-muted text-ink-muted ring-1 ring-inset ring-line",
  "not-evaluated": "text-ink-subtle ring-1 ring-inset ring-line",
};

const DECISION_LABEL: Record<Decision | "not-evaluated", string> = {
  permit: "permit",
  deny: "deny",
  indeterminate: "indeterminate",
  "not-applicable": "not applicable",
  "not-evaluated": "not evaluated",
};

/** What a rule or the policy decided, as a chip. */
export function DecisionBadge({
  decision,
  title,
}: Readonly<{ decision: Decision | "not-evaluated"; title?: string }>) {
  return (
    <span
      title={title}
      className={classNames(
        "inline-block whitespace-nowrap rounded-sm px-1.5 py-0.5 text-xs font-medium",
        DECISION_STYLE[decision],
      )}
    >
      {DECISION_LABEL[decision]}
    </span>
  );
}

/** A note in a pane: what it is for, or why something cannot be done yet. */
export function Note({
  tone = "info",
  children,
}: Readonly<{
  tone?: "info" | "warning" | "error";
  children: React.ReactNode;
}>) {
  return (
    <div
      className={classNames("rounded-md border px-3 py-2 text-xs", {
        "border-line bg-surface-muted text-ink-body": tone === "info",
        "border-amber-300 bg-amber-50 text-amber-900 dark:border-amber-500/30 dark:bg-amber-500/10 dark:text-amber-300":
          tone === "warning",
        "border-error-line bg-error-soft text-error": tone === "error",
      })}
    >
      {children}
    </div>
  );
}
