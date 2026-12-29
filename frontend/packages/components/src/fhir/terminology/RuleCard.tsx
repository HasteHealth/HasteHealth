/** One rule of a value set: where its codes come from, and which of them. */
import {
  ArrowDownIcon,
  ArrowUpIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/20/solid";
import React, { useId, useMemo, useRef, useState } from "react";

import { codeOf, countConcepts, sameCode, walk } from "./codeSystem";
import { CanonicalInput, KNOWN_SYSTEMS } from "./controls";
import type { Held, Support } from "./hooks";
import { ImportPanel } from "./ImportPanel";
import type {
  CodeSystem,
  ComposeRule,
  Problem,
  ValueSetConcept,
  ValueSetFilter,
} from "./types";
import {
  AddButton,
  Choice,
  IconButton,
  Note,
  Pill,
  Segmented,
  TextInput,
} from "./ui";
import { ruleKind, withCodes, withKind } from "./valueSet";

const KINDS = [
  { value: "all", label: "All codes" },
  { value: "codes", label: "Selected codes" },
  { value: "filter", label: "Filter" },
] as const;

/** The most suggestions a field offers for what is typed. */
const SUGGESTED = 25;

/** The operators that take a code of the system as their value. */
const TAKES_A_CODE = new Set([
  "is-a",
  "descendent-of",
  "is-not-a",
  "generalizes",
  "child-of",
  "descendent-leaf",
]);

/**
 * What each operator selects, beside its name: the names are FHIR's, and say
 * little to someone who has not met them.
 */
const OPERATORS: Record<string, { says: string; value?: string }> = {
  "=": { says: "the property is the value" },
  "is-a": { says: "the code and all under it", value: "a code" },
  "descendent-of": { says: "all under the code", value: "a code" },
  "is-not-a": { says: "all but the code and those under it", value: "a code" },
  regex: { says: "the property matches the pattern", value: "a pattern" },
  in: {
    says: "the property is one of the values",
    value: "values, with commas",
  },
  "not-in": {
    says: "the property is none of the values",
    value: "values, with commas",
  },
  generalizes: { says: "the code and all above it", value: "a code" },
  exists: {
    says: "the property has a value, or has none",
    value: "true or false",
  },
  "child-of": { says: "directly under the code", value: "a code" },
  "descendent-leaf": {
    says: "under the code, with none under it",
    value: "a code",
  },
};

interface Known {
  /** The display of each code the project holds for the system. */
  displays: ReadonlyMap<string, string | undefined>;
  /** Whether `code` is one of them, in whatever case where the system ignores it. */
  has: (code: string) => boolean;
  /** Every code is here, so one that is not is not a code of the system. */
  complete: boolean;
  /** What a filter can be on: the system's properties and filters. */
  properties: string[];
}

function knownOf(codeSystem: CodeSystem): Known {
  const displays = new Map<string, string | undefined>();
  const same = sameCode(codeSystem);
  const codes = new Set<string>();
  for (const { concept } of walk(codeSystem.concept)) {
    displays.set(codeOf(concept), concept.display);
    codes.add(same(codeOf(concept)));
  }
  return {
    displays,
    has: (code) => codes.has(same(code)),
    complete: codeSystem.content === "complete",
    properties: [
      "concept",
      ...(codeSystem.property ?? []).map((property) => property.code),
      ...(codeSystem.filter ?? []).map((filter) => filter.code),
    ],
  };
}

/** The codes of the system that `typed` is the start of, or is said in. */
function suggestions(known: Known | undefined, typed: string) {
  const text = typed.trim().toLowerCase();
  if (!known || text === "") return [];
  const found: { code: string; display?: string }[] = [];
  for (const [code, display] of known.displays) {
    if (
      code.toLowerCase().includes(text) ||
      (display ?? "").toLowerCase().includes(text)
    ) {
      found.push({ code, display });
      if (found.length === SUGGESTED) break;
    }
  }
  return found;
}

/** A field that adds the code typed into it, offering the system's own. */
function CodeAdder({
  known,
  onAdd,
}: Readonly<{
  known: Known | undefined;
  onAdd: (concept: ValueSetConcept) => void;
}>) {
  const list = useId();
  const [typed, setTyped] = useState("");
  const add = () => {
    const code = typed.trim();
    if (code === "") return;
    // Without a display of its own a code is called what its system calls it.
    onAdd({ code });
    setTyped("");
  };
  return (
    <div className="flex items-center gap-2">
      <TextInput
        mono
        aria-label="A code to add"
        list={list}
        value={typed}
        placeholder={
          known?.displays.size
            ? "Type a code, or what it is called"
            : "A code of the system"
        }
        onChange={(event) => setTyped(event.target.value)}
        onKeyDown={(event) => {
          // Enter that ends a composition is not the end of the code.
          if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
          event.preventDefault();
          add();
        }}
        className="min-w-0 flex-1 placeholder:font-sans"
      />
      <datalist id={list}>
        {suggestions(known, typed).map((concept) => (
          <option key={concept.code} value={concept.code}>
            {concept.display}
          </option>
        ))}
      </datalist>
      <AddButton disabled={typed.trim() === ""} onClick={add}>
        Add code
      </AddButton>
    </div>
  );
}

/** One code a rule lists, and what the value set calls it if not what its system does. */
function CodeRow({
  concept,
  known,
  readOnly,
  onChange,
  onRemove,
}: Readonly<{
  concept: ValueSetConcept;
  known: Known | undefined;
  readOnly: boolean;
  onChange: (concept: ValueSetConcept) => void;
  onRemove: () => void;
}>) {
  const unknown = known?.complete === true && !known.has(concept.code);
  return (
    <div className="flex items-center gap-2 border-b border-line px-2 py-1 last:border-b-0">
      <span
        className="w-32 shrink-0 truncate font-mono text-xs font-medium text-ink"
        title={concept.code}
      >
        {concept.code}
      </span>
      <TextInput
        aria-label={`Display of ${concept.code}`}
        disabled={readOnly}
        value={concept.display ?? ""}
        placeholder={
          known?.displays.get(concept.code) ?? "As the code system calls it"
        }
        onChange={(event) => {
          const { display: _, ...rest } = concept;
          onChange(
            event.target.value
              ? { ...rest, display: event.target.value }
              : rest,
          );
        }}
        className="min-w-0 flex-1"
      />
      {unknown && (
        <Pill
          tone="warning"
          title="The code system this project holds has no such code"
        >
          not in the system
        </Pill>
      )}
      {!readOnly && (
        <IconButton label={`Remove ${concept.code}`} onClick={onRemove}>
          <XMarkIcon className="h-4 w-4" />
        </IconButton>
      )}
    </div>
  );
}

/** The codes a rule lists. */
function Codes({
  rule,
  known,
  readOnly,
  onChange,
}: Readonly<{
  rule: ComposeRule;
  known: Known | undefined;
  readOnly: boolean;
  onChange: (rule: ComposeRule) => void;
}>) {
  const [pasting, setPasting] = useState(false);
  const concepts = rule.concept ?? [];
  const set = (concept: ValueSetConcept[]) =>
    onChange(withKind({ ...rule, concept }, "codes"));
  return (
    <div className="flex flex-col gap-2">
      {concepts.length > 0 && (
        <div className="max-h-72 overflow-auto rounded-md border border-line">
          {concepts.map((concept, index) => (
            <CodeRow
              // A code may be listed twice, which is said as a problem.
              // eslint-disable-next-line react/no-array-index-key
              key={index}
              concept={concept}
              known={known}
              readOnly={readOnly}
              onChange={(next) =>
                set(concepts.map((other, at) => (at === index ? next : other)))
              }
              onRemove={() => set(concepts.filter((_, at) => at !== index))}
            />
          ))}
        </div>
      )}
      {!readOnly && !pasting && (
        <div className="flex items-center gap-2">
          <div className="min-w-0 flex-1">
            <CodeAdder
              known={known}
              onAdd={(concept) => onChange(withCodes(rule, [concept]))}
            />
          </div>
          <AddButton onClick={() => setPasting(true)}>Paste codes</AddButton>
        </div>
      )}
      {pasting && (
        <ImportPanel
          title="Paste codes"
          columns="code, display"
          onClose={() => setPasting(false)}
          onImport={(rows) => {
            onChange(
              withCodes(
                rule,
                rows.map((row) =>
                  row.display
                    ? { code: row.code, display: row.display }
                    : { code: row.code },
                ),
              ),
            );
            setPasting(false);
          }}
        />
      )}
    </div>
  );
}

/** The filters of a rule: a code is selected when all of them match it. */
function Filters({
  rule,
  known,
  operators,
  readOnly,
  onChange,
}: Readonly<{
  rule: ComposeRule;
  known: Known | undefined;
  operators: readonly string[];
  readOnly: boolean;
  onChange: (rule: ComposeRule) => void;
}>) {
  const properties = useId();
  const codes = useId();
  const filters = rule.filter ?? [];
  const set = (filter: ValueSetFilter[]) => onChange({ ...rule, filter });
  const change = (index: number, patch: Partial<ValueSetFilter>) =>
    set(filters.map((one, at) => (at === index ? { ...one, ...patch } : one)));
  return (
    <div className="flex flex-col gap-2">
      <datalist id={properties}>
        {(known?.properties ?? ["concept"]).map((property) => (
          <option key={property} value={property} />
        ))}
      </datalist>
      {filters.map((filter, index) => (
        // A filter has no identity but its place.
        // eslint-disable-next-line react/no-array-index-key
        <div key={index} className="flex items-center gap-2">
          <TextInput
            mono
            aria-label="Property"
            list={properties}
            disabled={readOnly}
            value={filter.property}
            placeholder="property"
            onChange={(event) =>
              change(index, { property: event.target.value })
            }
            className="w-36 shrink-0"
          />
          <Choice
            ariaLabel="Operator"
            disabled={readOnly}
            value={filter.op}
            options={[
              ...operators,
              // An operator of another release, or of the system's own, stays.
              ...(operators.includes(filter.op) ? [] : [filter.op]),
            ].map((op) => ({
              value: op,
              label: OPERATORS[op] ? `${op}: ${OPERATORS[op].says}` : op,
            }))}
            onChange={(op) => change(index, { op })}
            className="w-64 shrink-0"
          />
          <TextInput
            mono
            aria-label="Value"
            // Each filter's own list: the codes that match what it holds.
            list={TAKES_A_CODE.has(filter.op) ? `${codes}-${index}` : undefined}
            disabled={readOnly}
            value={filter.value}
            placeholder={OPERATORS[filter.op]?.value ?? "value"}
            onChange={(event) => change(index, { value: event.target.value })}
            className="min-w-0 flex-1 placeholder:font-sans"
          />
          {TAKES_A_CODE.has(filter.op) && (
            <datalist id={`${codes}-${index}`}>
              {suggestions(known, filter.value).map((concept) => (
                <option key={concept.code} value={concept.code}>
                  {concept.display}
                </option>
              ))}
            </datalist>
          )}
          {!readOnly && filters.length > 1 && (
            <IconButton
              label="Remove filter"
              onClick={() => set(filters.filter((_, at) => at !== index))}
            >
              <XMarkIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      ))}
      {!readOnly && (
        <div className="flex items-center gap-3">
          <AddButton
            onClick={() =>
              set([...filters, { property: "concept", op: "is-a", value: "" }])
            }
          >
            Add filter
          </AddButton>
          {filters.length > 1 && (
            <span className="text-xs text-ink-muted">
              A code is selected when every filter matches it.
            </span>
          )}
        </div>
      )}
    </div>
  );
}

/** Canonical URLs of value sets, one a line. */
function ValueSets({
  urls,
  readOnly,
  onChange,
}: Readonly<{
  urls: readonly string[];
  readOnly: boolean;
  onChange: (urls: string[]) => void;
}>) {
  return (
    <div className="flex flex-col gap-1.5">
      {urls.map((url, index) => (
        // A URL being typed has no identity but its place.
        // eslint-disable-next-line react/no-array-index-key
        <div key={index} className="flex items-center gap-2">
          <CanonicalInput
            type="ValueSet"
            ariaLabel="Value set"
            value={url}
            disabled={readOnly}
            placeholder="http://hl7.org/fhir/ValueSet/…"
            onChange={(next) =>
              onChange(urls.map((other, at) => (at === index ? next : other)))
            }
            className="min-w-0 flex-1"
          />
          {!readOnly && urls.length > 1 && (
            <IconButton
              label="Remove value set"
              onClick={() => onChange(urls.filter((_, at) => at !== index))}
            >
              <XMarkIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      ))}
    </div>
  );
}

/** What the project holds of the rule's code system, said under its URL. */
function HeldNote({
  held,
  listed,
}: Readonly<{ held: Held | undefined; listed: boolean }>) {
  if (!held || held.state === "loading") return null;
  const count =
    held.state === "found" ? countConcepts(held.codeSystem.concept) : 0;
  if (count > 0) {
    return (
      <span className="text-xs text-ink-muted">
        This project holds {count.toLocaleString()}{" "}
        {count === 1 ? "code" : "codes"} of it
        {held.state === "found" &&
          held.codeSystem.content !== "complete" &&
          ", not all of them"}
        .
      </span>
    );
  }
  return (
    <span className="text-xs text-ink-muted">
      This project holds no codes of this system
      {listed
        ? ": the codes listed are taken as they are."
        : ", so the server cannot say which this rule selects. Codes that are listed can be."}
    </span>
  );
}

/** The code system a rule takes codes from, and the version if only one. */
function SystemFields({
  rule,
  readOnly,
  onChange,
}: Readonly<{
  rule: ComposeRule;
  readOnly: boolean;
  onChange: (rule: ComposeRule) => void;
}>) {
  return (
    <>
      <CanonicalInput
        type="CodeSystem"
        ariaLabel="Code system"
        value={rule.system ?? ""}
        always={KNOWN_SYSTEMS}
        disabled={readOnly}
        placeholder="The URL of a code system, or its name"
        onChange={(system) => onChange({ ...rule, system })}
        className="min-w-48 flex-1 placeholder:font-sans"
      />
      <TextInput
        mono
        aria-label="Version"
        title="The version of the code system, when the rule is for one version only"
        disabled={readOnly}
        value={rule.version ?? ""}
        placeholder="Any version"
        onChange={(event) => {
          const { version: _, ...rest } = rule;
          onChange(
            event.target.value
              ? { ...rest, version: event.target.value }
              : rest,
          );
        }}
        className="w-28 shrink-0 placeholder:font-sans"
      />
    </>
  );
}

/** Moves a rule among the others of its list, or removes it. */
function RuleActions({
  onMove,
  onRemove,
}: Readonly<Pick<RuleCardProps, "onMove" | "onRemove">>) {
  return (
    <div className="flex shrink-0 items-center">
      <IconButton
        label="Move the rule up"
        disabled={!onMove.up}
        onClick={onMove.up}
      >
        <ArrowUpIcon className="h-4 w-4" />
      </IconButton>
      <IconButton
        label="Move the rule down"
        disabled={!onMove.down}
        onClick={onMove.down}
      >
        <ArrowDownIcon className="h-4 w-4" />
      </IconButton>
      <IconButton label="Remove the rule" onClick={onRemove}>
        <TrashIcon className="h-4 w-4" />
      </IconButton>
    </div>
  );
}

type SystemKind = (typeof KINDS)[number]["value"];

/** Which codes of its code system a rule selects: all, those listed, or by filter. */
function SystemRule({
  rule,
  excludes,
  held,
  support,
  operators,
  readOnly,
  onChange,
}: Readonly<
  Pick<
    RuleCardProps,
    | "rule"
    | "excludes"
    | "held"
    | "support"
    | "operators"
    | "readOnly"
    | "onChange"
  >
>) {
  const stored = ruleKind(rule) as SystemKind;
  // The way chosen before the rule has the codes or filters that say so.
  const [chosen, setChosen] = useState(stored);
  const kind = stored === "all" ? chosen : stored;
  const known = useMemo(
    () => (held?.state === "found" ? knownOf(held.codeSystem) : undefined),
    [held],
  );

  // What the rule listed or filtered by before it was changed to another way,
  // so that changing back brings it back.
  const kept = useRef<Pick<ComposeRule, "concept" | "filter">>({});
  const change = (next: SystemKind) => {
    if (kind === "codes") kept.current.concept = rule.concept;
    if (kind === "filter") kept.current.filter = rule.filter;
    setChosen(next);
    onChange(withKind({ ...rule, ...kept.current }, next));
  };
  const unlisted = kind === "codes" && stored === "all" && !!rule.system;

  return (
    <>
      {rule.system && <HeldNote held={held} listed={kind === "codes"} />}
      <div>
        <Segmented
          ariaLabel="Which codes of the system"
          value={kind}
          options={KINDS}
          disabled={readOnly}
          onChange={change}
        />
      </div>
      {unlisted && (
        <Note>
          No code is listed yet: as it is, the rule{" "}
          {excludes ? "leaves out" : "includes"} every code of the system.
        </Note>
      )}
      {kind === "codes" && (
        <Codes
          rule={rule}
          known={known}
          readOnly={readOnly}
          onChange={onChange}
        />
      )}
      {kind === "filter" && (
        <Filters
          rule={rule}
          known={known}
          operators={operators}
          readOnly={readOnly}
          onChange={onChange}
        />
      )}
      {kind === "filter" && support.filters === false && (
        <Note tone="warning">
          This server does not apply filters when it expands a value set: the
          preview shows every code of the system for this rule.
        </Note>
      )}
      {rule.valueSet !== undefined && (
        <div className="flex flex-col gap-1">
          <span className="text-xs font-medium text-ink-body">
            Only the codes that are also in
          </span>
          <ValueSets
            urls={rule.valueSet}
            readOnly={readOnly}
            onChange={(valueSet) => onChange({ ...rule, valueSet })}
          />
          {support.intersections === false && (
            <Note tone="warning">
              This server does not take only the codes that are in both this
              rule's code system and these value sets: the preview shows more
              than the rule selects.
            </Note>
          )}
        </div>
      )}
    </>
  );
}

export interface RuleCardProps {
  rule: ComposeRule;
  /** Whether the rule takes codes out of the value set. */
  excludes: boolean;
  /** The rule's code system, as far as the project holds it. */
  held: Held | undefined;
  problems: readonly Problem[];
  support: Support;
  operators: readonly string[];
  readOnly: boolean;
  onChange: (rule: ComposeRule) => void;
  onRemove: () => void;
  /** Moves the rule up or down; left out where it cannot go. */
  onMove: { up?: () => void; down?: () => void };
}

export function RuleCard(props: Readonly<RuleCardProps>) {
  const { rule, excludes, problems, readOnly, onChange } = props;
  const imports = ruleKind(rule) === "valueSets";
  const verb = excludes ? "Leave out" : "Include";

  return (
    <div className="flex flex-col gap-2 rounded-md border border-line bg-surface p-3">
      <div className="flex flex-wrap items-center gap-2">
        <span className="shrink-0 text-xs font-medium text-ink-body">
          {verb} codes {imports ? "of the value set" : "from"}
        </span>
        {imports ? (
          <span className="flex-1" />
        ) : (
          <SystemFields rule={rule} readOnly={readOnly} onChange={onChange} />
        )}
        {!readOnly && (
          <RuleActions onMove={props.onMove} onRemove={props.onRemove} />
        )}
      </div>

      {problems.map((problem, index) => (
        <Note
          // Two codes of the rule may have the same problem.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          tone={problem.severity === "error" ? "error" : "warning"}
        >
          {problem.message}
        </Note>
      ))}

      {imports ? (
        <ValueSets
          urls={rule.valueSet ?? []}
          readOnly={readOnly}
          onChange={(valueSet) => onChange({ ...rule, valueSet })}
        />
      ) : (
        <SystemRule
          rule={rule}
          excludes={excludes}
          held={props.held}
          support={props.support}
          operators={props.operators}
          readOnly={readOnly}
          onChange={onChange}
        />
      )}
    </div>
  );
}
