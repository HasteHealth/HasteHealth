/**
 * The checks of a policy: requests with the outcome the author expects, answered by
 * the server against the draft as it is typed. Looking at one shows why: what each
 * rule decided, here and on the rules themselves.
 */
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  TrashIcon,
  XCircleIcon,
} from "@heroicons/react/24/solid";
import classNames from "classnames";
import React from "react";

import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";

import { Loading } from "../../base";
import {
  CheckOutcome,
  INTERACTIONS,
  Interaction,
  PolicyCheck,
  describeCheck,
  goesThrough,
  newCheck,
} from "./checks";
import { getRule, parsePath, ruleTitle } from "./model";
import {
  AddButton,
  Choice,
  DecisionBadge,
  IconButton,
  Note,
  Segmented,
  TextInput,
} from "./ui";
import type { EvaluationState } from "./useEvaluation";

/** Someone a check can be made as. */
export interface Member {
  /** `Membership/<id>`. */
  reference: string;
  label: string;
}

const INTERACTION_OPTIONS = INTERACTIONS.map((interaction) => ({
  value: interaction,
  label: interaction,
}));

const EXPECT = [
  { value: "permitted", label: "Permitted", tone: "permit" },
  { value: "refused", label: "Refused", tone: "deny" },
] as const;

const ON_INSTANCE: readonly Interaction[] = [
  "read",
  "update",
  "delete",
  "history",
];

function Status({ outcome }: Readonly<{ outcome: CheckOutcome | undefined }>) {
  if (!outcome) {
    return (
      <span
        className="inline-block h-5 w-5 rounded-full border border-dashed border-line-strong"
        title="Not answered yet"
      />
    );
  }
  if (outcome.status === "error") {
    return (
      <span title={outcome.message}>
        <ExclamationTriangleIcon
          aria-label="Not decided"
          className="h-5 w-5 text-warning"
        />
      </span>
    );
  }
  return outcome.status === "pass" ? (
    <CheckCircleIcon
      aria-label="As expected"
      className="h-5 w-5 text-green-600"
    />
  ) : (
    <XCircleIcon aria-label="Not as expected" className="h-5 w-5 text-error" />
  );
}

/** Why the check came out as it did: the decision, each rule, each attribute. */
function Explanation({
  policy,
  check,
  outcome,
}: Readonly<{
  policy: AccessPolicyV3;
  check: PolicyCheck;
  outcome: CheckOutcome;
}>) {
  if (outcome.status === "error") {
    return <p className="text-xs text-warning">{outcome.message}</p>;
  }
  const { result } = outcome;
  const through = goesThrough(result);
  const rules = Object.entries(result.rules).sort(([a], [b]) =>
    a.localeCompare(b, undefined, { numeric: true }),
  );
  return (
    <div className="flex flex-col gap-2 text-xs text-ink-body">
      <p>
        The policy&apos;s decision is{" "}
        <DecisionBadge decision={result.decision} />
        {", so the request is "}
        <span className="font-medium text-ink">
          {through ? "permitted" : "refused"}
        </span>
        {outcome.status === "fail" &&
          `, not ${check.expect} as this check expects`}
        .
        {result.decision === "not-applicable" &&
          " No rule applied, and a request no policy grants is refused."}
        {result.decision === "indeterminate" &&
          " A rule failed, which counts as a deny."}
        {result.decision === "permit" &&
          result.obligations.length > 0 &&
          ` It carries obligations (${result.obligations.join(", ")}), which the server cannot enforce yet, so it refuses the request.`}
      </p>
      {rules.length > 0 && (
        <ul className="flex flex-col gap-1">
          {rules.map(([where, rule]) => {
            const path = parsePath(where) ?? [];
            const found = getRule(policy, path);
            return (
              <li
                key={where}
                className="flex flex-wrap items-baseline gap-x-2"
                style={{ paddingLeft: `${(path.length - 1) * 0.75}rem` }}
              >
                <DecisionBadge decision={rule.decision} />
                <span className="font-medium text-ink">
                  {found ? ruleTitle(found) : where}
                </span>
                {rule.reason && (
                  <span className="text-ink-muted">{rule.reason}</span>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {result.attributes
        .filter((attribute) => attribute.state !== "unused")
        .map((attribute) => (
          <p
            key={attribute.where}
            className={classNames({
              "text-warning": attribute.state === "no-value",
              "text-ink-muted": attribute.state !== "no-value",
            })}
          >
            {attribute.message}.
          </p>
        ))}
    </div>
  );
}

function CheckRow({
  check,
  outcome,
  selected,
  members,
  policy,
  onChange,
  onRemove,
  onSelect,
}: Readonly<{
  check: PolicyCheck;
  outcome: CheckOutcome | undefined;
  selected: boolean;
  members: readonly Member[];
  policy: AccessPolicyV3;
  onChange: (check: PolicyCheck) => void;
  onRemove: () => void;
  onSelect: () => void;
}>) {
  const set = (change: Partial<PolicyCheck>) =>
    onChange({ ...check, ...change });
  const who = [
    { value: "", label: "Me" },
    ...members.map((member) => ({
      value: member.reference,
      label: member.label,
    })),
  ];

  return (
    <li
      className={classNames("rounded-md border bg-surface", {
        "border-primary ring-1 ring-primary": selected,
        "border-line": !selected,
      })}
    >
      <div className="flex flex-col gap-2 px-3 py-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onSelect}
            aria-pressed={selected}
            aria-label={`Show why: ${describeCheck(check)}`}
            title="Show why, here and on the rules"
            className="shrink-0 rounded-full focus:outline-hidden focus-visible:ring-2 focus-visible:ring-primary"
          >
            <Status outcome={outcome} />
          </button>
          <Choice
            ariaLabel="Interaction"
            value={check.interaction}
            options={INTERACTION_OPTIONS}
            onChange={(interaction) => set({ interaction })}
          />
          <TextInput
            aria-label="Resource type"
            list="hh-access-policy-resource-types"
            value={check.resourceType}
            placeholder="Type"
            onChange={(event) => set({ resourceType: event.target.value })}
            className="w-0 min-w-0 flex-1"
          />
          {ON_INSTANCE.includes(check.interaction) && (
            <TextInput
              mono
              aria-label="Resource id"
              value={check.resourceId ?? ""}
              placeholder="any id"
              onChange={(event) =>
                set({ resourceId: event.target.value || undefined })
              }
              className="w-0 min-w-0 flex-1"
            />
          )}
          {check.interaction === "search" && (
            <TextInput
              mono
              aria-label="Search parameters"
              value={check.query ?? ""}
              placeholder="name=Smith"
              onChange={(event) =>
                set({ query: event.target.value || undefined })
              }
              className="w-0 min-w-0 flex-1"
            />
          )}
          <IconButton label="Remove check" onClick={onRemove}>
            <TrashIcon className="h-4 w-4" />
          </IconButton>
        </div>
        <div className="flex items-center gap-2 pl-7">
          <span className="shrink-0 text-xs text-ink-muted">as</span>
          <Choice
            ariaLabel="Who makes the request"
            value={check.as ?? ""}
            options={who}
            onChange={(as) => set({ as: as || undefined })}
            className="w-0 min-w-0 flex-1"
          />
          <span className="shrink-0 text-xs text-ink-muted">should be</span>
          <Segmented
            ariaLabel="Expected outcome"
            value={check.expect}
            options={EXPECT}
            onChange={(expect) => set({ expect })}
          />
        </div>
      </div>
      {selected && outcome && (
        <div className="border-t border-line px-3 py-2">
          <Explanation policy={policy} check={check} outcome={outcome} />
        </div>
      )}
    </li>
  );
}

export function ChecksPane({
  policy,
  checks,
  onChange,
  evaluation,
  selected,
  onSelect,
  members,
  available,
}: Readonly<{
  policy: AccessPolicyV3;
  checks: readonly PolicyCheck[];
  onChange: (checks: PolicyCheck[]) => void;
  evaluation: EvaluationState;
  /** The check whose answer is explained and drawn onto the rules. */
  selected: string | undefined;
  onSelect: (id: string | undefined) => void;
  members: readonly Member[];
  /** False when there is no server to ask. */
  available: boolean;
}>) {
  const outcomes = checks.map((check) => evaluation.outcomes[check.id]);
  const failed = outcomes.filter((o) => o?.status === "fail").length;
  const passed = outcomes.filter((o) => o?.status === "pass").length;

  if (!available) {
    return (
      <Note>Checks are answered by a server; none is connected here.</Note>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex min-h-6 flex-wrap items-center gap-2 text-xs">
        {evaluation.refused ? (
          <span className="font-medium text-error">
            The server would not save this policy
          </span>
        ) : (
          <span className="text-ink-muted">
            {checks.length === 0
              ? "The server would save this policy."
              : `${passed} of ${checks.length} as expected`}
            {failed > 0 && (
              <span className="font-medium text-error"> · {failed} not</span>
            )}
          </span>
        )}
        {evaluation.running && <Loading className="h-4 w-4" />}
      </div>

      {evaluation.refused && <Note tone="error">{evaluation.refused}</Note>}

      {checks.length === 0 && (
        <Note>
          A check is a request and whether you expect it to go through. Each is
          answered against the policy as you edit it, before anything is saved,
          and nothing is read or written by it.
        </Note>
      )}

      <ul className="flex flex-col gap-2">
        {checks.map((check, index) => (
          <CheckRow
            key={check.id}
            check={check}
            outcome={outcomes[index]}
            selected={check.id === selected}
            members={members}
            policy={policy}
            onChange={(next) =>
              onChange(checks.map((c) => (c.id === check.id ? next : c)))
            }
            onRemove={() => onChange(checks.filter((c) => c.id !== check.id))}
            onSelect={() =>
              onSelect(check.id === selected ? undefined : check.id)
            }
          />
        ))}
      </ul>

      <div>
        <AddButton
          onClick={() => {
            // A new check starts as whoever the last one was made as.
            const check = newCheck(checks.at(-1)?.as);
            onChange([...checks, check]);
            onSelect(check.id);
          }}
        >
          Add a check
        </AddButton>
      </div>
    </div>
  );
}
