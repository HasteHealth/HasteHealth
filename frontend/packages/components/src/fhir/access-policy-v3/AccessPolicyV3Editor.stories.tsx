import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useState } from "react";

import type {
  AccessPolicyV3,
  OperationOutcome,
} from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";

import {
  AccessPolicyV3Editor,
  AccessPolicyV3EditorProps,
} from "./AccessPolicyV3Editor";
import type { Evaluate, PolicyCheck } from "./checks";
import { STARTERS, newPolicy } from "./model";

/**
 * Stands in for the server's `$evaluate-policy`, which the editor asks in an app:
 * reads are permitted by the first rule, anything else is denied by it. The answers
 * are canned, so they do not follow the policy as it is edited.
 */
const canned: Evaluate = async ({ request }) =>
  ({
    resourceType: "OperationOutcome",
    issue: (request.entry ?? []).flatMap((entry, index) => {
      const read = entry.request?.method === "GET";
      const issue = (where: string, text: string, diagnostics?: string) => ({
        severity: "information",
        code: "informational",
        expression: [`entry[${index}]${where}`],
        details: { text },
        diagnostics,
      });
      return [
        issue(
          "",
          read ? "permit" : "not-applicable",
          `Policy decision: ${read ? "permit" : "not-applicable"}.`,
        ),
        issue(
          ".rule[0]",
          read ? "permit" : "not-applicable",
          read ? undefined : "its target is false",
        ),
        issue(".attribute[0]", "value", "%careTeams holds 2 resources"),
      ];
    }),
  }) as unknown as OperationOutcome;

const CHECKS: PolicyCheck[] = [
  {
    id: "read",
    interaction: "read",
    resourceType: "Patient",
    resourceId: "example",
    expect: "permitted",
  },
  {
    id: "delete",
    interaction: "delete",
    resourceType: "Patient",
    resourceId: "example",
    expect: "refused",
  },
];

function Harness(props: Readonly<Partial<AccessPolicyV3EditorProps>>) {
  const [policy, setPolicy] = useState<AccessPolicyV3>(
    props.policy ?? newPolicy(),
  );
  const [checks, setChecks] = useState<PolicyCheck[]>([
    ...(props.checks ?? []),
  ]);
  return (
    <div className="flex h-[48rem] w-[76rem] flex-col overflow-auto p-4">
      <AccessPolicyV3Editor
        {...props}
        fhirVersion={props.fhirVersion ?? R4}
        policy={policy}
        onChange={setPolicy}
        checks={checks}
        onChecksChange={setChecks}
      />
    </div>
  );
}

const meta = {
  title: "FHIR/AccessPolicyV3Editor",
  component: Harness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
} satisfies Meta<typeof Harness>;

export default meta;
type Story = StoryObj<typeof meta>;

const careTeam = STARTERS.find((starter) => starter.id === "care-team")!;

/**
 * A policy with an attribute, rules that decide and one that constrains, and two
 * checks. The answers here are canned; in an app the server gives them for the
 * policy as it is edited.
 */
export const CareTeamPolicy: Story = {
  args: {
    policy: careTeam.apply({
      ...newPolicy(),
      name: "Care team nurses",
    } as AccessPolicyV3),
    checks: CHECKS,
    evaluate: canned,
  },
};

/** A new policy: nothing granted yet, and the common shapes to start from. */
export const NewPolicy: Story = {
  args: { evaluate: canned },
};

/** With no server, the policy is still edited; checks and assignments say so. */
export const WithoutAServer: Story = {
  args: { policy: careTeam.apply(newPolicy()) },
};

export const ReadOnly: Story = {
  args: {
    policy: careTeam.apply(newPolicy()),
    checks: CHECKS,
    evaluate: canned,
    readOnly: true,
  },
};
