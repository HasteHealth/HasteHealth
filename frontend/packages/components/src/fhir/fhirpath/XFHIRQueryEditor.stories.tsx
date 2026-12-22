import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useState } from "react";

import type { AccessPolicyV3 } from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";
import { fhirType, objectType } from "@haste-health/lang-fp";

import {
  AccessPolicyV3Site,
  accessPolicyV3OperationQuery,
  useAccessPolicyV3Scope,
} from "../access-policy-v3";
import { createStorybookClient } from "../stories.client";
import { XFHIRQueryEditor, XFHIRQueryEditorProps } from "./XFHIRQueryEditor";

/** Makes the stories editable and shows what the editor hands back. */
function XFHIRQueryEditorHarness(props: Readonly<XFHIRQueryEditorProps>) {
  const [value, setValue] = useState(props.value ?? "");
  return (
    <div className="flex w-[48rem] flex-col gap-3">
      <XFHIRQueryEditor {...props} value={value} onChange={setValue} />
      <div className="font-mono text-xs text-ink-muted">
        value: {value || "(empty)"}
      </div>
      <p className="text-xs text-ink-subtle">
        Outside <code>{"{{ }}"}</code> the search completes as the search input
        does; inside, the FHIRPath completes from the scope. Type{" "}
        <code>{"{{"}</code> to start an expression.
      </p>
    </div>
  );
}

const meta = {
  title: "FHIR/XFHIRQueryEditor",
  component: XFHIRQueryEditorHarness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
} satisfies Meta<typeof XFHIRQueryEditorHarness>;

export default meta;
type Story = StoryObj<typeof meta>;

const client = createStorybookClient();

/** A query evaluated against a Patient, as `%patient`. */
export const Query: Story = {
  args: {
    client,
    fhirVersion: R4,
    value: "Observation?subject={{%patient.id}}&code=http://loinc.org|8867-4",
    scope: {
      variables: {
        patient: { type: fhirType("Patient"), documentation: "The patient." },
      },
    },
  },
};

export const Read: Story = {
  args: {
    client,
    fhirVersion: R4,
    shape: "Read",
    value: "Practitioner/{{%principal.user}}",
    scope: {
      variables: {
        principal: {
          type: objectType({ user: {}, practitioner: {} }, "Principal"),
        },
      },
    },
  },
};

/** What the server refuses: an empty expression, an empty pair, a stray `}}`. */
export const WithProblems: Story = {
  args: {
    fhirVersion: R4,
    shape: "Parameters",
    value: "patient={{ }}&&status=active}}",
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

function PolicyQuery(
  props: Readonly<XFHIRQueryEditorProps & { site: AccessPolicyV3Site }>,
) {
  const { site, ...rest } = props;
  const scope = useAccessPolicyV3Scope(policy, site, rest.fhirVersion);
  const query =
    site.kind === "operation"
      ? accessPolicyV3OperationQuery(policy.attribute?.[site.attribute])
      : { shape: "Parameters" as const, resourceType: rest.resourceType };
  return <XFHIRQueryEditorHarness {...rest} {...query} scope={scope} />;
}

/**
 * An AccessPolicyV3 constraint's `data.search` on Patient: it substitutes
 * `%principal` values alone, so `%request` is refused.
 */
export const AccessPolicyV3Constraint: Story = {
  args: {
    client,
    fhirVersion: R4,
    resourceType: "Patient",
    value:
      "_id={{%careTeams.subject.reference.replace('Patient/', '')}}&active=true&general-practitioner={{%request.id}}",
  },
  render: (args) => <PolicyQuery {...args} site={{ kind: "data" }} />,
};

/** A principal-scope attribute's search: it reads `%principal`'s built-ins alone. */
export const AccessPolicyV3Attribute: Story = {
  args: {
    client,
    fhirVersion: R4,
    value: "participant={{%principal.practitioner}}",
  },
  render: (args) => (
    <PolicyQuery {...args} site={{ kind: "operation", attribute: 0 }} />
  ),
};
