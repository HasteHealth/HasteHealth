/**
 * The view of a StructureDefinition: the profile editor, whose test data the
 * server validates against the draft as it is edited.
 */
import { useAtomValue } from "jotai";
import React from "react";

import { ProfileEditor, ProfileExample } from "@haste-health/components";
import {
  Resource,
  StructureDefinition,
} from "@haste-health/fhir-types/r4/types";

import { getClient } from "../../../db/client";
import { getFHIRVersion } from "../../../db/fhirVersion";
import { registerResourceViews } from "../registry";
import { useStoredItems } from "./stored";

/** Where a profile's test data is kept in this browser, by project and profile. */
const STORAGE_PREFIX = "hh:profile-examples";

function ProfileView({
  profile,
  readOnly,
  onChange,
}: Readonly<{
  profile: StructureDefinition;
  readOnly: boolean;
  onChange: (resource: Resource) => void;
}>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  // The test data is the author's own, not part of the resource.
  const [examples, setExamples] = useStoredItems<ProfileExample>(
    STORAGE_PREFIX,
    profile.id,
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ProfileEditor
        profile={profile}
        onChange={(next) => onChange(next as Resource)}
        client={client}
        fhirVersion={fhirVersion}
        readOnly={readOnly}
        examples={examples}
        onExamplesChange={setExamples}
      />
    </div>
  );
}

registerResourceViews("StructureDefinition", {
  views: ({ resource, readOnly, onChange }) => [
    {
      id: "profile",
      title: "Profile",
      content: (
        <ProfileView
          profile={resource as StructureDefinition}
          readOnly={readOnly}
          onChange={onChange}
        />
      ),
    },
  ],
});
