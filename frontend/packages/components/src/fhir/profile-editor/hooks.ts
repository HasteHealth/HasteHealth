/** What the profile editor loads and asks of a server while a profile is edited. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  ExampleOutcome,
  ProfileExample,
  ValidateResource,
  runExamples,
} from "./examples";
import {
  type RowOptions,
  awaitsDefinitions,
  buildRows,
  generateSnapshot,
  holderId,
  isSlice,
  lintProfile,
  snapshotIsStale,
  snapshotOf,
  storedSnapshot,
  withIds,
  withoutVersion,
} from "./model";
import type {
  Definitions,
  Element,
  Generated,
  Problem,
  Profile,
  Row,
} from "./types";

/** Finds the StructureDefinition at a canonical URL, if there is one. */
export type ResolveDefinition = (
  canonical: string,
) => Promise<Profile | undefined>;

export interface LoadedDefinitions {
  definitions: Definitions;
  /** Changes whenever a definition arrives, for memoizing what reads them. */
  revision: number;
  /** Asks for definitions that are not loaded; ones already asked for are skipped. */
  request: (canonicals: readonly string[]) => void;
  /** The canonicals that could not be found. */
  unavailable: ReadonlySet<string>;
  /** Something asked for has not arrived yet. */
  loading: boolean;
}

/**
 * The StructureDefinitions a profile is built from (its base, the types of its
 * elements, the extensions and profiles it names), loaded as they are needed.
 */
export function useDefinitions(
  resolve: ResolveDefinition | undefined,
): LoadedDefinitions {
  const loaded = useRef(new Map<string, Profile>());
  const asked = useRef(new Set<string>());
  const [revision, setRevision] = useState(0);
  const [unavailable, setUnavailable] = useState<ReadonlySet<string>>(
    new Set(),
  );
  const [waiting, setWaiting] = useState(0);
  const resolver = useRef(resolve);
  resolver.current = resolve;

  const request = useCallback((canonicals: readonly string[]) => {
    for (const canonical of canonicals) {
      const url = withoutVersion(canonical);
      if (asked.current.has(url) || !resolver.current) continue;
      asked.current.add(url);
      setWaiting((count) => count + 1);
      resolver
        .current(url)
        .catch(() => undefined)
        .then((definition) => {
          if (definition?.snapshot?.element || definition?.differential) {
            loaded.current.set(url, {
              ...definition,
              snapshot: definition.snapshot && {
                element: withIds(definition.snapshot.element),
              },
            });
            setRevision((current) => current + 1);
          } else {
            setUnavailable((current) => new Set([...current, url]));
          }
          setWaiting((count) => count - 1);
        });
    }
  }, []);

  const definitions = useMemo<Definitions>(
    () => ({ get: (url) => loaded.current.get(withoutVersion(url)) }),
    [],
  );

  return { definitions, revision, request, unavailable, loading: waiting > 0 };
}

/** What the server says of the examples against the draft. */
export interface ValidationState {
  /** The outcome of each example, by its id; empty until the first answer. */
  outcomes: Record<string, ExampleOutcome>;
  /** A validation is under way, or waiting for typing to pause. */
  running: boolean;
}

/**
 * Validates `examples` against `draft` whenever either changes, once typing has
 * paused for `delay` milliseconds. Earlier answers stay until newer ones arrive;
 * an answer for an older draft is dropped.
 */
export function useValidation(
  draft: Profile | undefined,
  examples: readonly ProfileExample[],
  validate: ValidateResource | undefined,
  delay = 500,
): ValidationState {
  const [state, setState] = useState<ValidationState>({
    outcomes: {},
    running: false,
  });
  const latest = useRef(0);
  const call = useRef(validate);
  call.current = validate;
  const enabled =
    validate !== undefined && draft !== undefined && examples.length > 0;

  // The caller keeps `draft` and `examples` the same objects until they change.
  useEffect(() => {
    if (!enabled) {
      setState({ outcomes: {}, running: false });
      return undefined;
    }
    const run = ++latest.current;
    setState((current) => ({ ...current, running: true }));
    const timer = setTimeout(() => {
      const validator = call.current;
      if (!validator || !draft) return;
      runExamples(draft, examples, validator)
        .then((outcomes) => {
          if (run === latest.current) setState({ outcomes, running: false });
        })
        .catch(() => {
          if (run === latest.current) {
            setState((current) => ({ ...current, running: false }));
          }
        });
    }, delay);
    return () => clearTimeout(timer);
  }, [draft, examples, enabled, delay]);

  return state;
}

/** A profile's snapshot as the editor works it out, and what it is made from. */
export interface Snapshot {
  /**
   * The profile constrains a type and is edited. The definition of a type is
   * only shown, as its snapshot has it: its differential adds elements where a
   * profile's constrains them.
   */
  constraint: boolean;
  /** The snapshot of what the profile derives from, once it is loaded. */
  base: Element[] | undefined;
  /** What the profile derives from, while that is not loaded. */
  baseMissing: string | undefined;
  differential: Element[];
  generated: Generated | undefined;
}

/**
 * The snapshot of `profile`, generated from its base and its differential, and
 * again as the definitions it needs arrive.
 */
export function useSnapshot(
  profile: Profile,
  { definitions, revision, request }: LoadedDefinitions,
): Snapshot {
  const constraint = profile.derivation === "constraint";
  const baseUrl = constraint ? profile.baseDefinition : undefined;
  const found = useMemo(
    () => (baseUrl ? snapshotOf(baseUrl, definitions) : undefined),
    // `revision` stands for what `definitions` holds.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [baseUrl, definitions, revision],
  );
  const base =
    found && "elements" in found && found.elements.length > 0
      ? found.elements
      : undefined;
  const baseMissing = found && "missing" in found ? found.missing : undefined;

  const differential = useMemo(
    () => withIds(profile.differential?.element ?? []),
    [profile.differential],
  );
  const generated = useMemo(
    () => {
      if (!constraint) return storedSnapshot(profile);
      return base
        ? generateSnapshot(base, differential, definitions)
        : undefined;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [constraint, profile, base, differential, definitions, revision],
  );

  const missing = generated?.missing;
  const wanted = generated?.wanted;
  useEffect(() => {
    if (baseMissing) request([baseMissing]);
    if (missing?.length) request(missing);
    if (wanted?.length) request(wanted);
  }, [baseMissing, missing, wanted, request]);

  return { constraint, base, baseMissing, differential, generated };
}

/** How many edits the editor takes back. */
const STEPS = 100;
/** Edits of one thing this close together, in milliseconds, are one step. */
const TYPING = 1000;

interface Steps {
  past: Profile[];
  future: Profile[];
  /** What the last edit was of and when, for the next of the same to join it. */
  last?: { of: string; at: number };
}

const NO_STEPS: Steps = { past: [], future: [] };

/** A profile to go back to: its snapshot is made again from what it says. */
function kept(profile: Profile): Profile {
  const { snapshot: _, ...rest } = profile;
  return rest as Profile;
}

export interface History {
  /**
   * Hands the host an edit, keeping what it replaces to go back to. Edits of
   * the same thing (`of`) that follow each other closely, as typing does, are
   * one step.
   */
  change: (next: Profile, of?: string) => void;
  /** Left out when there is nothing to take back, or to do again. */
  undo?: () => void;
  redo?: () => void;
}

/**
 * The profile as it was before each edit made here. The host holds the profile,
 * so taking an edit back is handing it the profile from before; taking them all
 * back hands it the profile it gave, snapshot and all. `mark` is told whether
 * the profile is one edited here.
 */
export function useHistory(
  profile: Profile,
  emit: (profile: Profile) => void,
  mark: (edited: boolean) => void,
): History {
  const [steps, setSteps] = useState(NO_STEPS);
  const identity = profile.id ?? "";
  // Another profile has its own.
  useEffect(() => setSteps(NO_STEPS), [identity]);

  const change = useCallback(
    (next: Profile, of?: string) => {
      const at = Date.now();
      setSteps(({ past, last }) => {
        const joins =
          of !== undefined && last?.of === of && at - last.at < TYPING;
        return {
          past: joins
            ? past
            : [
                ...past.slice(1 - STEPS),
                past.length === 0 ? profile : kept(profile),
              ],
          future: [],
          last: of === undefined ? undefined : { of, at },
        };
      });
      mark(true);
      emit(next);
    },
    [emit, mark, profile],
  );
  const { past, future } = steps;
  const undo = useCallback(() => {
    setSteps({ past: past.slice(0, -1), future: [kept(profile), ...future] });
    mark(past.length > 1);
    emit(past[past.length - 1]);
  }, [emit, future, mark, past, profile]);
  const redo = useCallback(() => {
    setSteps({
      past: [...past, past.length === 0 ? profile : kept(profile)],
      future: future.slice(1),
    });
    mark(true);
    emit(future[0]);
  }, [emit, future, mark, past, profile]);
  return {
    change,
    undo: past.length > 0 ? undo : undefined,
    redo: future.length > 0 ? redo : undefined,
  };
}

/**
 * Keeps the stored snapshot of a profile edited here as generated: it is written
 * when the profile has none, and when a definition an edit needed arrives after
 * the edit. It is written once the definitions it is made from have arrived, or
 * are known to be `unavailable`: one written before the definition of an
 * extension would describe the extension's slice without it, and stay so. A
 * stored snapshot is otherwise left as it is until the profile is
 * edited here, unless it leaves out what the differential says: a profile whose
 * differential was changed as JSON would be saved, and validated against, as it
 * was before. Returns what marks the profile as edited here, or as not: another
 * profile shown in the same editor keeps its snapshot until it is edited too.
 */
export function useSnapshotWriter(
  profile: Profile,
  generated: Generated | undefined,
  enabled: boolean,
  onChange: (profile: Profile) => void,
  unavailable: ReadonlySet<string>,
): (edited: boolean) => void {
  const edited = useRef<string>(undefined);
  const identity = profile.id ?? "";
  useEffect(() => {
    if (!enabled || !generated) return;
    if (awaitsDefinitions(generated, unavailable)) return;
    const stored = profile.snapshot?.element;
    if (
      stored &&
      edited.current !== identity &&
      !snapshotIsStale(profile, generated)
    ) {
      return;
    }
    if (JSON.stringify(stored) === JSON.stringify(generated.elements)) return;
    onChange({ ...profile, snapshot: { element: generated.elements } });
  }, [profile, generated, enabled, onChange, identity, unavailable]);
  return useCallback(
    (on: boolean) => {
      edited.current = on ? identity : undefined;
    },
    [identity],
  );
}

/** The profile's problems, and the same by the id of the element each is about. */
export function useProblems(
  profile: Profile,
  generated: Generated | undefined,
  resources: ReadonlySet<string>,
): { problems: Problem[]; byElement: ReadonlyMap<string, Problem[]> } {
  return useMemo(() => {
    const problems = lintProfile(profile, generated, resources);
    const byElement = new Map<string, Problem[]>();
    for (const problem of problems) {
      if (!problem.element) continue;
      byElement.set(problem.element, [
        ...(byElement.get(problem.element) ?? []),
        problem,
      ]);
    }
    return { problems, byElement };
  }, [profile, generated, resources]);
}

export type Show = NonNullable<RowOptions["show"]>;

/** The element tree: its rows, which are open, and the one selected. */
export interface Tree {
  rows: Row[];
  /** The key of the selected row. */
  selected: string | undefined;
  select: (key: string) => void;
  toggle: (row: Row) => void;
  collapse: () => void;
  /** Shows the element `id`: opens what holds it, drops the filter, selects it. */
  reveal: (id: string) => void;
  show: Show;
  setShow: (show: Show) => void;
  query: string;
  setQuery: (query: string) => void;
}

const NO_ROWS: { rows: Row[]; missing: string[] } = { rows: [], missing: [] };

export function useTree(
  profileId: string | undefined,
  generated: Generated | undefined,
  { definitions, revision, request, unavailable }: LoadedDefinitions,
): Tree {
  const root = generated?.elements[0]?.id;
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [selected, setSelected] = useState<string>();
  const [show, setShow] = useState<Show>("all");
  const [query, setQuery] = useState("");

  // Another profile starts with its root open and selected. A profile saved for
  // the first time gets its id then, and is still the one being edited.
  const shown = useRef<{ root?: string; id?: string }>({});
  useEffect(() => {
    if (!root) return;
    const was = shown.current;
    shown.current = { root, id: profileId };
    if (was.root === root && (was.id === undefined || was.id === profileId)) {
      return;
    }
    setExpanded(new Set([root]));
    setSelected(root);
  }, [root, profileId]);

  const { rows, missing } = useMemo(
    () =>
      generated
        ? buildRows(generated, definitions, {
            expanded,
            show,
            query,
            unavailable,
          })
        : NO_ROWS,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [generated, definitions, revision, expanded, show, query, unavailable],
  );
  useEffect(() => {
    if (missing.length > 0) request(missing);
  }, [missing, request]);

  const reveal = useCallback((id: string) => {
    setExpanded((current) => {
      const next = new Set(current);
      let child = id;
      for (
        let holder = holderId(id);
        holder !== undefined;
        holder = holderId(holder)
      ) {
        next.add(holder);
        // The children of a sliced element are under its "All slices" row;
        // its slices are beside that row.
        if (!isSlice(child)) next.add(`${holder}#common`);
        child = holder;
      }
      return next;
    });
    setShow("all");
    setQuery("");
    setSelected(id);
  }, []);

  const toggle = useCallback(
    (row: Row) =>
      setExpanded((current) => {
        const next = new Set(current);
        if (row.expanded) next.delete(row.key);
        else next.add(row.key);
        return next;
      }),
    [],
  );
  const collapse = useCallback(
    () => setExpanded(new Set(root ? [root] : [])),
    [root],
  );

  return {
    rows,
    selected,
    select: setSelected,
    toggle,
    collapse,
    reveal,
    show,
    setShow,
    query,
    setQuery,
  };
}
