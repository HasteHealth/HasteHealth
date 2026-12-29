import type { Element } from "@haste-health/fhir-types/r4/types";

/** Says why a primitive has no value: `masked` for a secret that is set. */
const DATA_ABSENT_REASON =
  "http://hl7.org/fhir/StructureDefinition/data-absent-reason";
/** When the secret a resource shows as set was set. */
const SECRET_SET_AT =
  "https://haste.health/fhir/StructureDefinition/secret-set-at";

/**
 * When the secret was set, read from the element a server shows in place of
 * it (`_secret`). Undefined when no secret is set.
 */
export function secretSetAt(element: Element | undefined): Date | undefined {
  const extensions = element?.extension ?? [];
  const masked = extensions.some(
    (extension) =>
      extension.url === DATA_ABSENT_REASON && extension.valueCode === "masked",
  );
  const setAt = extensions.find(
    (extension) => extension.url === SECRET_SET_AT,
  )?.valueInstant;
  const date = masked && setAt ? new Date(setAt) : undefined;

  return date && !Number.isNaN(date.getTime()) ? date : undefined;
}
