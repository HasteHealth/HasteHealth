import type { Meta, StoryObj } from "@storybook/react-webpack5";

import { Expression } from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";

import { FHIRExpressionEditable } from "./Expression";

// More on how to set up stories at: https://storybook.js.org/docs/react/writing-stories/introduction#default-export
const meta = {
  title: "Complex/FHIRExpressionEditable",
  component: FHIRExpressionEditable,
  parameters: {
    // Optional parameter to center the component in the Canvas. More info: https://storybook.js.org/docs/react/configure/story-layout
    layout: "centered",
  },
  // This component will have an automatically generated Autodocs entry: https://storybook.js.org/docs/react/writing-docs/autodocs
  tags: ["autodocs"],
} satisfies Meta<typeof FHIRExpressionEditable>;

export default meta;

type Story = StoryObj<typeof meta>;

export const Primary: Story = {
  args: {
    fhirVersion: R4,
    value: {
      expression: "$this.test",
      language: "text/fhirpath",
    } as Expression,
    label: "FP Expression",
    onChange: (value) => console.log(value),
  },
};

export const XFHIRQuery: Story = {
  args: {
    fhirVersion: R4,
    value: {
      expression: "Observation?subject={{%patient.id}}",
      language: "application/x-fhir-query",
    } as Expression,
    label: "x-fhir-query Expression",
    onChange: (value) => console.log(value),
  },
};
