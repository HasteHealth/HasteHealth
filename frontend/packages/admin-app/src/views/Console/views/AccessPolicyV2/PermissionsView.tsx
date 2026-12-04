/**
 * An access policy's rules as a matrix of resource types and what may be done
 * to each.
 *
 * The matrix edits the draft policy the panel holds, like the JSON and Form
 * views beside it, so the panel's Save writes it and its History keeps what
 * it was. See `matrix.ts` for how a row becomes a rule.
 */
import {
  ChevronDownIcon,
  MagnifyingGlassIcon,
} from "@heroicons/react/24/outline";
import { useAtomValue } from "jotai";
import React, { useMemo, useState } from "react";

import { Button, DropDownMenu } from "@haste-health/components";
import { AccessPolicyV2, Resource } from "@haste-health/fhir-types/r4/types";

import { getCapabilities } from "../../../../db/capabilities";
import {
  ACTIONS,
  Action,
  FULL,
  Matrix,
  NONE,
  Permission,
  READ_ONLY,
  RULE_ENGINE,
  grantedTypes,
  grantsAnything,
  readMatrix,
  writeMatrix,
} from "./matrix";
import { ROLE_PRESETS, presetMatrix } from "./presets";
import { Chip, PanelHint, PanelWarning } from "../shared";

const ACTION_LABELS: Record<Action, string> = {
  create: "Create",
  read: "Read",
  update: "Update",
  delete: "Delete",
};

const ROW_SHORTCUTS: { label: string; permission: Permission }[] = [
  { label: "Full", permission: FULL },
  { label: "Read", permission: READ_ONLY },
  { label: "None", permission: NONE },
];

/** The types the server serves, in order. */
export function useResourceTypes(): string[] {
  const capabilities = useAtomValue(getCapabilities);
  return useMemo(
    () =>
      (capabilities?.rest?.[0]?.resource ?? [])
        .map((resource) => resource.type as string)
        .sort((a, b) => a.localeCompare(b)),
    [capabilities],
  );
}

export function PermissionsView({
  policy,
  readOnly,
  onChange,
}: Readonly<{
  policy: AccessPolicyV2;
  readOnly: boolean;
  onChange: (resource: Resource) => void;
}>) {
  const served = useResourceTypes();
  const [filter, setFilter] = useState("");
  const [grantedOnly, setGrantedOnly] = useState(false);

  const { matrix, otherRules } = useMemo(() => readMatrix(policy), [policy]);
  const granted = useMemo(() => grantedTypes(matrix), [matrix]);

  // A type the policy grants on is a row even when this server does not serve
  // it, so the grant can be seen and taken away.
  const resourceTypes = useMemo(
    () =>
      Array.from(new Set([...served, ...granted])).sort((a, b) =>
        a.localeCompare(b),
      ),
    [served, granted],
  );

  const visible = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return resourceTypes.filter(
      (resourceType) =>
        resourceType.toLowerCase().includes(needle) &&
        (!grantedOnly || grantsAnything(matrix[resourceType])),
    );
  }, [resourceTypes, filter, grantedOnly, matrix]);

  if (policy.engine !== RULE_ENGINE) {
    return (
      <PanelHint>
        Permissions are the rules of a policy run by the{" "}
        <Chip>{RULE_ENGINE}</Chip> engine. This policy&apos;s engine is{" "}
        <Chip>{policy.engine || "not set"}</Chip>, so it has none to show.
      </PanelHint>
    );
  }

  const write = (next: Matrix) =>
    onChange(writeMatrix(policy, next) as Resource);

  const setRow = (resourceType: string, permission: Permission) =>
    write({ ...matrix, [resourceType]: permission });

  // Only the rows in view, so a filter narrows what the buttons reach.
  const setVisible = (permission: Permission) =>
    write({
      ...matrix,
      ...Object.fromEntries(visible.map((type) => [type, permission])),
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PanelHint>
        What a member or client this policy is assigned to may do, by resource
        type. Read covers search, versions and history; update covers patch.
        Anything not ticked is refused, unless another policy assigned to them
        permits it.
      </PanelHint>

      {otherRules.length > 0 && (
        <PanelWarning>
          {otherRules.length === 1
            ? "1 rule of this policy is"
            : `${otherRules.length} rules of this policy are`}{" "}
          not shown here and still{" "}
          {otherRules.length === 1 ? "applies" : "apply"}:{" "}
          {otherRules.map((rule, index) => (
            <Chip key={`${rule.name}-${index}`}>{rule.name}</Chip>
          ))}
          Edit {otherRules.length === 1 ? "it" : "them"} in the JSON view.
        </PanelWarning>
      )}

      <div className="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="relative">
          <MagnifyingGlassIcon className="pointer-events-none absolute left-2 top-2 h-3.5 w-3.5 text-ink-subtle" />
          <input
            aria-label="Filter resource types"
            className="w-56 rounded-md border border-line bg-surface py-1.5 pl-7 pr-2 text-sm placeholder:text-ink-subtle focus:border-brand-500 focus:ring-0"
            placeholder={`Filter ${resourceTypes.length} types`}
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
        </div>
        <label className="flex items-center gap-2 text-sm text-ink-body">
          <input
            type="checkbox"
            className="h-4 w-4 rounded-sm border-line-strong accent-brand-600"
            checked={grantedOnly}
            onChange={(event) => setGrantedOnly(event.target.checked)}
          />
          Granted only
        </label>
        <span className="text-sm text-ink-muted">
          {granted.length} of {resourceTypes.length} types granted
        </span>

        {!readOnly && (
          <div className="ml-auto flex items-center gap-2">
            <Button
              buttonSize="small"
              buttonType="secondary"
              disabled={visible.length === 0}
              onClick={() => setVisible(READ_ONLY)}
            >
              Read all shown
            </Button>
            <Button
              buttonSize="small"
              buttonType="secondary"
              disabled={visible.length === 0}
              onClick={() => setVisible(NONE)}
            >
              Clear shown
            </Button>
            <DropDownMenu
              links={ROLE_PRESETS.map((preset) => ({
                key: preset.id,
                label: preset.label,
                // Replaces the matrix; rules it does not show are kept.
                onClick: () => write(presetMatrix(preset, served)),
              }))}
            >
              <Button buttonSize="small" buttonType="secondary">
                <span className="flex items-center">
                  Start from a role
                  <ChevronDownIcon className="ml-1 h-3.5 w-3.5" />
                </span>
              </Button>
            </DropDownMenu>
          </div>
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-auto rounded-md border border-line">
        <table className="w-full border-collapse text-left text-sm text-ink-body">
          <thead className="sticky top-0 z-10 bg-surface-muted text-xs font-medium">
            <tr className="border-b border-line">
              <th className="px-4 py-2">Resource type</th>
              {ACTIONS.map((action) => (
                <th key={action} className="w-20 px-2 py-2 text-center">
                  {ACTION_LABELS[action]}
                </th>
              ))}
              {!readOnly && <th className="px-4 py-2 text-right">Set row</th>}
            </tr>
          </thead>
          <tbody>
            {visible.map((resourceType) => {
              const permission = matrix[resourceType] ?? NONE;
              return (
                <tr
                  key={resourceType}
                  className="border-b border-line last:border-b-0 hover:bg-surface-muted"
                >
                  <td className="px-4 py-1.5 font-medium text-ink">
                    {resourceType}
                    {!served.includes(resourceType) && (
                      <span className="ml-2 text-xs font-normal text-ink-muted">
                        not served by this project
                      </span>
                    )}
                  </td>
                  {ACTIONS.map((action) => (
                    <td key={action} className="px-2 py-1.5 text-center">
                      <input
                        type="checkbox"
                        aria-label={`${ACTION_LABELS[action]} ${resourceType}`}
                        className="h-4 w-4 rounded-sm border-line-strong align-middle accent-brand-600"
                        checked={permission[action]}
                        disabled={readOnly}
                        onChange={(event) =>
                          setRow(resourceType, {
                            ...permission,
                            [action]: event.target.checked,
                          })
                        }
                      />
                    </td>
                  ))}
                  {!readOnly && (
                    <td className="whitespace-nowrap px-4 py-1.5 text-right text-xs">
                      {ROW_SHORTCUTS.map((shortcut) => (
                        <button
                          key={shortcut.label}
                          type="button"
                          aria-label={`${shortcut.label} ${resourceType}`}
                          className="ml-3 text-ink-muted hover:text-ink hover:underline"
                          onClick={() =>
                            setRow(resourceType, shortcut.permission)
                          }
                        >
                          {shortcut.label}
                        </button>
                      ))}
                    </td>
                  )}
                </tr>
              );
            })}
            {visible.length === 0 && (
              <tr>
                <td
                  colSpan={ACTIONS.length + (readOnly ? 1 : 2)}
                  className="px-4 py-6 text-center text-ink-muted"
                >
                  {resourceTypes.length === 0
                    ? "The server lists no resource types."
                    : "No resource type matches."}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
