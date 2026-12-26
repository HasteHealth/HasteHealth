/**
 * The elements of a profile as a tree table, in the columns FHIR's own profile
 * pages use: name, flags, cardinality, type, and what the element is and is held
 * to. The elements the profile constrains stand out from the ones it inherits.
 */
import {
  ChevronDownIcon,
  ChevronRightIcon,
  ExclamationTriangleIcon,
} from "@heroicons/react/20/solid";
import {
  ArrowsRightLeftIcon,
  CubeIcon,
  LinkIcon,
  PuzzlePieceIcon,
  RectangleStackIcon,
  Square2StackIcon,
  TagIcon,
} from "@heroicons/react/24/outline";
import classNames from "classnames";
import React, { useEffect, useId, useRef } from "react";

import { Loading } from "../../base";
import {
  cardinality,
  heldValue,
  isPrimitive,
  lastSegment,
  typeSummary,
  valueSummary,
  withoutVersion,
} from "./model";
import type { Problem, Row } from "./types";

const COLUMNS =
  "grid grid-cols-[minmax(12rem,5fr)_3rem_3.25rem_minmax(6rem,3fr)_minmax(8rem,6fr)] items-center gap-x-3";

/** An icon for what kind of thing an element holds. */
function KindIcon({ row }: Readonly<{ row: Row }>) {
  const { element } = row;
  const types = element.type ?? [];
  const code = types[0]?.code ?? "";
  let Icon = TagIcon;
  let title = "Value";
  if (row.kind === "common") {
    Icon = RectangleStackIcon;
    title = "What holds for every slice";
  } else if (row.kind === "slice") {
    Icon = Square2StackIcon;
    title = "Slice";
  } else if (/\.(extension|modifierExtension)$/.test(element.path)) {
    Icon = PuzzlePieceIcon;
    title = "Extensions";
  } else if (types.length > 1 || element.path.endsWith("[x]")) {
    Icon = ArrowsRightLeftIcon;
    title = "One of several types";
  } else if (code === "Reference" || code === "canonical") {
    Icon = LinkIcon;
    title = "Reference";
  } else if (
    element.contentReference ||
    (code !== "" && !isPrimitive(code)) ||
    !element.path.includes(".")
  ) {
    Icon = CubeIcon;
    title = "Holds other elements";
  }
  return (
    <span title={title} className="shrink-0">
      <Icon aria-hidden className="h-3.5 w-3.5 text-ink-subtle" />
    </span>
  );
}

function Flag({
  on,
  title,
  children,
}: Readonly<{ on: boolean; title: string; children: React.ReactNode }>) {
  if (!on) return null;
  return (
    <span title={title} className="font-semibold">
      {children}
    </span>
  );
}

/** Whether `row` is an element the profile can flag as must support, or not. */
function supportChanges(row: Row): boolean {
  return (
    row.kind !== "common" &&
    row.id.includes(".") &&
    row.inherited.mustSupport !== true
  );
}

/**
 * The must-support flag, which a click sets and takes back: the constraint a
 * profile makes most. Where it is not set it shows as the row is pointed at.
 */
function SupportFlag({
  row,
  onChange,
}: Readonly<{ row: Row; onChange?: () => void }>) {
  const on = row.element.mustSupport === true;
  if (!onChange || !supportChanges(row)) {
    return (
      <span className="w-4 shrink-0">
        {on && (
          <span
            title="Must be supported"
            className="rounded-sm bg-primary px-1 font-semibold text-on-primary"
          >
            S
          </span>
        )}
      </span>
    );
  }
  return (
    <button
      type="button"
      // The tree's own keys reach it: S on the selected row does the same.
      tabIndex={-1}
      aria-pressed={on}
      aria-label="Must support"
      title={
        on
          ? "Must be supported. Click to take that back."
          : "Flag as must support"
      }
      onClick={(event) => {
        event.stopPropagation();
        onChange();
      }}
      className={classNames(
        "w-4 shrink-0 rounded-sm text-center font-semibold focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary",
        on
          ? "bg-primary text-on-primary hover:opacity-80"
          : "text-ink-subtle opacity-0 ring-1 ring-inset ring-line-strong hover:text-primary hover:ring-primary group-hover:opacity-100 group-aria-selected:opacity-100",
      )}
    >
      S
    </button>
  );
}

function shortName(canonical: string): string {
  const url = withoutVersion(canonical);
  return url.slice(url.lastIndexOf("/") + 1);
}

/** What the element is held to beyond its type, in a few words each. */
function constraintsOf({
  element,
  matches,
}: Row): { label: string; title: string }[] {
  const said: { label: string; title: string }[] = [];
  const held = heldValue(element);
  if (held) {
    said.push({
      label: `${held.kind === "fixed" ? "=" : "~"} ${valueSummary(held.value)}`,
      title: `${held.kind === "fixed" ? "Fixed value" : "Pattern"}: ${JSON.stringify(held.value)}`,
    });
  }
  for (const match of matches) {
    said.push({ label: match, title: "What tells this slice apart" });
  }
  if (element.binding?.valueSet) {
    said.push({
      label: `${shortName(element.binding.valueSet)} (${element.binding.strength})`,
      title: `Bound to ${element.binding.valueSet}`,
    });
  }
  if (element.slicing) {
    const by = (element.slicing.discriminator ?? [])
      .map((d) => `${d.type}:${d.path}`)
      .join(", ");
    const how = by ? ` by ${by}` : "";
    said.push({
      label: `sliced${how}, ${element.slicing.rules}`,
      title: "How the values of this element are divided into slices",
    });
  }
  return said;
}

/** The worst of an element's problems. */
function worstOf(
  problems: readonly Problem[] | undefined,
): "error" | "warning" | undefined {
  if (!problems?.length) return undefined;
  return problems.some((problem) => problem.severity === "error")
    ? "error"
    : "warning";
}

/** The row's place in the tree: how deep, open or closed, and its name. */
function NameCell({
  row,
  problems,
  onToggle,
}: Readonly<{
  row: Row;
  problems: readonly Problem[] | undefined;
  onToggle: () => void;
}>) {
  const common = row.kind === "common";
  const plain = !common && !row.constrained;
  const worst = worstOf(problems);
  const Chevron = row.expanded ? ChevronDownIcon : ChevronRightIcon;
  return (
    <div // NOSONAR
      role="gridcell"
      className="flex min-w-0 items-center gap-1"
      style={{ paddingLeft: `${row.depth}rem` }}
    >
      {row.expandable ? (
        <button
          type="button"
          aria-label={row.expanded ? "Collapse" : "Expand"}
          // The tree's own keys open and close a row.
          tabIndex={-1}
          onClick={(event) => {
            event.stopPropagation();
            onToggle();
          }}
          className="shrink-0 rounded-sm text-ink-muted hover:bg-line hover:text-ink focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
        >
          <Chevron className="h-4 w-4" />
        </button>
      ) : (
        <span className="w-4 shrink-0" />
      )}
      <KindIcon row={row} />
      {/* Where the column is narrow, a slice gives up the element's name before its own. */}
      <span
        className={classNames("min-w-0", {
          truncate: row.kind !== "slice",
          flex: row.kind === "slice",
          "italic text-ink-muted": common,
          "font-mono": !common,
          "font-semibold text-ink": !common && row.constrained,
          "text-ink-body": plain && !row.virtual,
          "text-ink-muted": plain && row.virtual,
          "line-through": row.element.max === "0",
        })}
        title={common ? "What holds for every slice" : row.id}
      >
        {row.kind === "slice" ? (
          <>
            <span className="min-w-0 truncate font-normal text-ink-subtle">
              {lastSegment(row.id).name}:
            </span>
            <span className="max-w-full shrink-0 truncate">{row.label}</span>
          </>
        ) : (
          row.label
        )}
      </span>
      {!row.constrained && row.constrainedBelow && !row.expanded && (
        <span
          title="Constrained below"
          className="h-1.5 w-1.5 shrink-0 rounded-full bg-primary"
        />
      )}
      {row.pending && <Loading className="h-3.5 w-3.5 shrink-0" />}
      {row.unavailable && (
        <span
          title={`${row.unavailable} is not in this project, so what is below cannot be shown`}
        >
          <ExclamationTriangleIcon
            aria-label="Its definition is not in this project"
            className="h-3.5 w-3.5 shrink-0 text-warning"
          />
        </span>
      )}
      {worst && (
        <span title={problems?.map((problem) => problem.message).join("\n")}>
          <ExclamationTriangleIcon
            aria-label="Has problems"
            className={classNames("h-3.5 w-3.5 shrink-0", {
              "text-error": worst === "error",
              "text-warning": worst === "warning",
            })}
          />
        </span>
      )}
    </div>
  );
}

/** What the element is: its flags, cardinality, types and constraints. */
function ElementCells({
  row,
  onSupport,
}: Readonly<{ row: Row; onSupport?: () => void }>) {
  const { element, inherited } = row;
  const changed =
    row.constrained && cardinality(element) !== cardinality(inherited);
  return (
    <>
      <div // NOSONAR
        role="gridcell"
        className="flex items-center gap-1 text-ink-body"
      >
        <SupportFlag row={row} onChange={onSupport} />
        <Flag
          on={element.isModifier === true}
          title="Changes the meaning of the resource"
        >
          ?!
        </Flag>
        <Flag on={element.isSummary === true} title="Part of the summary">
          Σ
        </Flag>
      </div>
      <div // NOSONAR
        role="gridcell"
        className={classNames("font-mono", {
          "font-semibold text-ink": changed,
          "text-ink-muted": !changed,
        })}
        title={
          changed
            ? `Was ${cardinality(inherited)}`
            : "As in the base definition"
        }
      >
        {cardinality(element)}
      </div>
      <div // NOSONAR
        role="gridcell"
        className="min-w-0 truncate text-ink-body"
        title={typeSummary(element)}
      >
        {typeSummary(element)}
      </div>
      <div // NOSONAR
        role="gridcell"
        className="flex min-w-0 items-center gap-1.5"
      >
        {constraintsOf(row).map((said) => (
          <span
            key={said.label}
            title={said.title}
            className="max-w-56 min-w-0 shrink truncate rounded-sm bg-surface-muted px-1.5 py-0.5 font-mono text-ink-body ring-1 ring-inset ring-line"
          >
            {said.label}
          </span>
        ))}
        <span
          className="min-w-0 flex-1 shrink-[4] truncate text-ink-muted"
          title={element.short}
        >
          {element.short}
        </span>
      </div>
    </>
  );
}

/** The cells of an "All slices" row, which stands for no one element. */
function CommonCells() {
  return (
    <>
      <div // NOSONAR
        role="gridcell"
      />
      <div // NOSONAR
        role="gridcell"
      />
      <div // NOSONAR
        role="gridcell"
      />
      <div // NOSONAR
        role="gridcell"
        className="flex min-w-0 items-center"
      >
        <span className="truncate text-ink-muted">
          What holds for every value, whichever slice it is in
        </span>
      </div>
    </>
  );
}

/** The id of a row's element, for the tree to name the row its keys act on. */
function rowId(tree: string, key: string): string {
  return `${tree}-${key}`;
}

/*
 * The tree is ARIA's treegrid made of `div`s, not a `table`: one CSS grid lays
 * out its rows, and the tree, not a row, has the focus. SonarQube asks for `tr`
 * and `td` wherever it reads a table's role (S6819), so each such tag is marked.
 */

function ColumnHeader({
  className,
  children,
}: Readonly<{ className?: string; children: React.ReactNode }>) {
  return (
    <div // NOSONAR
      role="columnheader"
      className={className}
    >
      {children}
    </div>
  );
}

function TreeRow({
  tree,
  row,
  selected,
  problems,
  onToggle,
  onSupport,
}: Readonly<{
  /** The id of the tree, which the ids of its rows start with. */
  tree: string;
  row: Row;
  selected: boolean;
  problems: readonly Problem[] | undefined;
  onToggle: () => void;
  onSupport?: () => void;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (selected) ref.current?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  return (
    <div // NOSONAR
      ref={ref}
      id={rowId(tree, row.key)}
      // Which row a click in the tree is on.
      data-row={row.key}
      role="row"
      aria-selected={selected}
      aria-level={row.depth + 1}
      aria-expanded={row.expandable ? row.expanded : undefined}
      className={classNames(
        COLUMNS,
        "group cursor-pointer border-b border-l-2 border-b-line px-2 py-1 text-xs",
        selected
          ? "border-l-primary bg-primary-soft"
          : "border-l-transparent hover:bg-surface-muted",
      )}
    >
      <NameCell row={row} problems={problems} onToggle={onToggle} />
      {row.kind === "common" ? (
        <CommonCells />
      ) : (
        <ElementCells row={row} onSupport={onSupport} />
      )}
    </div>
  );
}

/** What a key does from the row at `index`: selects a row, or opens or closes one. */
type Move = (
  rows: readonly Row[],
  index: number,
) => { row: Row; toggle?: boolean } | undefined;

const to = (row: Row | undefined) => row && { row };

const KEYS: Record<string, Move> = {
  ArrowDown: (rows, index) => to(rows[index + 1]),
  ArrowUp: (rows, index) => to(rows[index - 1]),
  Home: (rows) => to(rows[0]),
  End: (rows) => to(rows.at(-1)),
  ArrowRight: (rows, index) => {
    const row = rows[index];
    if (row?.expandable && !row.expanded) return { row, toggle: true };
    return row?.expanded ? to(rows[index + 1]) : undefined;
  },
  ArrowLeft: (rows, index) => {
    const row = rows[index];
    if (!row) return undefined;
    if (row.expanded) return { row, toggle: true };
    // The nearest row above that is less deep is what holds this one.
    return to(
      rows.slice(0, index).findLast((other) => other.depth < row.depth),
    );
  },
};

export interface ElementTreeProps {
  rows: readonly Row[];
  /** The key of the selected row. */
  selected: string | undefined;
  onSelect: (row: Row) => void;
  onToggle: (row: Row) => void;
  /** The profile's problems, by the id of the element each is about. */
  problems: ReadonlyMap<string, Problem[]>;
  /**
   * Flags the row's element as must support, or takes the flag back. Left out,
   * the flags are only shown.
   */
  onSupport?: (row: Row) => void;
}

/**
 * The element tree. Arrow keys move through it as through any tree: up and down
 * between rows, right to open a row, left to close it or go to what holds it.
 * S flags the selected element as must support. The tree takes the clicks as it
 * takes the keys: one on a row selects it.
 */
export function ElementTree({
  rows,
  selected,
  onSelect,
  onToggle,
  problems,
  onSupport,
}: Readonly<ElementTreeProps>) {
  const tree = useId();
  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const index = rows.findIndex((row) => row.key === selected);
    const plain = !event.altKey && !event.ctrlKey && !event.metaKey;
    if (plain && event.key.toLowerCase() === "s" && onSupport) {
      const row = rows[index];
      if (row && supportChanges(row)) {
        event.preventDefault();
        onSupport(row);
      }
      return;
    }
    const move = KEYS[event.key];
    if (!move) return;
    event.preventDefault();
    const step = move(rows, index);
    if (!step) return;
    if (step.toggle) onToggle(step.row);
    else onSelect(step.row);
  };
  // A row's own buttons (open or close, must support) keep their clicks.
  const onClick = (event: React.MouseEvent<HTMLDivElement>) => {
    const key = (event.target as Element).closest<HTMLElement>("[data-row]")
      ?.dataset.row;
    const row = rows.find((one) => one.key === key);
    if (row) onSelect(row);
  };

  return (
    <div
      role="treegrid"
      aria-label="Elements"
      // The focus stays on the tree: this says which row the keys act on.
      aria-activedescendant={
        selected === undefined ? undefined : rowId(tree, selected)
      }
      tabIndex={0}
      onKeyDown={onKeyDown}
      onClick={onClick}
      className="min-w-[37rem] rounded-md border border-line bg-surface focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
    >
      <div // NOSONAR
        role="row"
        className={classNames(
          COLUMNS,
          "sticky top-0 z-10 rounded-t-md border-b border-l-2 border-line border-l-transparent bg-surface-muted px-2 py-1.5 text-xs font-medium uppercase tracking-wide text-ink-muted",
        )}
      >
        <ColumnHeader>Element</ColumnHeader>
        <ColumnHeader>Flags</ColumnHeader>
        <ColumnHeader>Card.</ColumnHeader>
        <ColumnHeader>Type</ColumnHeader>
        <ColumnHeader className="truncate">
          Constraints and description
        </ColumnHeader>
      </div>
      {rows.map((row) => (
        <TreeRow
          key={row.key}
          tree={tree}
          row={row}
          selected={row.key === selected}
          problems={row.kind === "common" ? undefined : problems.get(row.id)}
          onToggle={() => onToggle(row)}
          onSupport={onSupport && (() => onSupport(row))}
        />
      ))}
      {rows.length === 0 && (
        <div className="px-3 py-6 text-center text-sm text-ink-muted">
          No element matches.
        </div>
      )}
    </div>
  );
}
