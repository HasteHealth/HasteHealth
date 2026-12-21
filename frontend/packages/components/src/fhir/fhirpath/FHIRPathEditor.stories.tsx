import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useState } from "react";

import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";
import { fhirType } from "@haste-health/lang-fp";

import { useAccessPolicyV3Scope } from "../access-policy-v3";
import { FHIRPathEditor, FHIRPathEditorProps } from "./FHIRPathEditor";

/** Makes the stories editable and shows what the editor hands back. */
function FHIRPathEditorHarness(props: Readonly<FHIRPathEditorProps>) {
  const [value, setValue] = useState(props.value ?? "");
  const [submitted, setSubmitted] = useState<string>();
  return (
    <div className="flex w-[40rem] flex-col gap-3">
      <FHIRPathEditor
        {...props}
        value={value}
        onChange={setValue}
        onSubmit={setSubmitted}
      />
      <div className="font-mono text-xs text-ink-muted">
        <div>value: {value || "(empty)"}</div>
        <div>
          submitted:{" "}
          {submitted ??
            (props.singleLine ? "(press Enter)" : "(press Mod-Enter)")}
        </div>
      </div>
      <p className="text-xs text-ink-subtle">
        Type a <code>.</code> for the elements and functions of what precedes
        it, a <code>%</code> for variables. Ctrl/Cmd-Space opens the list
        anywhere and Tab accepts. Problems are underlined; hover over a name for
        its type.
      </p>
    </div>
  );
}

const meta = {
  title: "FHIR/FHIRPathEditor",
  component: FHIRPathEditorHarness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
  args: { fhirVersion: R4 },
} satisfies Meta<typeof FHIRPathEditorHarness>;

export default meta;
type Story = StoryObj<typeof meta>;

/** On a Patient: its elements, and the types of what they reach. */
export const OnAResource: Story = {
  args: {
    value: "Patient.name.where(use = 'official').given.first()",
    scope: { focus: fhirType("Patient") },
  },
};

export const SingleLine: Story = {
  args: {
    value: "generalPractitioner.resolve().ofType(Practitioner).name.family",
    scope: { focus: fhirType("Patient") },
    singleLine: true,
    placeholder: "A FHIRPath expression",
  },
};

export const ReadOnly: Story = {
  args: {
    value: "Observation.value.ofType(Quantity).value > 5",
    scope: { focus: fhirType("Observation") },
    readOnly: true,
  },
};

/** Problems: an unknown function and element, a wrong argument count. */
export const WithProblems: Story = {
  args: {
    value: "Patient.name.nope.where().frobnicate()",
    scope: { focus: fhirType("Patient") },
  },
};

const policy = {
  resourceType: "AccessPolicyV3",
  combining: "deny-overrides",
  attribute: [
    {
      attributeId: "careTeams",
      scope: "principal",
      operation: {
        type: "search-type",
        resourceType: "CareTeam",
        parameters: "participant={{%principal.practitioner}}",
      },
    },
  ],
} as unknown as AccessPolicyV3;

function PolicyTarget(props: Readonly<FHIRPathEditorProps>) {
  const scope = useAccessPolicyV3Scope(
    policy,
    { kind: "target" },
    props.fhirVersion,
  );
  return <FHIRPathEditorHarness {...props} scope={scope} />;
}

/**
 * An AccessPolicyV3 rule target: `%request`, `%principal` and the policy's
 * principal-scope attributes. `%target` is request-scope, which a target cannot
 * read.
 */
export const AccessPolicyV3Target: Story = {
  args: {
    value:
      "%request.type = 'read' and %request.resource_type = 'Patient'\nand %careTeams.subject.exists() and %target.exists()",
  },
  render: (args) => <PolicyTarget {...args} />,
};
