import React, { useEffect } from "react";

import {
  ValueSet,
  ValueSetExpansionContains,
  code,
  uri,
} from "@haste-health/fhir-types/r4/types";
import { releaseName } from "@haste-health/fhir-types/versions";
import * as ops from "@haste-health/generated-ops";

import { Option, Select } from "../../base/select";
import { ClientProps, EditableProps } from "../types";

export type FHIRCodeEditableProps = EditableProps<code> &
  ClientProps & {
    system?: uri;
    open?: boolean;
    filter?: (option: Option) => boolean;
  };

function flatten(item: ValueSetExpansionContains): Option[] {
  const children = item.contains?.map(flatten).flat() || [];
  if (item.code) {
    return [
      { value: item.code, label: item.display || item.code },
      ...children,
    ];
  }
  return children;
}

function valueSetToOptions(valueSet: ValueSet): Option[] {
  return valueSet.expansion?.contains?.map(flatten).flat() || [];
}

export const FHIRCodeEditable = ({
  fhirVersion,
  value,
  onChange,
  issue,
  label,
  client,
  open = false,
  system,
  required,
  filter,
}: FHIRCodeEditableProps) => {
  const [options, setOptions] = React.useState<Option[]>([]);
  useEffect(() => {
    if (system) {
      client
        .invoke_type(
          ops[releaseName(fhirVersion)].ValueSetExpand.Op,
          {},
          fhirVersion,
          "ValueSet",
          { url: system },
        )
        .then((valueSet) => {
          setOptions(valueSetToOptions(valueSet as ValueSet));
        });
    }
  }, [system, client, fhirVersion]);
  return (
    <Select
      required={required}
      value={value}
      onChange={(option) =>
        option
          ? onChange?.call(this, option.value as code)
          : onChange?.call(this, undefined)
      }
      issue={issue}
      label={label}
      open={open}
      options={filter ? options.filter(filter) : options}
    />
  );
};
