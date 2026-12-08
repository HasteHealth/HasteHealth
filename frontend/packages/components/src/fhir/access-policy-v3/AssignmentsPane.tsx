/**
 * Who a policy applies to: its `AccessPolicyV3Assignment`s, each linking the policy
 * to a member, a client application or an operation. Assignments are resources of
 * their own, written as soon as they are added or removed here.
 */
import { TrashIcon } from "@heroicons/react/24/outline";
import React, { useCallback, useEffect, useState } from "react";

import createHTTPClient from "@haste-health/client/http";
import type {
  AccessPolicyV3Assignment,
  Reference,
  ResourceType,
  id,
} from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION, R4 } from "@haste-health/fhir-types/versions";

import { Button, Loading } from "../../base";
import { FHIRReferenceEditable } from "../complex";
import type { Member } from "./ChecksPane";
import { Choice, Field, IconButton, Note } from "./ui";

type HTTPClient = ReturnType<typeof createHTTPClient>;

/**
 * What a policy can be assigned to. A member is usually chosen by name from the
 * list above this; the search also finds one the list does not hold.
 */
const ASSIGNABLE: ResourceType[] = [
  "Membership",
  "ClientApplication",
  "OperationDefinition",
];

// A write shows in a search once it is indexed, shortly after.
const INDEX_POLL_MS = 500;
const INDEX_WAIT_MS = 10_000;

function messageOf(error: unknown): string {
  const body = (
    error as { response?: { body?: { issue?: { diagnostics?: string }[] } } }
  )?.response?.body;
  const diagnostics = (body?.issue ?? [])
    .map((issue) => issue.diagnostics)
    .filter(Boolean)
    .join(" ");
  return (
    diagnostics || (error instanceof Error ? error.message : String(error))
  );
}

export function AssignmentsPane({
  client,
  fhirVersion = R4,
  policyId,
  members,
  readOnly = false,
  onAssigned,
}: Readonly<{
  client: HTTPClient | undefined;
  fhirVersion?: FHIR_VERSION;
  /** Absent until the policy is saved: an assignment points at its id. */
  policyId: string | undefined;
  /** Members by reference, for naming the ones assigned. */
  members: readonly Member[];
  readOnly?: boolean;
  /** Called with a member's reference once the policy is assigned to it. */
  onAssigned?: (reference: string) => void;
}>) {
  const [assignments, setAssignments] = useState<AccessPolicyV3Assignment[]>();
  const [link, setLink] = useState<Reference | undefined>();
  const [member, setMember] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const search = useCallback(async () => {
    if (!client || !policyId) return [];
    const found = await client.search_type(
      {},
      fhirVersion,
      "AccessPolicyV3Assignment" as never,
      [
        { name: "access-policy", value: [`AccessPolicyV3/${policyId}`] },
        { name: "_count", value: [200] },
      ],
    );
    return found.resources as unknown as AccessPolicyV3Assignment[];
  }, [client, fhirVersion, policyId]);

  useEffect(() => {
    let cancelled = false;
    setAssignments(undefined);
    search().then(
      (found) => !cancelled && setAssignments(found),
      (error) => !cancelled && setProblem(messageOf(error)),
    );
    return () => {
      cancelled = true;
    };
  }, [search]);

  /** Searches again until `indexed` holds, or for a few seconds. */
  const refreshUntil = async (
    indexed: (found: AccessPolicyV3Assignment[]) => boolean,
  ) => {
    const deadline = Date.now() + INDEX_WAIT_MS;
    let found = await search();
    while (!indexed(found) && Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, INDEX_POLL_MS));
      found = await search();
    }
    setAssignments(found);
  };

  const write = async (change: () => Promise<void>) => {
    setBusy(true);
    setProblem(undefined);
    try {
      await change();
    } catch (error) {
      setProblem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };

  const assign = (reference: string | undefined) =>
    write(async () => {
      if (!client || !policyId || !reference) return;
      if ((assignments ?? []).some((a) => a.link?.reference === reference)) {
        throw new Error(`The policy is already assigned to ${reference}.`);
      }
      const created = (await client.create({}, fhirVersion, {
        resourceType: "AccessPolicyV3Assignment",
        accessPolicy: { reference: `AccessPolicyV3/${policyId}` },
        link: { reference },
      } as never)) as unknown as AccessPolicyV3Assignment;
      // Shown at once; the search catches up with it.
      setAssignments((current) => [...(current ?? []), created]);
      setLink(undefined);
      setMember("");
      onAssigned?.(reference);
      await refreshUntil((found) => found.some((a) => a.id === created.id));
    });

  const unassign = (assignment: AccessPolicyV3Assignment) =>
    write(async () => {
      if (!client) return;
      await client.delete_instance(
        {},
        fhirVersion,
        "AccessPolicyV3Assignment" as never,
        assignment.id as id,
      );
      setAssignments((current) =>
        (current ?? []).filter((a) => a.id !== assignment.id),
      );
      await refreshUntil((found) => found.every((a) => a.id !== assignment.id));
    });

  if (!client) {
    return (
      <Note>Assignments are kept on a server; none is connected here.</Note>
    );
  }
  if (!policyId) {
    return (
      <Note>
        Save the policy to assign it: an assignment points at the saved policy.
        Until it is assigned to someone it applies to no one.
      </Note>
    );
  }

  const assigned = new Set(
    (assignments ?? []).map((assignment) => assignment.link?.reference),
  );
  const unassigned = members.filter(
    (candidate) => !assigned.has(candidate.reference),
  );
  const labelOf = (reference: string | undefined) =>
    members.find((member) => member.reference === reference)?.label ??
    reference ??
    "";

  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-ink-muted">
        The policy applies to whoever it is assigned to. The policies assigned
        to someone combine: a deny in any of them refuses the request, and one
        of them must permit it.
      </p>

      {problem && <Note tone="error">{problem}</Note>}

      {assignments === undefined ? (
        <Loading className="h-5 w-5" />
      ) : assignments.length === 0 ? (
        <Note tone="warning">
          Assigned to no one yet, so it applies to no one.
        </Note>
      ) : (
        <ul className="flex flex-col divide-y divide-line rounded-md border border-line bg-surface">
          {assignments.map((assignment) => (
            <li
              key={assignment.id}
              className="flex items-center justify-between gap-2 px-3 py-2 text-sm"
            >
              <span className="min-w-0">
                <span className="block truncate font-medium text-ink">
                  {labelOf(assignment.link?.reference)}
                </span>
                <span className="block truncate font-mono text-xs text-ink-muted">
                  {assignment.link?.reference}
                </span>
              </span>
              {!readOnly && (
                <IconButton
                  label={`Remove the assignment to ${assignment.link?.reference}`}
                  disabled={busy}
                  onClick={() => unassign(assignment)}
                >
                  <TrashIcon className="h-4 w-4" />
                </IconButton>
              )}
            </li>
          ))}
        </ul>
      )}

      {!readOnly && unassigned.length === 0 && (
        <p className="text-xs text-ink-muted">
          {members.length === 0
            ? "No members could be listed to choose from by name; search for a membership below."
            : "Every member listed already has this policy."}
        </p>
      )}

      {!readOnly && unassigned.length > 0 && (
        <div className="flex items-end gap-2">
          <Field label="Assign to a member" className="flex-1">
            <Choice
              ariaLabel="Member to assign the policy to"
              value={member}
              options={[
                { value: "", label: "Choose a member…" },
                ...unassigned.map((m) => ({
                  value: m.reference,
                  label: m.label,
                })),
              ]}
              onChange={setMember}
              className="w-full"
            />
          </Field>
          <Button
            buttonSize="small"
            disabled={busy || !member}
            onClick={(event) => {
              event.preventDefault();
              void assign(member);
            }}
          >
            Assign
          </Button>
        </div>
      )}

      {!readOnly && (
        <div className="flex flex-wrap items-end gap-2">
          <div className="min-w-48 flex-1">
            <FHIRReferenceEditable
              label="Or search for a membership, a client application or an operation"
              resourceTypesAllowed={ASSIGNABLE}
              fhirVersion={fhirVersion}
              client={client}
              value={link}
              onChange={setLink}
            />
          </div>
          <Button
            buttonSize="small"
            buttonType="secondary"
            disabled={busy || !link?.reference}
            onClick={(event) => {
              event.preventDefault();
              void assign(link?.reference);
            }}
          >
            Assign
          </Button>
        </div>
      )}
    </div>
  );
}
