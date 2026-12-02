import React from "react";

import { Reference } from "@haste-health/fhir-types/r4/types";

export type FHIRReferenceReadOnlyProps = {
  value: Reference;
};

export const FHIRReferenceReadOnly = ({
  value,
}: Readonly<FHIRReferenceReadOnlyProps>) => {
  const [resourceType, id] = (value?.reference ?? "").split("/");

  return (
    <span
      className="inline-flex items-center gap-1.5 whitespace-nowrap"
      title={value?.reference}
    >
      {resourceType && (
        <span className="rounded-sm bg-primary-soft px-1.5 py-0.5 text-[10px] font-medium leading-none text-brand-700 dark:text-brand-300">
          {resourceType}
        </span>
      )}
      {/* A display is prose; without one the id or the reference shows. */}
      <span
        className={
          value?.display == null ? "font-mono text-ink-body" : "text-ink-body"
        }
      >
        {value?.display ?? id ?? value?.reference}
      </span>
    </span>
  );
};
