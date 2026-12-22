import classNames from "classnames";

import {
  FHIR_VERSION,
  R4,
  releaseName,
} from "@haste-health/fhir-types/versions";

/**
 * Names the FHIR version of a project. R4, which most projects are, is quiet;
 * any later version is filled, so a project that is not R4 is seen at once.
 */
export function FHIRVersionBadge({
  fhirVersion,
  className,
}: Readonly<{ fhirVersion: FHIR_VERSION; className?: string }>) {
  const release = releaseName(fhirVersion).toUpperCase();

  return (
    <span
      className={classNames(
        "inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-xs font-medium",
        fhirVersion === R4
          ? "bg-surface-muted text-ink-body ring-1 ring-inset ring-line"
          : "bg-primary text-on-primary",
        className,
      )}
      title={`This project stores and serves FHIR ${release} resources`}
    >
      FHIR {release}
    </span>
  );
}
