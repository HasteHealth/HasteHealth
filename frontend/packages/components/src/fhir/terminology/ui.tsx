/** Small pieces the terminology editors' panes share. */
import classNames from "classnames";
import React, { useState } from "react";

import { TextInput } from "../access-policy-v3/ui";
import { useRemaining } from "./hooks";

export {
  AddButton,
  Choice,
  IconButton,
  Note,
  Section,
  Segmented,
  TextInput,
} from "../access-policy-v3/ui";

/**
 * A control under its label. The label is the control's own, so that it is
 * read out with the control and a click on it goes to the control.
 */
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
    <label className={classNames("flex min-w-0 flex-col gap-0.5", className)}>
      <span className="block text-xs font-medium leading-4 text-ink-body">
        {label}
        {hint && (
          <span className="ml-1 font-normal text-ink-muted">{hint}</span>
        )}
      </span>
      {children}
    </label>
  );
}

/**
 * A text input whose value is taken when it is left, or on Enter, and not as
 * it is typed: for a value that is another value, or none, while half typed (a
 * number, a code other things are found by). Escape puts back what was there.
 * What `valid` refuses is marked as it is typed and is not taken.
 */
export function DraftInput({
  value,
  onCommit,
  valid = () => true,
  className,
  ...props
}: Readonly<
  Omit<React.ComponentProps<typeof TextInput>, "value" | "onChange"> & {
    value: string;
    onCommit: (text: string) => void;
    valid?: (text: string) => boolean;
  }
>) {
  // What is typed and not taken yet. With none the field shows the value, so
  // text that was taken is not taken again for what the value has become: on
  // Enter the field keeps the focus, and may hold another value after it (the
  // next one, when the text took this one away).
  const [draft, setDraft] = useState<string>();
  const text = draft ?? value;
  const refused = text !== value && !valid(text);
  const commit = () => {
    if (refused) return;
    setDraft(undefined);
    if (text !== value) onCommit(text);
  };

  return (
    <TextInput
      {...props}
      value={text}
      aria-invalid={refused || undefined}
      onBlur={() => {
        commit();
        // What was refused is not kept.
        setDraft(undefined);
      }}
      onKeyDown={(event) => {
        // Enter that ends a composition is not the end of the value.
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Enter") commit();
        if (event.key === "Escape") setDraft(undefined);
      }}
      onChange={(event) => setDraft(event.target.value)}
      className={classNames(className, {
        "border-error focus:border-error focus:ring-error": refused,
      })}
    />
  );
}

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

/** The problems of a resource, each leading to the part it is about. */
export function ProblemList({
  problems,
  onShow,
}: Readonly<{
  problems: readonly {
    severity: "error" | "warning";
    message: string;
    at?: string;
  }[];
  /** Shows the part a problem is about. */
  onShow?: (at: string) => void;
}>) {
  if (problems.length === 0) return null;
  const errors = problems.filter(
    (problem) => problem.severity === "error",
  ).length;
  return (
    <details
      className="rounded-md border border-line bg-surface-muted px-3 py-2 text-xs"
      open={errors > 0}
    >
      <summary className="cursor-pointer font-medium text-ink">
        {problems.length} {problems.length === 1 ? "problem" : "problems"}
        {errors > 0 && (
          <span className="ml-2">
            <Pill tone="error">
              {errors} {errors === 1 ? "error" : "errors"}
            </Pill>
          </span>
        )}
      </summary>
      <ul className="mt-2 flex flex-col gap-1">
        {problems.map((problem, index) => (
          <li
            // Two parts of a resource may have the same problem.
            // eslint-disable-next-line react/no-array-index-key
            key={index}
            className="flex items-baseline gap-2"
          >
            <Pill tone={problem.severity === "error" ? "error" : "warning"}>
              {problem.severity}
            </Pill>
            <span className="text-ink-body">{problem.message}</span>
            {problem.at !== undefined && onShow && (
              <button
                type="button"
                onClick={() => onShow(problem.at as string)}
                className="shrink-0 font-medium text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
              >
                Show
              </button>
            )}
          </li>
        ))}
      </ul>
    </details>
  );
}

/** A resource's title, what it is, and what there is to say of it at a glance. */
export function Header({
  title,
  kind,
  status,
  children,
}: Readonly<{
  title: string;
  kind: string;
  status?: string;
  children?: React.ReactNode;
}>) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
      <h2 className="text-base font-semibold text-ink">{title}</h2>
      <span className="text-sm text-ink-muted">{kind}</span>
      {status && <Pill>{status}</Pill>}
      {children}
    </div>
  );
}

/**
 * A column of an editor that is laid out in two: beside the other column it is
 * as tall as the window leaves it and scrolls by itself, so that each stays in
 * view while the other is read. Under the other column it is as tall as what
 * it holds.
 */
export function Column({
  className,
  children,
  ...props
}: Readonly<React.HTMLAttributes<HTMLDivElement>>) {
  const [fill, height] = useRemaining(24);
  return (
    <div
      {...props}
      ref={fill}
      style={{ "--hh-fill": `${height ?? 0}px` } as React.CSSProperties}
      className={classNames(
        "min-w-0 @5xl:overflow-auto",
        { "@5xl:max-h-(--hh-fill)": height !== undefined },
        className,
      )}
    >
      {children}
    </div>
  );
}
