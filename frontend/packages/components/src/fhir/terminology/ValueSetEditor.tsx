import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import type { ValueSet as FHIRValueSet } from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION, releaseName } from "@haste-health/fhir-types/versions";

import { LookupProvider } from "./controls";
import {
  type Expansion,
  type Held,
  type Support,
  useCodeSystems,
  useExpansion,
  useSupport,
} from "./hooks";
import { RuleCard, type RuleCardProps } from "./RuleCard";
import {
  type HTTPClient,
  type TerminologyServer,
  useTerminologyServer,
} from "./server";
import type { ComposeRule, Problem, ValueSet } from "./types";
import {
  AddButton,
  Column,
  Header,
  Note,
  PaneTabs,
  Pill,
  ProblemList,
  Section,
} from "./ui";
import {
  type CodeCheck,
  type RuleList,
  addRule,
  filterOperators,
  lintValueSet,
  moveRule,
  previewOf,
  removeRule,
  ruleKey,
  rulesOf,
  runChecks,
  setRule,
  systemsOf,
} from "./valueSet";
import { ChecksPane, ExpansionPane, ValueSetDetails } from "./ValueSetPanes";

export interface ValueSetEditorProps {
  /** The value set as edited. */
  valueSet: FHIRValueSet;
  /** Called with the value set on every edit. Saving is the host's. */
  onChange: (valueSet: FHIRValueSet) => void;
  /**
   * The server the value set is for: it expands the value set as it is edited
   * and holds the code systems its rules name. Without one, pass `server`.
   */
  client?: HTTPClient;
  /** The FHIR version of the project the value set is for. */
  fhirVersion: FHIR_VERSION;
  readOnly?: boolean;
  /**
   * The codes checked against the expansion, when the host keeps them (to
   * persist them, say). Left out, the editor keeps them while it is mounted.
   */
  checks?: readonly CodeCheck[];
  onChecksChange?: (checks: CodeCheck[]) => void;
  /** Stands in for what `client` answers. */
  server?: TerminologyServer;
}

type Pane = "expansion" | "checks" | "details";

/** The problems by the rule each is about. */
function byRule(problems: readonly Problem[]) {
  const rules = new Map<string, Problem[]>();
  for (const problem of problems) {
    if (problem.at === undefined) continue;
    rules.set(problem.at, [...(rules.get(problem.at) ?? []), problem]);
  }
  return rules;
}

/** How many checks there are or, once there is an expansion, how many pass. */
function ChecksBadge({
  checks,
  passing,
}: Readonly<{ checks: number; passing: number | undefined }>) {
  if (passing === undefined) return <Pill>{checks}</Pill>;
  return (
    <Pill tone={passing < checks ? "error" : "success"}>
      {passing}/{checks}
    </Pill>
  );
}

/** What the server's expansion shows that the rules do not select. */
function limitsOf(valueSet: ValueSet, support: Support): string[] {
  const exclude = rulesOf(valueSet, "exclude");
  const all = [...rulesOf(valueSet, "include"), ...exclude];
  const filtered = all.some((rule) => rule.filter?.length);
  const notes: string[] = [];
  if (
    support.intersections === false &&
    all.some((rule) => rule.system && rule.valueSet?.length)
  ) {
    notes.push(
      "This server does not take only the codes that are in both a rule's code system and its value sets: for such a rule, codes that are in one of the two alone are listed.",
    );
  }
  if (support.filters === false && filtered) {
    notes.push(
      "This server does not apply filters when it expands a value set: for a rule with filters, every code of its system is listed.",
    );
  }
  if (support.exclusions === false && exclude.length > 0) {
    notes.push(
      "This server does not apply exclusions when it expands a value set: the codes left out are still listed.",
    );
  }
  return notes;
}

const LISTS = ["include", "exclude"] as const;

/**
 * A key for each rule that stays with it as rules are added, removed and
 * moved: a rule has no identity of its own, and its card keeps what was typed
 * into it.
 */
function useRuleKeys(valueSet: ValueSet) {
  const keys = useRef<Record<RuleList, string[]>>({ include: [], exclude: [] });
  const next = useRef(0);
  // Another value set shown in the same editor has cards of its own.
  const shown = useRef(valueSet.id);
  if (shown.current !== undefined && shown.current !== valueSet.id) {
    keys.current = { include: [], exclude: [] };
  }
  shown.current = valueSet.id;
  for (const list of LISTS) {
    const own = keys.current[list];
    const count = rulesOf(valueSet, list).length;
    while (own.length < count) own.push(String(next.current++));
    // Rules taken away by other than this editor: the last ones go.
    own.length = count;
  }
  return {
    of: (list: RuleList, index: number) => keys.current[list][index],
    remove: (list: RuleList, index: number) => {
      keys.current[list].splice(index, 1);
    },
    move: (list: RuleList, index: number, delta: -1 | 1) => {
      const own = keys.current[list];
      [own[index], own[index + delta]] = [own[index + delta], own[index]];
    },
  };
}

/** The rules of one list as cards, and what adds a rule to it. */
function Rules({
  list,
  valueSet,
  onChange,
  onAdd,
  keys,
  card,
  readOnly,
}: Readonly<{
  list: RuleList;
  valueSet: ValueSet;
  onChange: (valueSet: ValueSet) => void;
  onAdd: (list: RuleList, rule: ComposeRule) => void;
  keys: ReturnType<typeof useRuleKeys>;
  /** What every card is given beside its own rule. */
  card: Pick<RuleCardProps, "support" | "operators"> & {
    held: ReadonlyMap<string, Held>;
    problems: ReadonlyMap<string, Problem[]>;
  };
  readOnly: boolean;
}>) {
  const rules = rulesOf(valueSet, list);
  const move = (index: number, delta: -1 | 1) => () => {
    keys.move(list, index, delta);
    onChange(moveRule(valueSet, list, index, delta));
  };
  return (
    <>
      {rules.map((rule, index) => (
        <div key={keys.of(list, index)} data-rule={ruleKey(list, index)}>
          <RuleCard
            rule={rule}
            excludes={list === "exclude"}
            held={rule.system ? card.held.get(rule.system) : undefined}
            problems={card.problems.get(ruleKey(list, index)) ?? []}
            support={card.support}
            operators={card.operators}
            readOnly={readOnly}
            onChange={(next) => onChange(setRule(valueSet, list, index, next))}
            onRemove={() => {
              keys.remove(list, index);
              onChange(removeRule(valueSet, list, index));
            }}
            onMove={{
              up: index > 0 ? move(index, -1) : undefined,
              down: index < rules.length - 1 ? move(index, 1) : undefined,
            }}
          />
        </div>
      ))}
      {list === "include" && rules.length === 0 && (
        <Note>
          A value set is made of rules. Start with one that takes codes from a
          code system, or one that takes the codes of another value set.
        </Note>
      )}
      {!readOnly && (
        <div className="flex flex-wrap items-center gap-2">
          <AddButton onClick={() => onAdd(list, { system: "" })}>
            From a code system
          </AddButton>
          <AddButton onClick={() => onAdd(list, { valueSet: [""] })}>
            From a value set
          </AddButton>
        </div>
      )}
    </>
  );
}

/** The checks, the host's or the editor's own, and what the expansion makes of them. */
function useChecks(
  given: readonly CodeCheck[] | undefined,
  onChecksChange: ValueSetEditorProps["onChecksChange"],
  expansion: Expansion,
  held: ReadonlyMap<string, Held>,
) {
  const [own, setOwn] = useState<CodeCheck[]>([]);
  const checks = given ?? own;
  const expanded = !expansion.empty && !expansion.error;
  // The code systems that say their codes are the same whatever their case.
  const insensitive = useMemo(() => {
    const systems = new Set<string>();
    for (const [url, one] of held) {
      if (one.state === "found" && one.codeSystem.caseSensitive === false) {
        systems.add(url);
      }
    }
    return systems;
  }, [held]);
  const outcomes = useMemo(
    () => runChecks(checks, expansion.rows, insensitive),
    [checks, expansion.rows, insensitive],
  );
  const asked = checks.filter((check) => check.code !== "");
  return {
    checks,
    set: (next: CodeCheck[]) => {
      setOwn(next);
      onChecksChange?.(next);
    },
    outcomes,
    /** There is an expansion to check against. */
    expanded,
    asked: asked.length,
    passing: expanded
      ? asked.filter((check) => outcomes[check.id]?.pass).length
      : undefined,
  };
}

/**
 * An editor for a value set: the rules that say which codes it holds, each a
 * card, beside the codes the server expands them to as they are edited and
 * the codes the value set is checked to hold or to leave out.
 */
export function ValueSetEditor({
  valueSet: given,
  onChange: emit,
  client,
  fhirVersion,
  readOnly = false,
  checks: givenChecks,
  onChecksChange,
  server: givenServer,
}: Readonly<ValueSetEditorProps>) {
  const valueSet = given as unknown as ValueSet;
  const onChange = useCallback(
    (next: ValueSet) => emit(next as unknown as FHIRValueSet),
    [emit],
  );
  const server = useTerminologyServer(client, fhirVersion, givenServer);

  const [pane, setPane] = useState<Pane>("expansion");
  const r5 = releaseName(fhirVersion) !== "r4";
  const problems = useMemo(() => lintValueSet(valueSet, r5), [valueSet, r5]);
  const places = useMemo(() => byRule(problems), [problems]);

  const draft = useMemo(() => previewOf(valueSet), [valueSet]);
  const expansion = useExpansion(draft, server.expand);
  const support = useSupport(server.expand);
  const systems = useMemo(() => systemsOf(valueSet), [valueSet]);
  const held = useCodeSystems(systems, server.codeSystem);
  const operators = useMemo(() => filterOperators(r5), [r5]);
  const checks = useChecks(givenChecks, onChecksChange, expansion, held);
  const limits = limitsOf(valueSet, support);
  const keys = useRuleKeys(valueSet);
  const rules =
    rulesOf(valueSet, "include").length + rulesOf(valueSet, "exclude").length;
  const codes = expansion.rows.length;

  // A rule added from here is the one to fill in.
  const added = useRef<string>(undefined);
  const cards = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!added.current) return;
    cards.current
      ?.querySelector<HTMLElement>(`[data-rule="${added.current}"] input`)
      ?.focus();
    added.current = undefined;
  });
  const add = (list: RuleList, rule: ComposeRule) => {
    added.current = ruleKey(list, rulesOf(valueSet, list).length);
    onChange(addRule(valueSet, list, rule));
  };
  const show = (at: string) =>
    cards.current
      ?.querySelector(`[data-rule="${at}"]`)
      ?.scrollIntoView({ block: "nearest" });

  const card = { held, problems: places, support, operators };
  const listOf = (list: RuleList) => (
    <Rules
      list={list}
      valueSet={valueSet}
      onChange={onChange}
      onAdd={add}
      keys={keys}
      card={card}
      readOnly={readOnly}
    />
  );

  return (
    <LookupProvider value={server.lookup}>
      <div className="@container flex min-h-0 flex-1 flex-col gap-3">
        <Header
          title={valueSet.title ?? valueSet.name ?? "Value set"}
          kind="Value set"
          status={valueSet.status}
        >
          <span className="text-xs text-ink-muted">
            {rules} {rules === 1 ? "rule" : "rules"}
            {checks.expanded &&
              ` · ${codes.toLocaleString()} ${codes === 1 ? "code" : "codes"}`}
          </span>
        </Header>
        <ProblemList problems={problems} onShow={show} />

        <div className="grid grid-cols-1 items-start gap-4 @5xl:grid-cols-[minmax(0,3fr)_minmax(24rem,2fr)]">
          {/* The rules scroll by themselves, beside what they come to. */}
          <Column className="@5xl:pr-1">
            <div ref={cards} className="flex flex-col gap-5">
              <Section
                title="Include"
                description="The value set holds the codes of every rule here."
              >
                {listOf("include")}
              </Section>
              <Section
                title="Exclude"
                description="Codes the rules above select that the value set leaves out."
              >
                {listOf("exclude")}
              </Section>
            </div>
          </Column>

          <Column className="flex flex-col gap-3 self-start rounded-md border border-line bg-surface-muted p-3">
            <PaneTabs
              selected={pane}
              onSelect={setPane}
              tabs={[
                {
                  id: "expansion",
                  label: "Expansion",
                  badge: checks.expanded && (
                    <Pill>{codes.toLocaleString()}</Pill>
                  ),
                },
                {
                  id: "checks",
                  label: "Checks",
                  badge: checks.asked > 0 && (
                    <ChecksBadge
                      checks={checks.asked}
                      passing={checks.passing}
                    />
                  ),
                },
                { id: "details", label: "Details" },
              ]}
            />
            {pane === "expansion" && (
              <ExpansionPane
                expansion={expansion}
                available={server.expand !== undefined}
                notes={limits}
              />
            )}
            {pane === "checks" && (
              <ChecksPane
                checks={checks.checks}
                onChange={checks.set}
                outcomes={checks.outcomes}
                systems={systems}
                available={checks.expanded}
                notes={limits}
                readOnly={readOnly}
              />
            )}
            {pane === "details" && (
              <ValueSetDetails
                valueSet={valueSet}
                onChange={onChange}
                readOnly={readOnly}
              />
            )}
          </Column>
        </div>
      </div>
    </LookupProvider>
  );
}
