import {
  ArrowUturnLeftIcon,
  ArrowUturnRightIcon,
  MagnifyingGlassIcon,
} from "@heroicons/react/20/solid";
import React, { useCallback, useMemo, useState } from "react";

import type { StructureDefinition } from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION } from "@haste-health/fhir-types/versions";

import { Loading } from "../../base";
import { Editing, EditingProvider, LookupProvider } from "./controls";
import { DetailsPane } from "./DetailsPane";
import { ElementInspector } from "./ElementInspector";
import { ElementTree } from "./ElementTree";
import {
  ExampleOutcome,
  ProfileExample,
  ValidateResource,
  draftOf,
} from "./examples";
import {
  History,
  LoadedDefinitions,
  ResolveDefinition,
  Snapshot,
  Tree,
  useDefinitions,
  useHistory,
  useProblems,
  useSnapshot,
  useSnapshotWriter,
  useTree,
  useValidation,
} from "./hooks";
import { constrain, isSlice, withDifferential, isOfResource } from "./model";
import { HTTPClient, useServer, useTypeNames } from "./server";
import { TestPane } from "./TestPane";
import type { Element, Generated, Problem, Profile, Row } from "./types";
import {
  AddButton,
  IconButton,
  Note,
  PaneTabs,
  Pill,
  Segmented,
  TextInput,
} from "./ui";

export interface ProfileEditorProps {
  /** The profile as edited. */
  profile: StructureDefinition;
  /** Called with the profile on every edit. Saving is the host's. */
  onChange: (profile: StructureDefinition) => void;
  /**
   * The server the profile is for: it holds the definitions the profile is built
   * from and validates the test data. Without one, pass `resolve`.
   */
  client?: HTTPClient;
  /** The FHIR version of the project the profile is for. */
  fhirVersion: FHIR_VERSION;
  readOnly?: boolean;
  /**
   * The test data, when the host keeps it (to persist it, say). Left out, the
   * editor keeps it while it is mounted.
   */
  examples?: readonly ProfileExample[];
  onExamplesChange?: (examples: ProfileExample[]) => void;
  /** Finds definitions in place of `client`'s search. */
  resolve?: ResolveDefinition;
  /** Validates the test data in place of `client`'s `$validate-resource`. */
  validate?: ValidateResource;
}

const SHOW = [
  { value: "all", label: "All" },
  { value: "constrained", label: "Constrained" },
  { value: "mustSupport", label: "Must support" },
] as const;

type Pane = "element" | "profile" | "tests";

const count = (elements: readonly Element[], of: (e: Element) => boolean) =>
  elements.filter(of).length;

/** The profile's name, what it is a profile of, and how much it constrains. */
function Header({
  profile,
  constraint,
  generated,
  loading,
}: Readonly<{
  profile: Profile;
  constraint: boolean;
  generated: Generated | undefined;
  loading: boolean;
}>) {
  const slices = count(generated?.elements ?? [], (element) =>
    isSlice(element.id as string),
  );
  const mustSupport = count(
    generated?.elements ?? [],
    (element) => element.mustSupport === true,
  );
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
      <h2 className="text-base font-semibold text-ink">
        {profile.title ?? profile.name ?? "Profile"}
      </h2>
      <span className="text-sm text-ink-muted">
        {constraint ? "Profile of" : "Definition of"}{" "}
        <span className="font-mono text-ink-body">{profile.type}</span>
      </span>
      {profile.status && <Pill>{profile.status}</Pill>}
      {generated && (
        <span className="text-xs text-ink-muted">
          {generated.constrained.size} constrained · {mustSupport} must support
          · {slices} {slices === 1 ? "slice" : "slices"}
        </span>
      )}
      {loading && <Loading className="h-4 w-4" />}
    </div>
  );
}

/** Why the profile is not edited, or has no elements to show. */
function Notices({
  constraint,
  baseMissing,
  unavailable,
  hasServer,
}: Readonly<{
  constraint: boolean;
  baseMissing: string | undefined;
  unavailable: boolean;
  hasServer: boolean;
}>) {
  if (!constraint) {
    return (
      <Note>
        This StructureDefinition defines a type rather than constraining one
        (its derivation is not <span className="font-mono">constraint</span>),
        so it is shown here but not edited.
      </Note>
    );
  }
  if (baseMissing && unavailable) {
    return (
      <Note tone="error">
        The definition this profile derives from,{" "}
        <span className="font-mono">{baseMissing}</span>, is not in this
        project. Install the package that holds it, or change what the profile
        derives from under Details.
      </Note>
    );
  }
  if (baseMissing && !hasServer) {
    return (
      <Note tone="warning">
        There is no server to read the base definition from.
      </Note>
    );
  }
  return null;
}

/** The profile's problems, each leading to the element it is about. */
function Problems({
  problems,
  onElement,
}: Readonly<{
  problems: readonly Problem[];
  onElement: (id: string) => void;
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
            // Two elements, or two invariants of one, may have the same problem.
            // eslint-disable-next-line react/no-array-index-key
            key={index}
            className="flex items-baseline gap-2"
          >
            <Pill tone={problem.severity === "error" ? "error" : "warning"}>
              {problem.severity}
            </Pill>
            {problem.element && (
              <button
                type="button"
                onClick={() => onElement(problem.element as string)}
                className="font-mono font-medium text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
              >
                {problem.element}
              </button>
            )}
            <span className="text-ink-body">{problem.message}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}

/** Which elements the tree shows, and taking an edit back. */
function Toolbar({
  tree,
  history,
}: Readonly<{ tree: Tree; history?: History }>) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <div className="relative min-w-40 flex-1">
        <MagnifyingGlassIcon className="pointer-events-none absolute left-2 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-subtle" />
        <TextInput
          aria-label="Find an element"
          placeholder="Find an element"
          value={tree.query}
          onChange={(event) => tree.setQuery(event.target.value)}
          className="w-full pl-7"
        />
      </div>
      <Segmented
        ariaLabel="Which elements to show"
        value={tree.show}
        options={SHOW}
        onChange={tree.setShow}
      />
      <AddButton onClick={tree.collapse}>Collapse all</AddButton>
      {history && (
        <div className="flex items-center">
          <IconButton
            label="Undo"
            disabled={!history.undo}
            onClick={() => history.undo?.()}
          >
            <ArrowUturnLeftIcon className="h-4 w-4" />
          </IconButton>
          <IconButton
            label="Redo"
            disabled={!history.redo}
            onClick={() => history.redo?.()}
          >
            <ArrowUturnRightIcon className="h-4 w-4" />
          </IconButton>
        </div>
      )}
    </div>
  );
}

/** Whether a key is typed into a field, which takes back its own typing. */
function typedInto(target: EventTarget): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))
  );
}

/** How many examples there are or, once they are validated, how many pass. */
function ExamplesBadge({
  examples,
  outcomes,
}: Readonly<{ examples: number; outcomes: readonly ExampleOutcome[] }>) {
  if (outcomes.length === 0) return <Pill tone="neutral">{examples}</Pill>;
  const passing = outcomes.filter(
    (outcome) => outcome.status === "pass",
  ).length;
  return (
    <Pill tone={passing < outcomes.length ? "error" : "success"}>
      {passing}/{outcomes.length}
    </Pill>
  );
}

/** What the selected row's inspector edits through. */
function useEditing(
  profile: Profile,
  { differential, generated }: Snapshot,
  tree: Tree,
  options: Pick<Editing, "readOnly" | "fhirVersion" | "apply" | "select">,
  { definitions, request, revision }: LoadedDefinitions,
): Editing | undefined {
  const { readOnly, fhirVersion, apply, select } = options;
  const row = tree.rows.find((candidate) => candidate.key === tree.selected);
  const keyPrefix = (profile.id ?? profile.name ?? "inv").toLowerCase();
  return useMemo(() => {
    if (!row || !generated) return undefined;
    const index = generated.constrained.get(row.id);
    return {
      row,
      element: row.element,
      inherited: row.inherited,
      stated: index === undefined ? undefined : differential[index],
      differential,
      generated,
      definitions,
      request,
      readOnly,
      fhirVersion,
      keyPrefix,
      set: (patch) =>
        apply(
          constrain(differential, generated, row.element, patch),
          undefined,
          // Typing into one field of the element is one edit to take back.
          `${row.id}:${Object.keys(patch).join()}`,
        ),
      apply,
      select,
    };
  }, [
    row,
    generated,
    differential,
    definitions,
    request,
    // Stands for what `definitions` holds: a section may wait on one.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    revision,
    readOnly,
    fhirVersion,
    keyPrefix,
    apply,
    select,
  ]);
}

/**
 * An editor for a profile: a StructureDefinition that constrains a resource or a
 * data type. On one side the elements as a tree, the ones the profile constrains
 * standing out from the ones it inherits; on the other what the profile says of
 * the selected element, the profile's own details, and its test data, which the
 * server validates against the profile as it is edited.
 *
 * Every edit changes the differential; the snapshot is generated from the base
 * definition again and written with it.
 */
export function ProfileEditor({
  profile: given,
  onChange: emit,
  client,
  fhirVersion,
  readOnly: givenReadOnly = false,
  examples: givenExamples,
  onExamplesChange,
  resolve: givenResolve,
  validate: givenValidate,
}: Readonly<ProfileEditorProps>) {
  const profile = given as unknown as Profile;
  const onChange = useCallback(
    (next: Profile) => emit(next as unknown as StructureDefinition),
    [emit],
  );

  const server = useServer(client, fhirVersion, {
    resolve: givenResolve,
    validate: givenValidate,
  });
  const loaded = useDefinitions(server.resolve);
  const snapshot = useSnapshot(profile, loaded);
  const { constraint, base, baseMissing, generated } = snapshot;
  const editable = !givenReadOnly && constraint;
  const markEdited = useSnapshotWriter(
    profile,
    generated,
    editable,
    onChange,
    loaded.unavailable,
  );
  const history = useHistory(profile, onChange, markEdited);
  const { change } = history;

  const tree = useTree(profile.id, generated, loaded);
  const [pane, setPane] = useState<Pane>("element");
  const types = useTypeNames(fhirVersion);
  const { problems, byElement } = useProblems(
    profile,
    generated,
    types.resources,
  );

  const { reveal: show } = tree;
  const reveal = useCallback(
    (id: string) => {
      show(id);
      setPane("element");
    },
    [show],
  );

  const { definitions } = loaded;
  const apply = useCallback(
    (next: Element[], select?: string, of?: string) => {
      if (!base) return;
      change(withDifferential(profile, base, next, definitions).profile, of);
      // What an edit makes (a slice, say) may be under a row that is closed.
      if (select) reveal(select);
    },
    [base, definitions, change, profile, reveal],
  );
  const { differential } = snapshot;
  const toggleSupport = useCallback(
    (row: Row) => {
      if (!generated) return;
      apply(
        constrain(differential, generated, row.element, {
          mustSupport: row.element.mustSupport === true ? undefined : true,
        }),
      );
    },
    [apply, differential, generated],
  );
  const editing = useEditing(
    profile,
    snapshot,
    tree,
    { readOnly: !editable || !generated, fhirVersion, apply, select: reveal },
    loaded,
  );

  // The test data.
  const [ownExamples, setOwnExamples] = useState<ProfileExample[]>([]);
  const examples = givenExamples ?? ownExamples;
  const setExamples = (next: ProfileExample[]) => {
    setOwnExamples(next);
    onExamplesChange?.(next);
  };
  const [example, setExample] = useState<string>();
  // Test data is a resource, so the definition of an extension or of a data
  // type has none to be validated with.
  const ofResource = isOfResource(profile, types.resources);
  const draft = useMemo(
    () =>
      generated && constraint && ofResource
        ? draftOf(profile, generated)
        : undefined,
    [profile, generated, constraint, ofResource],
  );
  const validation = useValidation(draft, examples, server.validate);

  const unavailable =
    baseMissing !== undefined && loaded.unavailable.has(baseMissing);
  // The base is on its way.
  const waiting =
    baseMissing !== undefined && !unavailable && server.resolve !== undefined;

  return (
    <LookupProvider value={server.lookup}>
      {/* Side by side when the editor itself is wide enough, whatever the window is. */}
      {/* eslint-disable-next-line jsx-a11y/no-static-element-interactions */}
      <div
        className="@container flex min-h-0 flex-1 flex-col gap-3"
        onKeyDown={(event) => {
          if (!editable || typedInto(event.target)) return;
          if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
          const key = event.key.toLowerCase();
          const undo = key === "z" && !event.shiftKey;
          const redo = key === "y" || (key === "z" && event.shiftKey);
          const step = (undo && history.undo) || (redo && history.redo);
          if (!step) return;
          event.preventDefault();
          step();
        }}
      >
        <Header
          profile={profile}
          constraint={constraint}
          generated={generated}
          loading={loaded.loading}
        />
        <Notices
          constraint={constraint}
          baseMissing={baseMissing}
          unavailable={unavailable}
          hasServer={server.resolve !== undefined}
        />
        <Problems problems={problems} onElement={reveal} />

        <div className="grid grid-cols-1 items-start gap-4 @5xl:grid-cols-[minmax(0,3fr)_minmax(24rem,2fr)]">
          <div className="flex min-w-0 flex-col gap-2">
            <Toolbar tree={tree} history={editable ? history : undefined} />
            {generated && (
              <div className="overflow-auto @5xl:max-h-[calc(100vh-16rem)]">
                <ElementTree
                  rows={tree.rows}
                  selected={tree.selected}
                  onSelect={(row) => {
                    tree.select(row.key);
                    setPane("element");
                  }}
                  onToggle={tree.toggle}
                  problems={byElement}
                  onSupport={editable ? toggleSupport : undefined}
                />
              </div>
            )}
            {generated && editable && (
              <p className="text-xs text-ink-muted">
                Select an element to constrain it. In the tree, ↑ and ↓ go from
                element to element, → and ← open and close one, and S flags it
                as must support. Ctrl+Z, or ⌘Z, takes an edit back.
              </p>
            )}
            {!generated && waiting && (
              <div className="flex justify-center py-12">
                <Loading />
              </div>
            )}
          </div>

          {/* What is said of the selection stays in view while the tree scrolls. */}
          <div className="flex min-w-0 flex-col gap-3 self-start rounded-md border border-line bg-surface-muted p-3 @5xl:sticky @5xl:top-0 @5xl:max-h-[calc(100vh-13rem)] @5xl:overflow-auto">
            <PaneTabs
              selected={pane}
              onSelect={setPane}
              tabs={[
                { id: "element", label: "Element" },
                { id: "profile", label: "Details" },
                {
                  id: "tests",
                  label: "Test data",
                  badge: examples.length > 0 && (
                    <ExamplesBadge
                      examples={examples.length}
                      outcomes={Object.values(validation.outcomes)}
                    />
                  ),
                },
              ]}
            />
            {pane === "element" && editing && (
              <EditingProvider value={editing}>
                <ElementInspector
                  problems={byElement.get(editing.row.id) ?? []}
                />
              </EditingProvider>
            )}
            {pane === "element" && !editing && (
              <p className="text-sm text-ink-muted">
                Select an element to see what the profile says of it.
              </p>
            )}
            {pane === "profile" && (
              <DetailsPane
                // Another profile, or another type, starts the fields again.
                key={`${profile.id}:${profile.type}:${profile.baseDefinition}`}
                profile={profile}
                onChange={(next) => {
                  // What the details change of the differential (the fixed URL
                  // of an extension) is applied as any other edit is.
                  const stated = next.differential?.element;
                  const same =
                    next.baseDefinition === profile.baseDefinition &&
                    next.type === profile.type;
                  change(
                    base &&
                      same &&
                      stated &&
                      stated !== profile.differential?.element
                      ? withDifferential(next, base, stated, definitions)
                          .profile
                      : next,
                    // Typing in its fields is one step to take back.
                    same ? "details" : undefined,
                  );
                }}
                readOnly={!editable}
                types={types}
                constrained={
                  [...(generated?.constrained.keys() ?? [])].filter((id) =>
                    id.includes("."),
                  ).length
                }
              />
            )}
            {pane === "tests" && (
              <TestPane
                type={profile.type ?? "Patient"}
                examples={examples}
                onChange={setExamples}
                validation={validation}
                available={server.validate !== undefined && draft !== undefined}
                ofResource={ofResource}
                selected={example}
                onSelect={setExample}
                onElement={reveal}
                load={server.load}
              />
            )}
          </div>
        </div>
      </div>
    </LookupProvider>
  );
}
