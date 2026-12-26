import type { Meta, StoryObj } from "@storybook/react-webpack5";
import React, { useEffect, useState } from "react";

import type { StructureDefinition } from "@haste-health/fhir-types/r4/types";
import { R4 } from "@haste-health/fhir-types/versions";

import type { ProfileExample, ValidateResource } from "./examples";
import type { ResolveDefinition } from "./hooks";
import { newProfile } from "./model";
import { ProfileEditor, ProfileEditorProps } from "./ProfileEditor";
import type { Profile } from "./types";

const US_CORE = "http://hl7.org/fhir/us/core/StructureDefinition/";

/**
 * The definitions an app reads from its server, read here from the packages in
 * the repository: FHIR R4's own, and US Core 7.0.0's.
 */
let loading: Promise<Map<string, Profile>> | undefined;
function definitions(): Promise<Map<string, Profile>> {
  loading ??= (async () => {
    const byUrl = new Map<string, Profile>();
    const bundles = await Promise.all(
      ["profiles-resources", "profiles-types", "extension-definitions"].map(
        (name) =>
          import(
            /* webpackInclude: /(profiles-resources|profiles-types|extension-definitions)\.min\.json$/ */
            `../../../../../../artifacts/r4/hl7-core/definitions/hl7/${name}.min.json`
          ) as Promise<{ entry: { resource: Profile }[] }>,
      ),
    );
    for (const bundle of bundles) {
      for (const { resource } of bundle.entry) {
        if (resource.resourceType === "StructureDefinition" && resource.url) {
          byUrl.set(resource.url, resource);
        }
      }
    }
    return byUrl;
  })();
  return loading;
}

/** A profile or extension of US Core, by the end of its URL. */
async function usCore(id: string): Promise<Profile | undefined> {
  try {
    const loaded = (await import(
      /* webpackInclude: /StructureDefinition-us-core-(patient|race|ethnicity|tribal-affiliation|birthsex|sex|genderIdentity)\.json$/ */
      `../../../../../../artifacts/r4/hl7.fhir.us.core-7.0.0/StructureDefinition-${id}.json`
    )) as { default?: Profile } & Profile;
    return loaded.default ?? loaded;
  } catch {
    return undefined;
  }
}

const resolve: ResolveDefinition = async (canonical) =>
  canonical.startsWith(US_CORE)
    ? usCore(canonical.slice(US_CORE.length))
    : (await definitions()).get(canonical);

/**
 * Stands in for the server's `$validate-resource`, which the editor asks in an
 * app: a Patient conforms when it has a name and an identifier. The answers are
 * canned, so they do not follow the profile as it is edited.
 */
const canned: ValidateResource = async ({ resource }) => {
  const patient = resource as { name?: unknown[]; identifier?: unknown[] };
  const missing = (["identifier", "name"] as const).filter(
    (element) => !patient[element]?.length,
  );
  return {
    issue:
      missing.length === 0
        ? [
            {
              severity: "information",
              diagnostics: "The resource conforms to the profile.",
            },
          ]
        : missing.map((element) => ({
            severity: "error",
            diagnostics: `Element: 'Patient.${element}' Minimum number of required values not met. Required: 1, Found: 0`,
            location: [`/${element}`],
          })),
  };
};

const EXAMPLES: ProfileExample[] = [
  {
    id: "complete",
    name: "A patient with a name and an MRN",
    expect: "conforms",
    resource: JSON.stringify(
      {
        resourceType: "Patient",
        identifier: [
          { system: "http://hospital.example.org/mrn", value: "12345" },
        ],
        name: [{ family: "Shaw", given: ["Amy"] }],
        gender: "female",
      },
      null,
      2,
    ),
  },
  {
    id: "nameless",
    name: "No name",
    expect: "fails",
    resource: JSON.stringify(
      {
        resourceType: "Patient",
        identifier: [
          { system: "http://hospital.example.org/mrn", value: "12345" },
        ],
      },
      null,
      2,
    ),
  },
  {
    id: "bare",
    name: "Expected to conform, but has nothing",
    expect: "conforms",
    resource: JSON.stringify({ resourceType: "Patient" }, null, 2),
  },
];

type HarnessProps = Partial<ProfileEditorProps> & {
  /** A profile to start from, read from the packages in the repository. */
  load?: () => Promise<Profile | undefined>;
};

function Harness({ load, ...props }: Readonly<HarnessProps>) {
  const [profile, setProfile] = useState<StructureDefinition | undefined>(
    load
      ? undefined
      : (props.profile ?? (newProfile() as unknown as StructureDefinition)),
  );
  const [examples, setExamples] = useState<ProfileExample[]>([
    ...(props.examples ?? []),
  ]);
  useEffect(() => {
    void load?.().then((loaded) =>
      setProfile(loaded as unknown as StructureDefinition),
    );
  }, [load]);
  return (
    <div className="flex h-[52rem] w-[84rem] flex-col overflow-auto p-4">
      {profile && (
        <ProfileEditor
          resolve={resolve}
          {...props}
          fhirVersion={props.fhirVersion ?? R4}
          profile={profile}
          onChange={setProfile}
          examples={examples}
          onExamplesChange={setExamples}
        />
      )}
    </div>
  );
}

const meta = {
  title: "FHIR/ProfileEditor",
  component: Harness,
  tags: ["autodocs"],
  parameters: { layout: "centered" },
} satisfies Meta<typeof Harness>;

export default meta;
type Story = StoryObj<typeof meta>;

const loadUSCorePatient = () => usCore("us-core-patient");
const loadPatient = async () =>
  (await definitions()).get("http://hl7.org/fhir/StructureDefinition/Patient");

/**
 * The US Core Patient profile: required and must-support elements, sliced
 * identifiers and telecoms, extensions for race and ethnicity, and bindings. The
 * validation answers here are canned; in an app the server gives them for the
 * profile as it is edited.
 */
export const USCorePatient: Story = {
  args: { load: loadUSCorePatient, examples: EXAMPLES, validate: canned },
};

/** A new profile: every element as the base has it, and nothing constrained yet. */
export const NewProfile: Story = {
  args: { validate: canned },
};

/** With no way to validate, the profile is still edited; the test data says so. */
export const WithoutAServer: Story = {
  args: { load: loadUSCorePatient, examples: EXAMPLES },
};

export const ReadOnly: Story = {
  args: {
    load: loadUSCorePatient,
    examples: EXAMPLES,
    validate: canned,
    readOnly: true,
  },
};

/** The definition of a type is shown as it is, and not edited. */
export const TypeDefinition: Story = {
  args: { load: loadPatient },
};

/** A profile whose base definition the project does not have. */
export const BaseNotFound: Story = {
  args: {
    profile: {
      ...newProfile(),
      baseDefinition:
        "http://example.org/fhir/StructureDefinition/not-installed",
    } as unknown as StructureDefinition,
  },
};
