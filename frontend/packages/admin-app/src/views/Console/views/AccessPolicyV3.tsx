/**
 * The view of an AccessPolicyV3: the policy editor, whose checks are answered by
 * the server against the draft as it is edited, and the policy's assignments.
 */
import { useAtomValue } from "jotai";
import React, { useEffect, useState } from "react";

import { AccessPolicyV3Editor, PolicyCheck } from "@haste-health/components";
import { AccessPolicyV3, Resource } from "@haste-health/fhir-types/r4/types";

import { getClient } from "../../../db/client";
import { registerResourceViews } from "../registry";
import { getFHIRVersion } from "../../../db/fhirVersion";

/** Where a policy's checks are kept in this browser, by project and policy. */
const STORAGE_PREFIX = "hh:access-policy-v3-checks";

/** A policy not yet saved has no id; its checks wait under this key. */
const UNSAVED = "new";

/** How long the checks of a policy being created wait to be taken by its saved self. */
const ADOPT_WITHIN_MS = 2 * 60 * 1000;

interface StoredChecks {
  checks: PolicyCheck[];
  at: number;
}

function storageKey(policyId: string | undefined): string {
  return `${STORAGE_PREFIX}:${window.location.host}:${policyId ?? UNSAVED}`;
}

function read(key: string): StoredChecks | undefined {
  try {
    const stored = window.localStorage.getItem(key);
    return stored ? (JSON.parse(stored) as StoredChecks) : undefined;
  } catch {
    return undefined;
  }
}

function write(key: string, checks: PolicyCheck[]): void {
  try {
    window.localStorage.setItem(
      key,
      JSON.stringify({ checks, at: Date.now() } satisfies StoredChecks),
    );
  } catch {
    // Storage is full or unavailable: the checks last while the page does.
  }
}

/**
 * A policy's checks, kept in this browser so they are there the next time the
 * policy is opened. They are the author's own, not part of the resource. A policy
 * saved a moment ago takes the checks written while it was being created.
 */
function useStoredChecks(
  policyId: string | undefined,
): [PolicyCheck[], (checks: PolicyCheck[]) => void] {
  const key = storageKey(policyId);
  const load = (): PolicyCheck[] => {
    const own = read(key);
    if (own) return own.checks;
    const unsaved = policyId ? read(storageKey(undefined)) : undefined;
    if (unsaved && Date.now() - unsaved.at < ADOPT_WITHIN_MS) {
      write(key, unsaved.checks);
      window.localStorage.removeItem(storageKey(undefined));
      return unsaved.checks;
    }
    return [];
  };
  const [checks, setChecks] = useState<PolicyCheck[]>(load);
  // Another policy shown in the same panel has its own.
  useEffect(() => {
    setChecks(load());
    // `key` stands for the policy.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return [
    checks,
    (next) => {
      setChecks(next);
      write(key, next);
    },
  ];
}

function PolicyView({
  policy,
  readOnly,
  onChange,
}: Readonly<{
  policy: AccessPolicyV3;
  readOnly: boolean;
  onChange: (resource: Resource) => void;
}>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const [checks, setChecks] = useStoredChecks(policy.id);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <AccessPolicyV3Editor
        policy={policy}
        onChange={(next) => onChange(next as Resource)}
        client={client}
        fhirVersion={fhirVersion}
        readOnly={readOnly}
        checks={checks}
        onChecksChange={setChecks}
      />
    </div>
  );
}

registerResourceViews("AccessPolicyV3", {
  views: ({ resource, readOnly, onChange }) => [
    {
      id: "policy",
      title: "Policy",
      content: (
        <PolicyView
          policy={resource as AccessPolicyV3}
          readOnly={readOnly}
          onChange={onChange}
        />
      ),
    },
  ],
});
