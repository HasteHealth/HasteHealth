/** The panes of the value set editor: what it expands to, checks of it, its details. */
import {
  CheckCircleIcon,
  MagnifyingGlassIcon,
  TrashIcon,
  XCircleIcon,
} from "@heroicons/react/20/solid";
import classNames from "classnames";
import React, { useMemo, useState } from "react";

import { Loading } from "../../base";
import { type Expansion, useRemaining } from "./hooks";
import { Metadata } from "./Metadata";
import type { Compose, ValueSet } from "./types";
import {
  AddButton,
  Checkbox,
  Choice,
  Field,
  IconButton,
  Note,
  Segmented,
  TextInput,
} from "./ui";
import {
  type CheckOutcome,
  type CodeCheck,
  newCheck,
  searchExpansion,
  withCompose,
} from "./valueSet";

/** The most codes of an expansion that are drawn; the rest are found by searching. */
const SHOWN = 500;

/** The last part of a code system's URL, which is what tells systems apart. */
function shortSystem(system: string | undefined): string {
  if (!system) return "";
  // Without the slashes it ends with.
  let end = system.length;
  while (end > 0 && system[end - 1] === "/") end--;
  return system.slice(system.lastIndexOf("/", end - 1) + 1, end);
}

/** The codes the server expands the value set to, as it is edited. */
export function ExpansionPane({
  expansion,
  available,
  notes,
}: Readonly<{
  expansion: Expansion;
  /** There is a server to expand the value set. */
  available: boolean;
  /** What the expansion shows that the rules do not select, and why. */
  notes: readonly string[];
}>) {
  const [query, setQuery] = useState("");
  // The list ends where the window does, so the search stays above it.
  const [list, height] = useRemaining(48);
  const { rows, error, running, empty } = expansion;
  const matching = useMemo(() => searchExpansion(rows, query), [rows, query]);
  const systems = useMemo(
    () => new Set(rows.map((row) => row.system)).size,
    [rows],
  );

  if (!available) {
    return <Note>There is no server to expand the value set.</Note>;
  }
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-ink-muted">
        The codes the server expands the rules to, as they are edited and before
        anything is saved.
      </p>
      {notes.map((note) => (
        <Note key={note} tone="warning">
          {note}
        </Note>
      ))}
      {error && <Note tone="error">{error}</Note>}
      {empty && !running && (
        <Note>Add a rule to see the codes it selects.</Note>
      )}
      {!empty && !error && (
        <>
          <div className="flex items-center gap-2">
            <div className="relative min-w-0 flex-1">
              <MagnifyingGlassIcon className="pointer-events-none absolute left-2 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-subtle" />
              <TextInput
                aria-label="Find a code"
                placeholder="Find a code"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                className="w-full pl-7"
              />
            </div>
            <span className="shrink-0 text-xs text-ink-muted">
              {query.trim() !== "" && `${matching.length.toLocaleString()} of `}
              {rows.length.toLocaleString()}{" "}
              {rows.length === 1 ? "code" : "codes"}
              {systems > 1 && ` from ${systems} systems`}
            </span>
            {running && <Loading className="h-4 w-4 shrink-0" />}
          </div>
          <div
            ref={list}
            style={{ maxHeight: height ?? "calc(100vh - 24rem)" }}
            className="min-h-24 overflow-auto rounded-md border border-line bg-surface"
          >
            {matching.slice(0, SHOWN).map((row, index) => (
              <div
                // A code may be in an expansion more than once.
                // eslint-disable-next-line react/no-array-index-key
                key={index}
                className="grid grid-cols-[minmax(6rem,2fr)_minmax(8rem,4fr)_minmax(4rem,2fr)] items-center gap-x-3 border-b border-line px-2 py-1 text-xs last:border-b-0"
              >
                <span
                  className={classNames("truncate font-mono font-medium", {
                    "text-ink": !row.inactive,
                    "text-ink-muted line-through": row.inactive,
                  })}
                  style={{ paddingLeft: `${row.depth}rem` }}
                  title={row.inactive ? `${row.code}: inactive` : row.code}
                >
                  {row.code}
                </span>
                <span
                  className={classNames("truncate text-ink-body", {
                    // A code that groups others and is not itself chosen.
                    italic: row.abstract,
                  })}
                  title={
                    row.abstract
                      ? `${row.display ?? ""} (groups others: not chosen itself)`
                      : row.display
                  }
                >
                  {row.display}
                </span>
                <span
                  className="truncate text-right font-mono text-ink-muted"
                  title={row.system}
                >
                  {shortSystem(row.system)}
                </span>
              </div>
            ))}
            {matching.length === 0 && (
              <div className="px-3 py-6 text-center text-sm text-ink-muted">
                {rows.length === 0
                  ? "The rules select no codes."
                  : "No code matches."}
              </div>
            )}
          </div>
          {matching.length > SHOWN && (
            <span className="text-xs text-ink-muted">
              The first {SHOWN} are shown. Search to find the others.
            </span>
          )}
        </>
      )}
      {empty && running && (
        <div className="flex justify-center py-8">
          <Loading />
        </div>
      )}
    </div>
  );
}

const EXPECT = [
  { value: "in", label: "In" },
  { value: "out", label: "Not in" },
] as const;

function Outcome({
  check,
  outcome,
}: Readonly<{ check: CodeCheck; outcome: CheckOutcome | undefined }>) {
  if (!outcome || check.code === "") {
    return <span className="h-5 w-5 shrink-0" />;
  }
  const called = outcome.display ? ` as “${outcome.display}”` : "";
  const said = outcome.found
    ? `In the value set${called}`
    : "Not in the value set";
  return outcome.pass ? (
    <CheckCircleIcon
      aria-label={`${said}, as expected`}
      title={`${said}, as expected`}
      className="h-5 w-5 shrink-0 text-green-600"
    />
  ) : (
    <XCircleIcon
      aria-label={`${said}, which is not what is expected`}
      title={`${said}, which is not what is expected`}
      className="h-5 w-5 shrink-0 text-error"
    />
  );
}

/** One check: the code, the system it is of, and whether it is expected in. */
function CheckRow({
  check,
  outcome,
  systems,
  readOnly,
  onChange,
  onRemove,
}: Readonly<{
  check: CodeCheck;
  outcome: CheckOutcome | undefined;
  /** The code systems to choose from, and any of them. */
  systems: readonly { value: string; label: string }[];
  readOnly: boolean;
  onChange: (patch: Partial<CodeCheck>) => void;
  onRemove: () => void;
}>) {
  const failed = outcome !== undefined && check.code !== "" && !outcome.pass;
  return (
    <div className="flex flex-col gap-0.5">
      <div className="flex items-center gap-2">
        <Outcome check={check} outcome={outcome} />
        <Choice
          ariaLabel="Code system"
          disabled={readOnly}
          value={check.system ?? ""}
          options={systems}
          onChange={(system) => onChange({ system })}
          className="w-36 shrink-0"
        />
        <TextInput
          mono
          aria-label="Code"
          placeholder="code"
          disabled={readOnly}
          value={check.code}
          onChange={(event) => onChange({ code: event.target.value.trim() })}
          className="min-w-0 flex-1"
        />
        <Segmented
          ariaLabel="Whether the value set should hold the code"
          value={check.expect}
          options={EXPECT}
          disabled={readOnly}
          onChange={(expect) => onChange({ expect })}
        />
        {!readOnly && (
          <IconButton label="Remove the check" onClick={onRemove}>
            <TrashIcon className="h-4 w-4" />
          </IconButton>
        )}
      </div>
      {failed && (
        <span className="pl-7 text-xs text-error">
          {outcome.found
            ? "It is in the value set."
            : "It is not in the value set."}
        </span>
      )}
    </div>
  );
}

/** Codes the value set must hold, or must not, checked against its expansion. */
export function ChecksPane({
  checks,
  onChange,
  outcomes,
  systems,
  available,
  notes = [],
  readOnly = false,
}: Readonly<{
  checks: readonly CodeCheck[];
  onChange: (checks: CodeCheck[]) => void;
  /** What the expansion makes of each check, by its id. */
  outcomes: Readonly<Record<string, CheckOutcome>>;
  /** The code systems the rules name. */
  systems: readonly string[];
  /** There is an expansion to check against. */
  available: boolean;
  /** What the expansion shows that the rules do not select, and why. */
  notes?: readonly string[];
  readOnly?: boolean;
}>) {
  const set = (id: string, patch: Partial<CodeCheck>) =>
    onChange(
      checks.map((check) => {
        if (check.id !== id) return check;
        const next = { ...check, ...patch };
        if (!next.system) delete next.system;
        return next;
      }),
    );
  const options = [
    { value: "", label: "Any system" },
    ...systems.map((system) => ({ value: system, label: shortSystem(system) })),
  ];
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-ink-muted">
        Codes the value set is meant to hold, and codes it is meant to leave
        out. Each is checked against the expansion as the rules are edited.
      </p>
      {!available && checks.length > 0 && (
        <Note>There is no expansion to check the codes against yet.</Note>
      )}
      {/* A check is of what the server lists, which may be more than the rules select. */}
      {checks.length > 0 &&
        notes.map((note) => (
          <Note key={note} tone="warning">
            {note}
          </Note>
        ))}
      {checks.map((check) => (
        <CheckRow
          key={check.id}
          check={check}
          outcome={available ? outcomes[check.id] : undefined}
          systems={options}
          readOnly={readOnly}
          onChange={(patch) => set(check.id, patch)}
          onRemove={() =>
            onChange(checks.filter((other) => other.id !== check.id))
          }
        />
      ))}
      {!readOnly && (
        <div>
          <AddButton
            onClick={() =>
              onChange([
                ...checks,
                newCheck(systems.length === 1 ? systems[0] : undefined),
              ])
            }
          >
            Add a check
          </AddButton>
        </div>
      )}
    </div>
  );
}

const INACTIVE = [
  { value: "", label: "Left to the server" },
  { value: "true", label: "In the value set" },
  { value: "false", label: "Left out" },
];

/** What a value set says of all its rules: inactive codes, and versions as of a date. */
function ComposeFields({
  compose,
  onChange,
  readOnly,
}: Readonly<{
  compose: Compose;
  onChange: (compose: Compose) => void;
  readOnly: boolean;
}>) {
  const set = (change: Pick<Compose, "inactive" | "lockedDate">) => {
    const next = { ...compose, ...change };
    if (next.inactive === undefined) delete next.inactive;
    if (!next.lockedDate) delete next.lockedDate;
    onChange(next);
  };
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label="Inactive codes">
        <Choice
          ariaLabel="Inactive codes"
          disabled={readOnly}
          value={compose.inactive === undefined ? "" : String(compose.inactive)}
          options={INACTIVE}
          onChange={(inactive) =>
            set({ inactive: inactive === "" ? undefined : inactive === "true" })
          }
        />
      </Field>
      <Field label="Locked date" hint="code system versions as of">
        <TextInput
          type="date"
          disabled={readOnly}
          value={compose.lockedDate ?? ""}
          onChange={(event) => set({ lockedDate: event.target.value })}
        />
      </Field>
    </div>
  );
}

/** What names and describes the value set. */
export function ValueSetDetails({
  valueSet,
  onChange,
  readOnly,
}: Readonly<{
  valueSet: ValueSet;
  onChange: (valueSet: ValueSet) => void;
  readOnly: boolean;
}>) {
  const set = (change: Partial<ValueSet>) => {
    const next: ValueSet = { ...valueSet, ...change };
    for (const [key, value] of Object.entries(change)) {
      if (value === "" || value === undefined) delete next[key];
    }
    onChange(next);
  };
  return (
    <div className="flex flex-col gap-3">
      <Metadata
        resource={valueSet}
        onChange={set}
        readOnly={readOnly}
        urlHint="what a binding names"
        urlPlaceholder="http://example.org/fhir/ValueSet/…"
      />
      <Checkbox
        label="Immutable"
        hint="Its rules are not to change: a change is a new value set."
        checked={valueSet.immutable === true}
        disabled={readOnly}
        onChange={(immutable) => set({ immutable: immutable || undefined })}
      />
      {valueSet.compose && (
        <ComposeFields
          compose={valueSet.compose}
          // What it says of its rules changes what they expand to.
          onChange={(compose) => onChange(withCompose(valueSet, compose))}
          readOnly={readOnly}
        />
      )}
    </div>
  );
}
