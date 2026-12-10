import { useEffect, useRef, useState } from "react";

import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";

import { CheckOutcome, Evaluate, PolicyCheck, runChecks } from "./checks";

/** What the server says of the draft and its checks. */
export interface EvaluationState {
  /** The outcome of each check, by its id; empty until the first answer. */
  outcomes: Record<string, CheckOutcome>;
  /** Why the server did not evaluate the draft: usually why it would not save it. */
  refused?: string;
  /** An evaluation is under way, or waiting for typing to pause. */
  running: boolean;
}

/** A request made of every draft, so that it is validated even with no checks. */
const PROBE: PolicyCheck = {
  id: "__draft",
  interaction: "read",
  resourceType: "Patient",
  expect: "refused",
};

/** The policy as it is sent: without what the server maintains. */
export function draftOf(policy: AccessPolicyV3): AccessPolicyV3 {
  const draft = { ...policy } as Record<string, unknown>;
  delete draft.meta;
  delete draft.manifest;
  delete draft.text;
  return draft as unknown as AccessPolicyV3;
}

/**
 * Evaluates `checks` against `policy` whenever either changes, once typing has
 * paused for `delay` milliseconds. Earlier answers stay until newer ones arrive, so
 * the panes do not flicker; an answer for an older draft is dropped.
 */
export function usePolicyEvaluation(
  policy: AccessPolicyV3,
  checks: readonly PolicyCheck[],
  evaluate: Evaluate | undefined,
  delay = 400,
): EvaluationState {
  const [state, setState] = useState<EvaluationState>({
    outcomes: {},
    running: false,
  });
  const latest = useRef(0);
  const call = useRef(evaluate);
  call.current = evaluate;

  const draft = draftOf(policy);
  const key = JSON.stringify([draft, checks]);
  const enabled = evaluate !== undefined;

  useEffect(() => {
    if (!enabled) return undefined;
    const run = ++latest.current;
    setState((current) => ({ ...current, running: true }));
    const timer = setTimeout(() => {
      const evaluator = call.current;
      if (!evaluator) return;
      runChecks(draft, [PROBE, ...checks], evaluator)
        .then((all) => {
          if (run !== latest.current) return;
          const { [PROBE.id]: probe, ...outcomes } = all;
          setState({
            outcomes,
            refused: probe?.status === "error" ? probe.message : undefined,
            running: false,
          });
        })
        .catch(() => {
          if (run === latest.current) {
            setState((current) => ({ ...current, running: false }));
          }
        });
    }, delay);
    return () => clearTimeout(timer);
    // `key` stands for the draft and the checks.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, enabled, delay]);

  return state;
}
