/**
 * The concepts of a code system as a table: one row a concept, the ones under
 * it indented below it, with the selected row's code and display edited in
 * place.
 */
import {
  ChevronDownIcon,
  ChevronRightIcon,
  ExclamationTriangleIcon,
} from "@heroicons/react/20/solid";
import classNames from "classnames";
import React, {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
} from "react";

import { type ConceptRow, propertyValues } from "./codeSystem";
import { useRemaining, useWindow } from "./hooks";
import type { Concept, Problem, PropertyDefinition } from "./types";

/** The height of every row, in pixels: the rows not in view are not drawn. */
const ROW = 32;

/** A cell of the selected row that is edited in place. */
export type Column = "code" | "display";

/** How a concept is moved: among its siblings, or under and beside them. */
export type Move = "up" | "down" | "in" | "out";

export interface ConceptGridProps {
  rows: readonly ConceptRow[];
  /** The key of the selected row. */
  selected: string | undefined;
  /** Every concept in one list: the code of what holds each has a column. */
  flat: boolean;
  /** The properties that have a column. */
  columns: readonly PropertyDefinition[];
  /** The problems of the code system, by the key of the row each is about. */
  problems: ReadonlyMap<string, Problem[]>;
  readOnly: boolean;
  /** Whether the code system says a concept is no longer in use. */
  isRetired?: (concept: Concept) => boolean;
  /**
   * Given what sends the focus to a cell of the row that is selected next, for
   * an edit made outside the table that adds a row.
   */
  focusRef?: React.RefObject<((column: Column) => void) | null>;
  onSelect: (key: string) => void;
  onToggle: (row: ConceptRow) => void;
  onChange: (row: ConceptRow, patch: Partial<Concept>) => void;
  /** Adds a concept after `row`, beside it. */
  onAddAfter: (row: ConceptRow) => void;
  onMove: (row: ConceptRow, move: Move) => void;
}

function template(flat: boolean, columns: number): string {
  return [
    "minmax(11rem, 3fr)",
    "minmax(10rem, 4fr)",
    ...(flat ? ["minmax(6rem, 2fr)"] : []),
    "minmax(8rem, 4fr)",
    ...Array.from({ length: columns }, () => "minmax(5.5rem, 2.5fr)"),
  ].join(" ");
}

function shown(value: unknown): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "object") {
    const coding = value as { code?: string; display?: string };
    return coding.display ?? coding.code ?? JSON.stringify(value);
  }
  return String(value as string | number | boolean);
}

/** The rows an arrow key goes to, and how one pressed with Alt moves a concept. */
const STEPS: Record<string, -1 | 1> = { ArrowUp: -1, ArrowDown: 1 };
const MOVES: Record<string, Move> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowRight: "in",
  ArrowLeft: "out",
};

interface RowHandlers {
  select: (key: string) => void;
  toggle: (key: string) => void;
  change: (key: string, patch: Partial<Concept>) => void;
  /** A key pressed in an input of the row. */
  key: (
    key: string,
    column: Column,
    event: React.KeyboardEvent<HTMLInputElement>,
  ) => void;
  /** Asks for the focus to go to a column of the row about to be selected. */
  want: (column: Column) => void;
  /** Takes the focus that was asked for, if it was for this column. */
  claim: (column: Column, input: HTMLInputElement | null) => void;
}

function EditCell({
  row,
  column,
  handlers,
}: Readonly<{ row: ConceptRow; column: Column; handlers: RowHandlers }>) {
  const ref = useRef<HTMLInputElement>(null);
  const { claim } = handlers;
  useEffect(() => claim(column, ref.current), [claim, column]);
  // A row scrolled out of view is no longer drawn. The focus its input had
  // goes to the table, where the keys still work, and not to the page.
  useLayoutEffect(() => {
    const input = ref.current;
    return () => {
      if (input && document.activeElement === input) {
        input.closest<HTMLElement>('[role="treegrid"]')?.focus();
      }
    };
  }, []);
  return (
    <input
      ref={ref}
      aria-label={column === "code" ? "Code" : "Display"}
      value={row.concept[column] ?? ""}
      placeholder={column === "code" ? "code" : "What it is called"}
      onChange={(event) =>
        handlers.change(row.key, { [column]: event.target.value })
      }
      onKeyDown={(event) => handlers.key(row.key, column, event)}
      onClick={(event) => event.stopPropagation()}
      className={classNames(
        "h-6 w-full min-w-0 rounded-sm border border-line-strong bg-surface px-1.5 text-xs text-ink placeholder-ink-subtle focus:border-primary focus:outline-hidden focus:ring-1 focus:ring-primary",
        { "font-mono": column === "code" },
      )}
    />
  );
}

/** Opens and closes a row that holds others; a space where there is none. */
function Toggle({
  row,
  flat,
  onToggle,
}: Readonly<{
  row: ConceptRow;
  flat: boolean;
  onToggle: (key: string) => void;
}>) {
  if (row.children === 0 || flat) return <span className="w-4 shrink-0" />;
  const Chevron = row.expanded ? ChevronDownIcon : ChevronRightIcon;
  return (
    <button
      type="button"
      aria-label={row.expanded ? "Collapse" : "Expand"}
      onClick={(event) => {
        event.stopPropagation();
        onToggle(row.key);
      }}
      className="shrink-0 rounded-sm text-ink-muted hover:bg-line hover:text-ink focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
    >
      <Chevron className="h-4 w-4" />
    </button>
  );
}

interface RowProps {
  /** The id of the row's element, which the table names as the one its keys act on. */
  id: string;
  /** Where the row is among all of them, the names of the columns being the first. */
  index: number;
  retired: boolean;
  row: ConceptRow;
  selected: boolean;
  flat: boolean;
  columns: readonly PropertyDefinition[];
  problems: readonly Problem[] | undefined;
  editable: boolean;
  gridTemplateColumns: string;
  handlers: RowHandlers;
}

/*
 * The table is ARIA's treegrid made of `div`s, not a `table`: each row is a CSS
 * grid, only the rows in view are drawn, and the table, not a row, has the
 * focus. SonarQube asks for `tr` and `td` wherever it reads a table's role
 * (S6819), and for a row that takes the focus (S6852), so each such tag is
 * marked.
 */

function ConceptRowView({
  id,
  index,
  retired,
  row,
  selected,
  flat,
  columns,
  problems,
  editable,
  gridTemplateColumns,
  handlers,
}: Readonly<RowProps>) {
  const { concept } = row;
  const editing = selected && editable;
  const error = problems?.some((problem) => problem.severity === "error");
  return (
    <div // NOSONAR
      id={id}
      role="row"
      aria-rowindex={index}
      aria-selected={selected}
      aria-level={row.depth + 1}
      aria-expanded={row.children > 0 && !flat ? row.expanded : undefined}
      // Which row a click in the table is on.
      data-row={row.key}
      style={{ gridTemplateColumns, height: ROW }}
      className={classNames(
        "grid cursor-pointer items-center gap-x-3 border-b border-l-2 border-b-line px-2 text-xs",
        selected
          ? "border-l-primary bg-primary-soft"
          : "border-l-transparent hover:bg-surface-muted",
      )}
    >
      <div // NOSONAR
        role="gridcell"
        className="flex min-w-0 items-center gap-1"
        style={{ paddingLeft: `${row.depth}rem` }}
      >
        <Toggle row={row} flat={flat} onToggle={handlers.toggle} />
        {editing ? (
          <EditCell row={row} column="code" handlers={handlers} />
        ) : (
          <span
            className={classNames("min-w-0 truncate font-mono font-medium", {
              "text-ink": !retired,
              "text-ink-muted line-through": retired,
            })}
            title={retired ? `${concept.code}: no longer in use` : concept.code}
            // A click here goes on to edit the code.
            data-column="code"
          >
            {concept.code || <span className="text-ink-subtle">no code</span>}
          </span>
        )}
        {row.children > 0 && !row.expanded && !flat && (
          <span className="shrink-0 text-ink-subtle" title="Concepts under it">
            {row.children}
          </span>
        )}
        {problems && (
          <span title={problems.map((problem) => problem.message).join("\n")}>
            <ExclamationTriangleIcon
              aria-label="Has problems"
              className={classNames("h-3.5 w-3.5 shrink-0", {
                "text-error": error,
                "text-warning": !error,
              })}
            />
          </span>
        )}
      </div>
      <div // NOSONAR
        role="gridcell"
        className="min-w-0"
      >
        {editing ? (
          <EditCell row={row} column="display" handlers={handlers} />
        ) : (
          <span
            className="block min-h-4 truncate text-ink-body"
            title={concept.display}
            data-column="display"
          >
            {concept.display}
          </span>
        )}
      </div>
      {flat && (
        <div // NOSONAR
          role="gridcell"
          className="min-w-0 truncate font-mono text-ink-muted"
        >
          {row.parent}
        </div>
      )}
      <div // NOSONAR
        role="gridcell"
        className="min-w-0 truncate text-ink-muted"
        title={concept.definition}
      >
        {concept.definition}
      </div>
      {columns.map((column) => {
        const text = propertyValues(concept, column.code).map(shown).join(", ");
        return (
          <div // NOSONAR
            key={column.code}
            role="gridcell"
            className="min-w-0 truncate font-mono text-ink-body"
            title={text}
          >
            {text}
          </div>
        );
      })}
    </div>
  );
}

/** A row is drawn again only when what it shows has changed. */
const MemoRow = React.memo(
  ConceptRowView,
  (a, b) =>
    a.id === b.id &&
    a.index === b.index &&
    a.retired === b.retired &&
    a.row.concept === b.row.concept &&
    a.row.key === b.row.key &&
    a.row.expanded === b.row.expanded &&
    a.row.children === b.row.children &&
    a.row.parent === b.row.parent &&
    a.selected === b.selected &&
    a.flat === b.flat &&
    a.columns === b.columns &&
    a.problems === b.problems &&
    a.editable === b.editable &&
    a.gridTemplateColumns === b.gridTemplateColumns,
);

/** What the inputs of the selected row do with a key. */
function rowKey(
  current: ConceptGridProps,
  wanted: React.RefObject<Column | undefined>,
  key: string,
  column: Column,
  event: React.KeyboardEvent<HTMLInputElement>,
): void {
  // A key that ends or moves through a composition is the input method's.
  if (event.nativeEvent.isComposing) return;
  if (event.key === "Escape") {
    // Out of the row, back to the table and its keys.
    event.currentTarget.closest<HTMLElement>('[role="treegrid"]')?.focus();
    return;
  }
  const at = current.rows.findIndex((other) => other.key === key);
  const row = current.rows[at];
  const step = STEPS[event.key];
  if (!row || (event.key !== "Enter" && step === undefined)) return;
  event.preventDefault();
  if (event.key === "Enter") {
    wanted.current = "code";
    current.onAddAfter(row);
  } else if (event.altKey) {
    // With Alt the left and right arrows move through the text.
    wanted.current = column;
    current.onMove(row, MOVES[event.key]);
  } else if (current.rows[at + step]) {
    wanted.current = column;
    current.onSelect(current.rows[at + step].key);
  }
}

/** What the table does with a key when no input has the focus; whether it did. */
/**
 * Where among `count` rows a key that goes to another row goes from the row
 * at `at` (-1: none is selected): a place that has no row is where it stays.
 * `undefined` for a key that goes to no row.
 */
function goesTo(key: string, at: number, count: number): number | undefined {
  const step = STEPS[key];
  // With no row selected an arrow goes to the first; at an end it stays.
  if (step !== undefined) return at === -1 ? 0 : at + step;
  if (key === "Home") return 0;
  return key === "End" ? count - 1 : undefined;
}

function gridKey(
  current: ConceptGridProps,
  event: React.KeyboardEvent<HTMLElement>,
): boolean {
  const at = current.rows.findIndex((row) => row.key === current.selected);
  const row = current.rows[at];
  const move = MOVES[event.key];
  if (event.altKey && move && row && !current.readOnly) {
    current.onMove(row, move);
    return true;
  }
  const to = goesTo(event.key, at, current.rows.length);
  if (to !== undefined) {
    const next = current.rows[to];
    if (next) current.onSelect(next.key);
    return true;
  }
  const opens = event.key === "ArrowRight" && !!row?.children && !row.expanded;
  const closes = event.key === "ArrowLeft" && !!row?.expanded;
  if (opens || closes) {
    current.onToggle(row);
    return true;
  }
  if (event.key !== "Enter") return false;
  event.currentTarget
    .querySelector<HTMLInputElement>('[aria-selected="true"] input')
    ?.focus();
  return true;
}

/** The handlers the rows are given: the same ones for as long as the table is. */
function useRowHandlers(props: ConceptGridProps): RowHandlers {
  const latest = useRef(props);
  latest.current = props;
  // The column to focus once the row an edit or a click selects is drawn.
  const wanted = useRef<Column>(undefined);
  const handlers = useRef<RowHandlers>(undefined);
  handlers.current ??= {
    select: (key) => latest.current.onSelect(key),
    toggle: (key) => {
      const row = latest.current.rows.find((other) => other.key === key);
      if (row) latest.current.onToggle(row);
    },
    change: (key, patch) => {
      const row = latest.current.rows.find((other) => other.key === key);
      if (row) latest.current.onChange(row, patch);
    },
    want: (column) => {
      wanted.current = latest.current.readOnly ? undefined : column;
    },
    claim: (column, input) => {
      if (wanted.current !== column || !input) return;
      wanted.current = undefined;
      input.focus();
      input.select();
    },
    key: (key, column, event) =>
      rowKey(latest.current, wanted, key, column, event),
  };
  return handlers.current;
}

function ColumnHeader({
  className,
  title,
  children,
}: Readonly<{
  className?: string;
  title?: string;
  children: React.ReactNode;
}>) {
  return (
    <div // NOSONAR
      role="columnheader"
      className={className}
      title={title}
    >
      {children}
    </div>
  );
}

/** The names of the columns, which stay in view as the rows scroll. */
function HeaderRow({
  flat,
  columns,
  gridTemplateColumns,
}: Readonly<{
  flat: boolean;
  columns: readonly PropertyDefinition[];
  gridTemplateColumns: string;
}>) {
  return (
    <div // NOSONAR
      role="row"
      aria-rowindex={1}
      style={{ gridTemplateColumns, height: ROW }}
      className="sticky top-0 z-10 grid items-center gap-x-3 border-b border-l-2 border-line border-l-transparent bg-surface-muted px-2 text-xs font-medium uppercase tracking-wide text-ink-muted"
    >
      <ColumnHeader>Code</ColumnHeader>
      <ColumnHeader>Display</ColumnHeader>
      {flat && <ColumnHeader>Under</ColumnHeader>}
      <ColumnHeader>Definition</ColumnHeader>
      {columns.map((column) => (
        <ColumnHeader
          key={column.code}
          className="truncate normal-case"
          title={column.description}
        >
          {column.code}
        </ColumnHeader>
      ))}
    </div>
  );
}

/**
 * The concept table. Arrow keys move through it, and Enter goes into the
 * selected row, where Enter again adds a concept below. Alt with an arrow moves
 * the concept: up and down among its siblings and, from the table, right to
 * under the one above it and left to beside what holds it. The table takes the
 * clicks as it takes the keys: one on a row selects it, and one on its code or
 * its display goes on to edit that.
 */
export function ConceptGrid(props: Readonly<ConceptGridProps>) {
  const { rows, selected, flat, columns, problems, readOnly, focusRef } = props;
  const { isRetired } = props;
  const latest = useRef(props);
  latest.current = props;
  const handlers = useRowHandlers(props);
  const grid = useId();
  const index = rows.findIndex((row) => row.key === selected);
  const view = useWindow(rows.length, ROW, ROW);
  // The table ends where the window does, with room for the line under it.
  const [fill, height] = useRemaining(72);
  const { ref: scroller, show } = view;
  const container = useCallback(
    (element: HTMLDivElement | null) => {
      scroller.current = element;
      fill(element);
    },
    [scroller, fill],
  );

  // The selected row is brought into view when another row is selected, not
  // when rows are added or taken away above it: it is where the reader left it.
  const shownAt = useRef(index);
  shownAt.current = index;
  useEffect(() => {
    if (shownAt.current >= 0) show(shownAt.current);
  }, [selected, show]);

  useEffect(() => {
    if (focusRef) focusRef.current = handlers.want;
  }, [focusRef, handlers]);

  const onKeyDown = useCallback((event: React.KeyboardEvent<HTMLElement>) => {
    // The inputs of the selected row handle their own keys.
    if (event.target !== event.currentTarget) return;
    if (gridKey(latest.current, event)) event.preventDefault();
  }, []);

  // What a row's own controls do with a click (open or close it, type in it)
  // they keep to themselves.
  const onClick = useCallback(
    (event: React.MouseEvent<HTMLElement>) => {
      const target = event.target as Element;
      const key = target.closest<HTMLElement>("[data-row]")?.dataset.row;
      if (key === undefined) return;
      const column =
        target.closest<HTMLElement>("[data-column]")?.dataset.column;
      if (column) handlers.want(column as Column);
      handlers.select(key);
    },
    [handlers],
  );

  const gridTemplateColumns = template(flat, columns.length);
  return (
    <div
      ref={container}
      onScroll={view.onScroll}
      role="treegrid"
      aria-label="Concepts"
      aria-rowcount={rows.length + 1}
      // While the table has the focus, this is the row its keys act on.
      aria-activedescendant={
        index >= view.start && index < view.end
          ? `${grid}-${selected}`
          : undefined
      }
      tabIndex={0}
      onKeyDown={onKeyDown}
      onClick={onClick}
      style={{ maxHeight: height ?? "calc(100vh - 18rem)" }}
      className="min-h-40 overflow-auto rounded-md border border-line bg-surface focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
    >
      <div style={{ minWidth: `${(flat ? 38 : 31) + 6 * columns.length}rem` }}>
        <HeaderRow
          flat={flat}
          columns={columns}
          gridTemplateColumns={gridTemplateColumns}
        />
        <div style={{ height: view.before }} />
        {rows.slice(view.start, view.end).map((row, at) => (
          <MemoRow
            key={row.key}
            id={`${grid}-${row.key}`}
            index={view.start + at + 2}
            retired={isRetired?.(row.concept) ?? false}
            row={row}
            selected={row.key === selected}
            flat={flat}
            columns={columns}
            problems={problems.get(row.key)}
            editable={!readOnly}
            gridTemplateColumns={gridTemplateColumns}
            handlers={handlers}
          />
        ))}
        <div style={{ height: view.after }} />
        {rows.length === 0 && (
          <div className="px-3 py-6 text-center text-sm text-ink-muted">
            No concept to show.
          </div>
        )}
      </div>
    </div>
  );
}
