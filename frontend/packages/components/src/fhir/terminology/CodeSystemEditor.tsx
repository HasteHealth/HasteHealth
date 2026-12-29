import { MagnifyingGlassIcon } from "@heroicons/react/20/solid";
import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import type { CodeSystem as FHIRCodeSystem } from "@haste-health/fhir-types/r4/types";

import { CodeSystemDetails, PropertiesPane } from "./CodeSystemPanes";
import {
  type ConceptRow,
  type Edit,
  type Path,
  addConcept,
  addProperty,
  allExpanded,
  codeOf,
  conceptRows,
  countConcepts,
  hierarchyProperty,
  importConcepts,
  indentConcept,
  canRetire,
  isRetired,
  keyOf,
  lintCodeSystem,
  moveConcept,
  outdentConcept,
  pathOf,
  placeOf,
  removeConcept,
  reopened,
  retireConcept,
  revealed,
  sameCode,
  setConcept,
  walk,
} from "./codeSystem";
import { ConceptGrid, type Move } from "./ConceptGrid";
import { ConceptInspector } from "./ConceptInspector";
import { ImportPanel } from "./ImportPanel";
import type { ImportedRow } from "./import";
import type {
  CodeSystem,
  Concept,
  Problem,
  PropertyDefinition,
  PropertyType,
} from "./types";
import {
  AddButton,
  Checkbox,
  Column,
  Header,
  Note,
  PaneTabs,
  Pill,
  ProblemList,
  Segmented,
  TextInput,
} from "./ui";

export interface CodeSystemEditorProps {
  /** The code system as edited. */
  codeSystem: FHIRCodeSystem;
  /** Called with the code system on every edit. Saving is the host's. */
  onChange: (codeSystem: FHIRCodeSystem) => void;
  readOnly?: boolean;
}

const LAYOUTS = [
  { value: "tree", label: "Tree" },
  { value: "flat", label: "Flat" },
] as const;

type Pane = "concept" | "properties" | "details";

/** The most concepts a code system has to start with every row open. */
const OPEN_UP_TO = 200;

const MOVES: Record<Move, (codeSystem: CodeSystem, path: Path) => Edit> = {
  up: (codeSystem, path) => moveConcept(codeSystem, path, -1),
  down: (codeSystem, path) => moveConcept(codeSystem, path, 1),
  in: indentConcept,
  out: outdentConcept,
};

/** The type of a property a concept has, read from the value it holds. */
function typeOf(codeSystem: CodeSystem, code: string): PropertyType {
  for (const { concept } of walk(codeSystem.concept)) {
    const property = concept.property?.find((one) => one.code === code);
    const key = Object.keys(property ?? {}).find((name) =>
      name.startsWith("value"),
    );
    if (key) {
      const type = key.slice("value".length);
      return (
        type === "Coding" ? type : type.charAt(0).toLowerCase() + type.slice(1)
      ) as PropertyType;
    }
  }
  return "string";
}

/** The problems by what each is about. */
function byPlace(problems: readonly Problem[]) {
  const places = new Map<string, Problem[]>();
  for (const problem of problems) {
    if (problem.at === undefined) continue;
    places.set(problem.at, [...(places.get(problem.at) ?? []), problem]);
  }
  return places;
}

/** The properties to leave out of the table's columns. */
function Columns({
  codes,
  hidden,
  onChange,
}: Readonly<{
  codes: readonly string[];
  hidden: ReadonlySet<string>;
  onChange: (hidden: Set<string>) => void;
}>) {
  if (codes.length === 0) return null;
  return (
    <details className="relative">
      <summary className="cursor-pointer list-none rounded-md border border-dashed border-line-strong px-2.5 py-1 text-xs font-medium text-ink-body hover:border-primary hover:text-primary focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary">
        Columns
      </summary>
      <div className="absolute right-0 z-20 mt-1 flex min-w-44 flex-col gap-1.5 rounded-md border border-line bg-surface p-2 shadow-lg">
        {codes.map((code) => (
          <Checkbox
            key={code}
            label={<span className="font-mono text-xs">{code}</span>}
            checked={!hidden.has(code)}
            onChange={(shown) => {
              const next = new Set(hidden);
              if (shown) next.delete(code);
              else next.add(code);
              onChange(next);
            }}
          />
        ))}
      </div>
    </details>
  );
}

/** The rows open to start with: all of them, in a code system small enough to take in. */
function openAtFirst(codeSystem: CodeSystem): ReadonlySet<string> {
  return countConcepts(codeSystem.concept) <= OPEN_UP_TO
    ? allExpanded(codeSystem.concept)
    : new Set();
}

/** `open` with what holds the concept at `path`, so that it shows. */
function withHolders(open: ReadonlySet<string>, path: Path): Set<string> {
  const next = new Set(open);
  for (let depth = 1; depth < path.length; depth++) {
    next.add(keyOf(path.slice(0, depth)));
  }
  return next;
}

/** `open` with `row` closed if it was open, and open if it was not. */
function toggled(open: ReadonlySet<string>, row: ConceptRow): Set<string> {
  const next = new Set(open);
  if (row.expanded) next.delete(row.key);
  else next.add(row.key);
  return next;
}

/**
 * Calls `startOver` when another resource is shown in the same editor. One
 * saved for the first time gets its id then, and is still the one being edited.
 */
function useStartOver(id: string | undefined, startOver: () => void): void {
  const shown = useRef(id);
  const reset = useRef(startOver);
  reset.current = startOver;
  useEffect(() => {
    const was = shown.current;
    shown.current = id;
    if (was !== undefined && was !== id) reset.current();
  }, [id]);
}

/** What the editor shows of a code system, and the edits that change both. */
function useConcepts(
  codeSystem: CodeSystem,
  onChange: (codeSystem: CodeSystem) => void,
) {
  const [expanded, setExpanded] = useState(() => openAtFirst(codeSystem));
  const [selected, setSelected] = useState<string>();
  const [layout, setLayout] = useState<"tree" | "flat">("tree");
  const [query, setQuery] = useState("");
  const [pane, setPane] = useState<Pane>("concept");
  // Sends the focus to the code of the concept an edit adds.
  const focus = useRef<(column: "code" | "display") => void>(null);

  useStartOver(codeSystem.id, () => {
    setExpanded(new Set());
    setSelected(undefined);
    setQuery("");
  });

  const flat = layout === "flat";
  // The row edited while searching: it stays until something else is searched
  // for or selected, though what was typed into it no longer matches.
  const [edited, setEdited] = useState<string>();
  const keep = edited === selected ? edited : undefined;
  const rows = useMemo(
    () => conceptRows(codeSystem.concept, { expanded, flat, query, keep }),
    [codeSystem.concept, expanded, flat, query, keep],
  );
  const row = rows.find((candidate) => candidate.key === selected);

  /** Shows the concept at `path`: opens what holds it and selects it. */
  const reveal = (path: Path, open: ReadonlySet<string>) => {
    setExpanded(withHolders(open, path));
    setSelected(keyOf(path));
    setPane("concept");
  };

  /** Applies an edit that moves concepts: the open rows follow them. */
  const restructure = (edit: Edit) => {
    const open = reopened(
      codeSystem.concept,
      edit.codeSystem.concept,
      expanded,
    );
    onChange(edit.codeSystem);
    if (edit.selected) reveal(edit.selected, open);
    else {
      setExpanded(open);
      setSelected(undefined);
    }
  };

  const add = (parent: Path, index?: number) => {
    // A new concept would not match what is searched for.
    setQuery("");
    focus.current?.("code");
    restructure(addConcept(codeSystem, parent, index));
  };

  return {
    expanded,
    selected,
    layout,
    setLayout,
    query,
    setQuery: (text: string) => {
      setEdited(undefined);
      setQuery(text);
    },
    pane,
    setPane,
    focus,
    flat,
    rows,
    row,
    add,
    addAfter: (after: ConceptRow | undefined) =>
      after ? add(after.path.slice(0, -1), placeOf(after.path) + 1) : add([]),
    select: (key: string) => {
      setSelected(key);
      setPane("concept");
    },
    toggle: (row: ConceptRow) => setExpanded((open) => toggled(open, row)),
    /** Opens every row, or closes them all when any is open. */
    toggleAll: () =>
      setExpanded(
        expanded.size > 0 ? new Set() : allExpanded(codeSystem.concept),
      ),
    change: (path: Path, patch: Partial<Concept>) => {
      if (query !== "") setEdited(keyOf(path));
      onChange(setConcept(codeSystem, path, patch));
    },
    move: (path: Path, move: Move) =>
      restructure(MOVES[move](codeSystem, path)),
    remove: (path: Path) => restructure(removeConcept(codeSystem, path)),
    retire: (path: Path, retired: boolean) =>
      onChange(retireConcept(codeSystem, path, retired)),
    /** Shows what a problem is about. */
    show: (at: string) => {
      if (at.startsWith("property:")) setPane("properties");
      else {
        setQuery("");
        reveal(pathOf(at), expanded);
      }
    },
    /** Adds pasted rows, under the selected concept when `under` is set. */
    importRows: (imported: readonly ImportedRow[], under: boolean) => {
      const result = importConcepts(
        codeSystem,
        imported,
        under && row ? row.path : [],
      );
      // Rows are added after what is there, so every concept keeps its place;
      // what the rows went under is opened to show them.
      onChange(result.codeSystem);
      const same = sameCode(codeSystem);
      const codes = new Set(imported.map((one) => same(one.code)));
      setExpanded(
        revealed(
          result.codeSystem.concept,
          new Set(
            [...walk(result.codeSystem.concept)]
              .map(({ concept }) => codeOf(concept))
              .filter((code) => codes.has(same(code))),
          ),
          expanded,
        ),
      );
      setQuery("");
    },
  };
}

type Concepts = ReturnType<typeof useConcepts>;

/** Each property once: one defined twice is still one column and one field. */
function distinct(
  definitions: readonly PropertyDefinition[] | undefined,
): PropertyDefinition[] {
  const seen = new Set<string>();
  return (definitions ?? []).filter(
    ({ code }) => code !== "" && !seen.has(code) && seen.add(code),
  );
}

/** How much the code system defines, beside its title. */
function Summary({ codeSystem }: Readonly<{ codeSystem: CodeSystem }>) {
  const total = countConcepts(codeSystem.concept);
  const defined = codeSystem.property?.length ?? 0;
  const partial = codeSystem.content && codeSystem.content !== "complete";
  return (
    <>
      <span className="text-xs text-ink-muted">
        {total} {total === 1 ? "concept" : "concepts"}
        {defined > 0 &&
          ` · ${defined} ${defined === 1 ? "property" : "properties"}`}
      </span>
      {partial && (
        <Pill tone="warning" title="How much of the code system is here">
          {codeSystem.content}
        </Pill>
      )}
    </>
  );
}

/** What is above the table: the search, how it is laid out, and what adds to it. */
function Toolbar({
  concepts,
  nested,
  readOnly,
  onImport,
  children,
}: Readonly<{
  concepts: Concepts;
  /** Concepts hold others, so there are rows to open and close. */
  nested: boolean;
  readOnly: boolean;
  onImport: () => void;
  /** The chooser of the table's columns. */
  children: React.ReactNode;
}>) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <div className="relative min-w-40 flex-1">
        <MagnifyingGlassIcon className="pointer-events-none absolute left-2 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-subtle" />
        <TextInput
          aria-label="Find a concept"
          placeholder="Find by code, display or definition"
          value={concepts.query}
          onChange={(event) => concepts.setQuery(event.target.value)}
          className="w-full pl-7"
        />
      </div>
      <Segmented
        ariaLabel="How the concepts are laid out"
        value={concepts.layout}
        options={LAYOUTS}
        onChange={concepts.setLayout}
      />
      {nested && !concepts.flat && (
        <AddButton onClick={concepts.toggleAll}>
          {concepts.expanded.size > 0 ? "Collapse all" : "Expand all"}
        </AddButton>
      )}
      {children}
      {!readOnly && (
        <>
          <AddButton onClick={onImport}>Import</AddButton>
          <AddButton onClick={() => concepts.addAfter(concepts.row)}>
            Add concept
          </AddButton>
        </>
      )}
    </div>
  );
}

/** What is said of the selected concept, or that none is selected. */
function ConceptPane({
  codeSystem,
  concepts,
  properties,
  problems,
  readOnly,
  onChange,
}: Readonly<{
  codeSystem: CodeSystem;
  concepts: Concepts;
  properties: readonly PropertyDefinition[];
  problems: ReadonlyMap<string, Problem[]>;
  readOnly: boolean;
  onChange: (codeSystem: CodeSystem) => void;
}>) {
  const { row } = concepts;
  if (!row) {
    return (
      <p className="text-sm text-ink-muted">
        {codeSystem.concept?.length
          ? "Select a concept to see what the code system says of it."
          : "The code system defines no concepts yet. Add one, or import them from a spreadsheet."}
      </p>
    );
  }
  return (
    <ConceptInspector
      row={row}
      properties={properties}
      problems={problems.get(row.key) ?? []}
      readOnly={readOnly}
      retired={isRetired(codeSystem, row.concept)}
      retirable={canRetire(codeSystem)}
      onChange={(patch) => concepts.change(row.path, patch)}
      onAddChild={() => concepts.add(row.path)}
      onMove={(move) => concepts.move(row.path, move)}
      onRemove={() => concepts.remove(row.path)}
      onRetire={(retired) => concepts.retire(row.path, retired)}
      onDefine={(code) =>
        onChange(
          addProperty(codeSystem, { code, type: typeOf(codeSystem, code) }),
        )
      }
    />
  );
}

/**
 * An editor for a code system: its concepts as a table that is a tree when
 * concepts hold others, the selected concept's designations and properties
 * beside it, and the properties and details of the code system itself.
 */
export function CodeSystemEditor({
  codeSystem: given,
  onChange: emit,
  readOnly = false,
}: Readonly<CodeSystemEditorProps>) {
  const codeSystem = given as unknown as CodeSystem;
  const onChange = useCallback(
    (next: CodeSystem) => emit(next as unknown as FHIRCodeSystem),
    [emit],
  );
  const concepts = useConcepts(codeSystem, onChange);
  const [hidden, setHidden] = useState<ReadonlySet<string>>(new Set());
  const [importing, setImporting] = useState(false);

  const problems = useMemo(() => lintCodeSystem(codeSystem), [codeSystem]);
  const places = useMemo(() => byPlace(problems), [problems]);
  const properties = useMemo(
    () => distinct(codeSystem.property),
    [codeSystem.property],
  );
  const columns = useMemo(
    () => properties.filter((property) => !hidden.has(property.code)),
    [properties, hidden],
  );
  const known = useMemo(() => {
    const same = sameCode(codeSystem);
    return new Set(
      [...walk(codeSystem.concept)].map((one) => same(codeOf(one.concept))),
    );
    // Which codes are the same is the code system's to say.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [codeSystem.concept, codeSystem.caseSensitive]);
  // Only the properties say whether a concept is still in use.
  const retired = useMemo(
    () => (concept: Concept) => isRetired(codeSystem, concept),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [codeSystem.property],
  );
  const hierarchy = useMemo(
    () => hierarchyProperty(codeSystem),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [codeSystem.property, codeSystem.concept],
  );
  const nested = (codeSystem.concept ?? []).some(
    (concept) => concept.concept?.length,
  );
  const defined = codeSystem.property?.length ?? 0;
  const { row, pane } = concepts;

  return (
    <div className="@container flex min-h-0 flex-1 flex-col gap-3">
      <Header
        title={codeSystem.title ?? codeSystem.name ?? "Code system"}
        kind="Code system"
        status={codeSystem.status}
      >
        <Summary codeSystem={codeSystem} />
      </Header>
      <ProblemList problems={problems} onShow={concepts.show} />

      <div className="grid grid-cols-1 items-start gap-4 @5xl:grid-cols-[minmax(0,3fr)_minmax(24rem,2fr)]">
        <div className="flex min-w-0 flex-col gap-2">
          <Toolbar
            concepts={concepts}
            nested={nested}
            readOnly={readOnly}
            onImport={() => setImporting(true)}
          >
            <Columns
              codes={properties.map((property) => property.code)}
              hidden={hidden}
              onChange={setHidden}
            />
          </Toolbar>
          {importing && (
            <ImportPanel
              title="Import concepts"
              columns="code, display, definition, parent"
              known={known}
              same={sameCode(codeSystem)}
              under={row ? `Put them under ${row.concept.code}` : undefined}
              onClose={() => setImporting(false)}
              onImport={(imported, under) => {
                concepts.importRows(imported, under);
                setImporting(false);
              }}
            />
          )}
          {hierarchy && (
            <Note>
              The concepts are listed one after another: this code system says
              what each is under with its{" "}
              <span className="font-mono">{hierarchy.code}</span> property,
              shown as a column of the table.
            </Note>
          )}
          <ConceptGrid
            rows={concepts.rows}
            selected={concepts.selected}
            flat={concepts.flat}
            columns={columns}
            problems={places}
            readOnly={readOnly}
            isRetired={retired}
            focusRef={concepts.focus}
            onSelect={concepts.select}
            onToggle={concepts.toggle}
            onChange={(changed, patch) => concepts.change(changed.path, patch)}
            onAddAfter={concepts.addAfter}
            onMove={(moved, move) => concepts.move(moved.path, move)}
          />
          {!readOnly && (
            <p className="text-xs text-ink-muted">
              Click a code or a display to change it. In the row, Enter adds a
              concept below, ↑ and ↓ go to the rows beside it, Alt with ↑ or ↓
              moves the concept, and Esc goes back to the table.
            </p>
          )}
        </div>

        {/* What is said of the selection stays in view while the table scrolls. */}
        <Column className="flex flex-col gap-3 self-start rounded-md border border-line bg-surface-muted p-3">
          <PaneTabs
            selected={pane}
            onSelect={concepts.setPane}
            tabs={[
              { id: "concept", label: "Concept" },
              {
                id: "properties",
                label: "Properties",
                badge: defined > 0 && <Pill>{defined}</Pill>,
              },
              { id: "details", label: "Details" },
            ]}
          />
          {pane === "concept" && (
            <ConceptPane
              codeSystem={codeSystem}
              concepts={concepts}
              properties={properties}
              problems={places}
              readOnly={readOnly}
              onChange={onChange}
            />
          )}
          {pane === "properties" && (
            <PropertiesPane
              codeSystem={codeSystem}
              problems={places}
              onChange={onChange}
              readOnly={readOnly}
            />
          )}
          {pane === "details" && (
            <CodeSystemDetails
              codeSystem={codeSystem}
              onChange={onChange}
              readOnly={readOnly}
            />
          )}
        </Column>
      </div>
    </div>
  );
}
