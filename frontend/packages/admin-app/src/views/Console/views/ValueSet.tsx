/**
 * The view of a ValueSet: the rules that say which codes it holds, beside the
 * codes the server expands the draft to as it is edited.
 */
import { useAtomValue } from "jotai";
import React from "react";

import { CodeCheck, ValueSetEditor } from "@haste-health/components";
import { Resource, ValueSet } from "@haste-health/fhir-types/r4/types";

import { getClient } from "../../../db/client";
import { getFHIRVersion } from "../../../db/fhirVersion";
import { registerResourceViews } from "../registry";
import { useStoredItems } from "./stored";

/** Where a value set's checks are kept in this browser, by project and value set. */
const STORAGE_PREFIX = "hh:value-set-checks";

function ValueSetView({
  valueSet,
  readOnly,
  onChange,
}: Readonly<{
  valueSet: ValueSet;
  readOnly: boolean;
  onChange: (resource: Resource) => void;
}>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  // The checks are the author's own, not part of the resource.
  const [checks, setChecks] = useStoredItems<CodeCheck>(
    STORAGE_PREFIX,
    valueSet.id,
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ValueSetEditor
        valueSet={valueSet}
        onChange={(next) => onChange(next as Resource)}
        client={client}
        fhirVersion={fhirVersion}
        readOnly={readOnly}
        checks={checks}
        onChecksChange={setChecks}
      />
    </div>
  );
}

registerResourceViews("ValueSet", {
  views: ({ resource, readOnly, onChange }) => [
    {
      id: "value-set",
      title: "Value set",
      content: (
        <ValueSetView
          valueSet={resource as ValueSet}
          readOnly={readOnly}
          onChange={onChange}
        />
      ),
    },
  ],
});
