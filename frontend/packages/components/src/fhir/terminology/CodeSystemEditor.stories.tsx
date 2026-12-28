import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useEffect, useState } from "react";

import type { CodeSystem as FHIRCodeSystem } from "@haste-health/fhir-types/r4/types";

import { CodeSystemEditor, CodeSystemEditorProps } from "./CodeSystemEditor";
import { newCodeSystem } from "./codeSystem";
import { VISIT_TYPES, WITH_PROBLEMS } from "./storyData";
import type { CodeSystem } from "./types";

/** A code system FHIR R4 publishes, read from the packages in the repository. */
async function published(
  bundle: "valuesets" | "v3-codesystems",
  url: string,
): Promise<CodeSystem | undefined> {
  const loaded = (await import(
    /* webpackInclude: /(valuesets|v3-codesystems)\.min\.json$/ */
    `../../../../../../artifacts/r4/hl7-core/definitions/hl7/${bundle}.min.json`
  )) as { entry: { resource: CodeSystem }[] };
  return loaded.entry.find(({ resource }) => resource.url === url)?.resource;
}

interface HarnessProps extends Partial<CodeSystemEditorProps> {
  /** Loads the code system the story opens with. */
  load?: () => Promise<CodeSystem | undefined>;
  given?: CodeSystem;
}

/** Holds the code system as a host would. */
function Harness({ load, given, ...props }: Readonly<HarnessProps>) {
  const [codeSystem, setCodeSystem] = useState<FHIRCodeSystem | undefined>(
    load
      ? undefined
      : ((given ?? newCodeSystem()) as unknown as FHIRCodeSystem),
  );
  useEffect(() => {
    // A bundle that does not load leaves the story empty.
    void load?.().then((loaded) =>
      setCodeSystem(loaded as unknown as FHIRCodeSystem),
    );
  }, [load]);
  return (
    <div className="flex h-[52rem] w-[84rem] flex-col overflow-auto p-4">
      {codeSystem && (
        <CodeSystemEditor
          {...props}
          codeSystem={codeSystem}
          onChange={setCodeSystem}
        />
      )}
    </div>
  );
}

const meta = {
  title: "FHIR/CodeSystemEditor",
  component: Harness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
} satisfies Meta<typeof Harness>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * Concepts under concepts, with designations and properties of their own. The
 * properties the code system defines are columns of the table.
 */
export const VisitTypes: Story = { args: { given: VISIT_TYPES } };

/** A code system that defines nothing yet. */
export const NewCodeSystem: Story = {};

/** What is wrong is listed above the table, and marked on the rows it is about. */
export const WithProblems: Story = { args: { given: WITH_PROBLEMS } };

// The URI FHIR names DICOM's codes by: an identifier, never requested.
const DICOM = "http://dicom.nema.org/resources/ontology/DCM"; // NOSONAR
const loadDICOM = () => published("valuesets", DICOM);

/** Three thousand concepts: only the rows in view are drawn. */
export const ManyConcepts: Story = { args: { load: loadDICOM } };

const loadActCode = () =>
  published(
    "v3-codesystems",
    "http://terminology.hl7.org/CodeSystem/v3-ActCode",
  );

/** A deep hierarchy of more than a thousand concepts, closed to start with. */
export const DeepHierarchy: Story = { args: { load: loadActCode } };

export const ReadOnly: Story = {
  args: { given: VISIT_TYPES, readOnly: true },
};
