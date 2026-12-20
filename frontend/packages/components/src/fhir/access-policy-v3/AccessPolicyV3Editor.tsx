import classNames from "classnames";
import React, { useEffect, useMemo, useState } from "react";

import createHTTPClient from "@haste-health/client/http";
import type {
  AccessPolicyV3,
  Membership,
} from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION, releaseName } from "@haste-health/fhir-types/versions";
import * as ops from "@haste-health/generated-ops";

import { fhirTypeProvider } from "../fhirpath/types";
import { AssignmentsPane } from "./AssignmentsPane";
import { ChecksPane, Member } from "./ChecksPane";
import { PolicyPane, Refusal } from "./PolicyPane";
import type { Evaluate, PolicyCheck } from "./checks";
import { parsePath } from "./model";
import { usePolicyEvaluation } from "./useEvaluation";

type HTTPClient = ReturnType<typeof createHTTPClient>;

export interface AccessPolicyV3EditorProps {
  /** The policy as edited. */
  policy: AccessPolicyV3;
  /** Called with the policy on every edit. Saving is the host's. */
  onChange: (policy: AccessPolicyV3) => void;
  /**
   * The server the policy is for: it answers the checks, completes searches, and
   * holds the members and assignments. Without one the policy can still be edited.
   */
  client?: HTTPClient;
  /** The FHIR version of the project the policy is for. */
  fhirVersion: FHIR_VERSION;
  readOnly?: boolean;
  /**
   * The checks, when the host keeps them (to persist them, say). Left out, the
   * editor keeps them while it is mounted.
   */
  checks?: readonly PolicyCheck[];
  onChecksChange?: (checks: PolicyCheck[]) => void;
  /** Answers the checks in place of `client`'s `$evaluate-policy`. */
  evaluate?: Evaluate;
}

/** The members of the project, as who a check can be made as. */
function useMembers(
  client: HTTPClient | undefined,
  fhirVersion: FHIR_VERSION,
): Member[] {
  const [members, setMembers] = useState<Member[]>([]);
  useEffect(() => {
    if (!client) return undefined;
    let cancelled = false;
    client
      .search_type({}, fhirVersion, "Membership" as never, [
        { name: "_count", value: [200] },
      ])
      .then((found) => {
        if (cancelled) return;
        setMembers(
          (found.resources as unknown as Membership[]).map((membership) => {
            // Named by who it is in the project: the resource its membership
            // links, or failing that its user.
            const reference = `Membership/${membership.id}`;
            const who =
              membership.user?.display ??
              membership.link?.display ??
              membership.link?.reference ??
              membership.user?.reference;
            return {
              reference,
              label: who ? `${who} · ${reference}` : reference,
            };
          }),
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [client, fhirVersion]);
  return members;
}

/** The rule or attribute a refusal names, from `AccessPolicyV3.rule[0].target: …`. */
function refusalOf(message: string | undefined): Refusal | undefined {
  if (!message) return undefined;
  const where = message.split(":")[0];
  const attribute = /attribute\[(\d+)\]/.exec(where)?.[1];
  return {
    message,
    rule: parsePath(where),
    attribute: attribute === undefined ? undefined : Number(attribute),
  };
}

const TABS = ["Checks", "Assigned to"] as const;

/**
 * An editor for an AccessPolicyV3: its rules and attributes on one side, and on the
 * other the checks that say what it does. A check is a request and the outcome
 * expected of it; the server answers each against the policy as it is typed,
 * before anything is saved, and explains the answer rule by rule. The policy is
 * assigned to members from here once it is saved.
 */
export function AccessPolicyV3Editor({
  policy,
  onChange,
  client,
  fhirVersion,
  readOnly = false,
  checks: givenChecks,
  onChecksChange,
  evaluate: givenEvaluate,
}: Readonly<AccessPolicyV3EditorProps>) {
  const [ownChecks, setOwnChecks] = useState<PolicyCheck[]>([]);
  const checks = givenChecks ?? ownChecks;
  const setChecks = (next: PolicyCheck[]) => {
    setOwnChecks(next);
    onChecksChange?.(next);
  };
  const [selected, setSelected] = useState<string>();
  const [tab, setTab] = useState<(typeof TABS)[number]>("Checks");

  const evaluate = useMemo((): Evaluate | undefined => {
    if (givenEvaluate) return givenEvaluate;
    if (!client) return undefined;
    return ({ policy: draft, as, request }) =>
      client.invoke_type(
        ops[releaseName(fhirVersion)].HasteHealthEvaluatePolicy.Op,
        {},
        fhirVersion,
        "AccessPolicyV3" as never,
        {
          policy: draft,
          explain: true,
          user: as ? { reference: as } : undefined,
          request,
        } as never,
      ) as never;
  }, [client, fhirVersion, givenEvaluate]);

  const evaluation = usePolicyEvaluation(policy, checks, evaluate);
  const members = useMembers(client, fhirVersion);
  const resourceTypes = useMemo(
    () => (fhirTypeProvider(fhirVersion).resourceTypes?.() ?? []) as string[],
    [fhirVersion],
  );

  // The answer drawn onto the rules: the check being looked at, when it has one.
  const shownOutcome = selected ? evaluation.outcomes[selected] : undefined;
  const shown =
    shownOutcome && shownOutcome.status !== "error"
      ? shownOutcome.result
      : undefined;

  return (
    // Side by side when the editor itself is wide enough, whatever the window is.
    <div className="@container flex min-h-0 flex-1 flex-col">
      <div className="grid grid-cols-1 items-start gap-4 @4xl:grid-cols-[minmax(0,3fr)_minmax(22rem,2fr)]">
        <div className="min-w-0">
          <PolicyPane
            context={{
              policy,
              onChange,
              readOnly,
              client,
              fhirVersion,
              resourceTypes,
              shown,
              refusal: refusalOf(evaluation.refused),
            }}
          />
        </div>

        {/* The answers stay in view while the rules scroll. */}
        <div className="flex min-w-0 flex-col gap-3 self-start rounded-md border border-line bg-surface-muted p-3 @4xl:sticky @4xl:top-0 @4xl:max-h-[calc(100vh-18rem)] @4xl:overflow-auto">
          <div role="tablist" className="flex gap-1 border-b border-line">
            {TABS.map((name) => (
              <button
                key={name}
                type="button"
                role="tab"
                aria-selected={tab === name}
                onClick={() => setTab(name)}
                className={classNames(
                  "-mb-px border-b-2 px-3 py-1.5 text-sm font-medium focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary",
                  tab === name
                    ? "border-primary text-ink"
                    : "border-transparent text-ink-muted hover:text-ink",
                )}
              >
                {name}
              </button>
            ))}
          </div>
          {tab === "Checks" ? (
            <ChecksPane
              policy={policy}
              checks={checks}
              onChange={setChecks}
              evaluation={evaluation}
              selected={selected}
              onSelect={setSelected}
              members={members}
              available={evaluate !== undefined}
            />
          ) : (
            <AssignmentsPane
              client={client}
              fhirVersion={fhirVersion}
              policyId={policy.id}
              members={members}
              readOnly={readOnly}
              onAssigned={(reference) => {
                // Someone the policy now applies to is worth a check.
                if (
                  reference.startsWith("Membership/") &&
                  !checks.some((check) => check.as === reference)
                ) {
                  setChecks([
                    ...checks,
                    {
                      id: Math.random().toString(36).slice(2, 10),
                      as: reference,
                      interaction: "read",
                      resourceType: "Patient",
                      expect: "permitted",
                    },
                  ]);
                }
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
