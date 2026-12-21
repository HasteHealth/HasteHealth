/**
 * Checks a saved access policy against its matrix: asks the server what the
 * policy decides for each interaction on each type the matrix grants on, and
 * shows where the two differ.
 *
 * The server evaluates the stored policy, so a draft is saved first.
 */
import { CheckIcon, XMarkIcon } from "@heroicons/react/24/outline";
import { useAtomValue } from "jotai";
import React, { useMemo } from "react";

import { Button, Loading } from "@haste-health/components";
import {
  AccessPolicyV2,
  Bundle,
  BundleEntry,
  code,
  id,
} from "@haste-health/fhir-types/r4/types";

import { getClient } from "../../../../db/client";
import { getErrorMessage } from "../../../../utilities";
import { useResourceTypes } from "./PermissionsView";
import {
  CHECKED_INTERACTIONS,
  CheckResult,
  CheckedInteraction,
  buildChecks,
  runChecks,
} from "./checks";
import { RULE_ENGINE, readMatrix } from "./matrix";
import { PanelHint, PanelWarning } from "../shared";
import { getFHIRVersion, operations } from "../../../../db/fhirVersion";

/**
 * A run, held by the host so it outlives this tab: the tab is unmounted when
 * another is selected, and a run may still be going.
 */
export interface ChecksState {
  /** The policy version the run is of; results of another are not shown. */
  versionId?: string;
  running: boolean;
  done: number;
  total: number;
  results?: CheckResult[];
}

const COLUMN_LABELS: Record<CheckedInteraction, string> = {
  create: "Create",
  read: "Read",
  search: "Search",
  history: "History",
  update: "Update",
  delete: "Delete",
};

function messageOf(error: unknown): string {
  if (typeof error === "object" && error !== null && "response" in error) {
    return getErrorMessage(error);
  }
  return error instanceof Error ? error.message : String(error);
}

function ResultCell({ result }: Readonly<{ result?: CheckResult }>) {
  if (!result) return null;
  if (result.status === "error") {
    return (
      <span className="text-ink-subtle" title={result.message}>
        ?
      </span>
    );
  }
  const Icon = result.permitted ? CheckIcon : XMarkIcon;
  const decision = result.permitted ? "Permitted" : "Refused";
  return (
    <span
      className={
        result.status === "pass"
          ? "text-ink-muted"
          : "rounded-sm bg-red-100 text-red-700 dark:bg-red-500/15 dark:text-red-300"
      }
      title={
        result.status === "pass"
          ? `${decision}, as the matrix says`
          : `${decision}, which is not what the matrix says`
      }
    >
      <Icon
        aria-label={decision}
        className="mx-auto inline h-4 w-4"
        strokeWidth={result.permitted ? 2.5 : 1.5}
      />
    </span>
  );
}

export function ChecksView({
  policy,
  dirty,
  state,
  onStateChange,
}: Readonly<{
  policy: AccessPolicyV2;
  dirty: boolean;
  state: ChecksState | undefined;
  onStateChange: (
    update: (current?: ChecksState) => ChecksState | undefined,
  ) => void;
}>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const resourceTypes = useResourceTypes();
  const versionId = policy.meta?.versionId;
  const policyId = policy.id as id;

  const { matrix, otherRules } = useMemo(() => readMatrix(policy), [policy]);
  const checks = useMemo(
    () => buildChecks(matrix, resourceTypes),
    [matrix, resourceTypes],
  );

  const current = state?.versionId === versionId ? state : undefined;
  const results = current?.results ?? [];

  const rows = useMemo(() => {
    const byType = new Map<
      string,
      Partial<Record<CheckedInteraction, CheckResult>>
    >();
    for (const result of results) {
      const row = byType.get(result.resourceType) ?? {};
      row[result.interaction] = result;
      byType.set(result.resourceType, row);
    }
    return Array.from(byType.entries());
  }, [results]);

  if (policy.engine !== RULE_ENGINE) {
    return (
      <PanelHint>
        Only a policy run by the rule engine has permissions to check.
      </PanelHint>
    );
  }
  if (dirty) {
    return (
      <PanelHint>
        Save the policy to check it: the server evaluates the saved policy, not
        the changes made here.
      </PanelHint>
    );
  }

  // The operation's answer, or why the call failed, which `runChecks` takes
  // as no decision like any other answer that is not one.
  const evaluate = (entry: BundleEntry): Promise<string> =>
    client
      .invoke_instance(
        operations(fhirVersion).HasteHealthEvaluatePolicy.Op,
        {},
        fhirVersion,
        "AccessPolicyV2",
        policyId,
        {
          request: {
            resourceType: "Bundle",
            type: "batch" as code,
            entry: [entry],
          } as Bundle,
        },
      )
      .then(
        (outcome) =>
          (outcome.issue ?? [])
            .map((issue) => issue.diagnostics)
            .filter(Boolean)
            .join(" "),
        messageOf,
      );

  const run = async () => {
    // Only this run's updates count, should the policy be saved meanwhile.
    const update = (change: Partial<ChecksState>) =>
      onStateChange((state) =>
        state && state.versionId === versionId
          ? { ...state, ...change }
          : state,
      );

    onStateChange(() => ({
      versionId,
      running: true,
      done: 0,
      total: checks.length,
    }));
    const finished = await runChecks({
      checks,
      evaluate,
      onProgress: (done) => update({ done }),
    });
    update({ running: false, results: finished });
  };

  const failed = results.filter((result) => result.status === "fail");
  const undecided = results.filter((result) => result.status === "error");
  const problems = [...failed, ...undecided];

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PanelHint>
        Asks the server what this policy decides for each interaction on each
        type it grants on, and for a read of one type it does not. The requests
        are evaluated, not run: nothing is read or written.
      </PanelHint>

      {otherRules.length > 0 && (
        <PanelWarning>
          This policy has rules the Permissions view does not show. The server
          applies them too, so a decision here can differ from the matrix
          because of them.
        </PanelWarning>
      )}

      <div className="mb-2 flex flex-wrap items-center gap-3">
        <Button
          buttonSize="small"
          disabled={current?.running || checks.length === 0}
          onClick={run}
        >
          {current?.running
            ? `Checking ${current.done} of ${current.total}`
            : `Run ${checks.length} checks`}
        </Button>
        {current?.running && <Loading className="h-4 w-4" />}
        {current?.results && (
          <span className="text-sm text-ink-muted">
            {results.length - problems.length} as the matrix says
            {failed.length > 0 && (
              <span className="text-error">
                {" "}
                · {failed.length} decided otherwise
              </span>
            )}
            {undecided.length > 0 && ` · ${undecided.length} not decided`}
          </span>
        )}
      </div>

      {rows.length > 0 && (
        <div className="min-h-0 flex-1 overflow-auto rounded-md border border-line">
          <table className="w-full border-collapse text-left text-sm text-ink-body">
            <thead className="sticky top-0 z-10 bg-surface-muted text-xs font-medium">
              <tr className="border-b border-line">
                <th className="px-4 py-2">Resource type</th>
                {CHECKED_INTERACTIONS.map((interaction) => (
                  <th key={interaction} className="w-20 px-2 py-2 text-center">
                    {COLUMN_LABELS[interaction]}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map(([resourceType, row]) => (
                <tr
                  key={resourceType}
                  className="border-b border-line last:border-b-0"
                >
                  <td className="px-4 py-1.5 font-medium text-ink">
                    {resourceType}
                  </td>
                  {CHECKED_INTERACTIONS.map((interaction) => (
                    <td key={interaction} className="px-2 py-1.5 text-center">
                      <ResultCell result={row[interaction]} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {problems.length > 0 && (
        <ul className="mt-2 space-y-1 text-xs text-ink-body">
          {problems.slice(0, 20).map((result) => (
            <li key={`${result.resourceType}-${result.interaction}`}>
              <span className="font-medium text-ink">
                {COLUMN_LABELS[result.interaction]} {result.resourceType}
              </span>
              : expected to be {result.expected ? "permitted" : "refused"}.{" "}
              {result.message}
            </li>
          ))}
        </ul>
      )}

      {current?.results && rows.length > 0 && (
        <p className="mt-2 text-xs text-ink-muted">
          A tick is a permitted request and a cross a refused one. One the
          matrix does not agree with is marked in red.
        </p>
      )}
    </div>
  );
}
