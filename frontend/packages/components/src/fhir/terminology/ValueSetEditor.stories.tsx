import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useState } from "react";

import type { ValueSet as FHIRValueSet } from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";

import {
  BOOKABLE_CHECKS,
  BOOKABLE_VISITS,
  DIABETES,
  cannedServer,
} from "./storyData";
import type { ValueSet } from "./types";
import { type CodeCheck, newValueSet } from "./valueSet";
import { ValueSetEditor, ValueSetEditorProps } from "./ValueSetEditor";

interface HarnessProps extends Partial<ValueSetEditorProps> {
  given?: ValueSet;
  givenChecks?: readonly CodeCheck[];
}

/** Holds the value set and its checks as a host would. */
function Harness({ given, givenChecks, ...props }: Readonly<HarnessProps>) {
  const [valueSet, setValueSet] = useState(
    (given ?? newValueSet()) as unknown as FHIRValueSet,
  );
  const [checks, setChecks] = useState<readonly CodeCheck[]>(givenChecks ?? []);
  return (
    <div className="flex h-[52rem] w-[84rem] flex-col overflow-auto p-4">
      <ValueSetEditor
        {...props}
        fhirVersion={props.fhirVersion ?? R4}
        valueSet={valueSet}
        onChange={setValueSet}
        checks={checks}
        onChecksChange={setChecks}
      />
    </div>
  );
}

const meta = {
  title: "FHIR/ValueSetEditor",
  component: Harness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
} satisfies Meta<typeof Harness>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Stand in for the server's `$expand`, which the editor asks in an app. */
const complete = cannedServer(true);
const limited = cannedServer(false);

/**
 * Rules of each kind: a filter, listed codes and two exclusions. The expansion
 * beside them follows the rules as they are edited, and the checks follow it.
 */
export const BookableVisits: Story = {
  args: {
    given: BOOKABLE_VISITS,
    givenChecks: BOOKABLE_CHECKS,
    server: complete,
  },
};

/** A value set that includes nothing yet. */
export const NewValueSet: Story = { args: { server: complete } };

/**
 * A server that applies no filters and no exclusions when it expands: the
 * editor finds that out by asking, and says what the preview shows too much of.
 */
export const ServerWithoutFilters: Story = {
  args: {
    given: BOOKABLE_VISITS,
    givenChecks: BOOKABLE_CHECKS,
    server: limited,
  },
};

/** A code system the project has no codes of cannot be expanded by it. */
export const SystemNotHeld: Story = {
  args: { given: DIABETES, server: complete },
};

/** With no server there is no expansion; the rules are still edited. */
export const WithoutAServer: Story = { args: { given: BOOKABLE_VISITS } };

export const ReadOnly: Story = {
  args: {
    given: BOOKABLE_VISITS,
    givenChecks: BOOKABLE_CHECKS,
    server: complete,
    readOnly: true,
  },
};
