import type { Meta, StoryObj } from "@storybook/react-webpack5";

import { FHIRSecretEditable } from "./secret";

const meta = {
  title: "Primitives/FHIRSecretEditable",
  component: FHIRSecretEditable,
  parameters: {
    layout: "centered",
  },
  tags: ["autodocs"],
} satisfies Meta<typeof FHIRSecretEditable>;

export default meta;

type Story = StoryObj<typeof meta>;

export const NotSet: Story = {
  args: {
    onChange: (value) => console.log(value),
  },
};

export const IsSet: Story = {
  args: {
    element: {
      extension: [
        {
          url: "http://hl7.org/fhir/StructureDefinition/data-absent-reason",
          valueCode: "masked",
        },
        {
          url: "https://haste.health/fhir/StructureDefinition/secret-set-at",
          valueInstant: "2026-12-15T22:08:56.158821+00:00",
        },
      ],
    },
    onChange: (value) => console.log(value),
  },
};
