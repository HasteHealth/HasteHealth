/**
 * The view of a CodeSystem: its concepts as a table that is a tree where
 * concepts hold others, with their designations and properties beside it.
 */
import React from "react";

import { CodeSystemEditor } from "@haste-health/components";
import { CodeSystem, Resource } from "@haste-health/fhir-types/r4/types";

import { registerResourceViews } from "../registry";

registerResourceViews("CodeSystem", {
  views: ({ resource, readOnly, onChange }) => [
    {
      id: "code-system",
      title: "Code system",
      content: (
        <div className="flex min-h-0 flex-1 flex-col">
          <CodeSystemEditor
            codeSystem={resource as CodeSystem}
            onChange={(next) => onChange(next as Resource)}
            readOnly={readOnly}
          />
        </div>
      ),
    },
  ],
});
