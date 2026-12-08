import { minimalSetup } from "codemirror";
import React from "react";

import { Expression, code } from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION, R4 } from "@haste-health/fhir-types/versions";
import { FHIRPathScope } from "@haste-health/lang-fp";

import { CodeMirror, InputContainer } from "../../base";
import { FHIRPathEditor } from "../fhirpath/FHIRPathEditor";
import { XFHIRQueryEditor } from "../fhirpath/XFHIRQueryEditor";
import { EditableProps } from "../types";

export type FHIRExpressionEditableProps = EditableProps<Expression> & {
  /** What a FHIRPath or x-fhir-query expression may read. */
  scope?: FHIRPathScope;
  fhirVersion?: FHIR_VERSION;
};

const FHIRPATH = "text/fhirpath";
const X_FHIR_QUERY = "application/x-fhir-query";

const plainExtensions = [minimalSetup];

const plainTheme = {
  "&": {
    height: "100%",
    width: "100%",
  },
  "&.cm-focused": {
    outline: "0px",
  },
};

/**
 * An Expression's text, in the editor for its language: FHIRPath (the default) or
 * x-fhir-query with completion and checks, anything else (CQL) as plain text. The
 * language is kept as it is.
 */
export function FHIRExpressionEditable({
  value,
  label,
  issue,
  onChange,
  scope,
  fhirVersion = R4,
}: Readonly<FHIRExpressionEditableProps>) {
  const language = (value?.language as string | undefined) ?? FHIRPATH;
  const update = (expression: string) => {
    onChange?.({
      ...value,
      language: language as code,
      expression,
    });
  };

  let editor: React.ReactNode;
  if (language === FHIRPATH) {
    editor = (
      <FHIRPathEditor
        bare
        value={value?.expression}
        scope={scope}
        fhirVersion={fhirVersion}
        ariaLabel={label}
        onChange={update}
      />
    );
  } else if (language === X_FHIR_QUERY) {
    editor = (
      <XFHIRQueryEditor
        bare
        singleLine={false}
        value={value?.expression}
        scope={scope}
        fhirVersion={fhirVersion}
        ariaLabel={label}
        onChange={update}
      />
    );
  } else {
    editor = (
      <CodeMirror
        extensions={plainExtensions}
        value={value?.expression}
        theme={plainTheme}
        onChange={update}
      />
    );
  }

  return (
    <InputContainer hideBorder label={label} issues={issue ? [issue] : []}>
      {editor}
    </InputContainer>
  );
}
