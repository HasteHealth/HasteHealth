/** Inputs the value set editor's panes share. */
import React, {
  createContext,
  useContext,
  useEffect,
  useId,
  useState,
} from "react";

import type { CanonicalOption, TerminologyServer } from "./server";
import { TextInput } from "./ui";

const Lookup = createContext<TerminologyServer["lookup"]>(undefined);

/** Supplies what canonical fields offer as their URL is typed. */
export const LookupProvider = Lookup.Provider;

/**
 * Code systems a project rarely holds, yet value sets often draw on. Each is
 * named by the URI FHIR fixes for it: an identifier that is offered and never
 * requested, which SonarQube is told where it takes one for a link.
 */
export const KNOWN_SYSTEMS: readonly CanonicalOption[] = [
  { url: "http://snomed.info/sct", label: "SNOMED CT" },
  { url: "http://loinc.org", label: "LOINC" }, // NOSONAR
  { url: "http://www.nlm.nih.gov/research/umls/rxnorm", label: "RxNorm" },
  { url: "http://hl7.org/fhir/sid/icd-10-cm", label: "ICD-10-CM" },
  { url: "http://hl7.org/fhir/sid/icd-10", label: "ICD-10" },
  { url: "http://www.ama-assn.org/go/cpt", label: "CPT" }, // NOSONAR
  { url: "http://hl7.org/fhir/sid/cvx", label: "CVX" },
  { url: "http://hl7.org/fhir/sid/ndc", label: "NDC" },
  { url: "http://unitsofmeasure.org", label: "UCUM" },
];

/**
 * The canonical URL of a code system or a value set, with the server's
 * resources whose name starts as typed offered beside `always`.
 */
export function CanonicalInput({
  type,
  value,
  onChange,
  always = [],
  disabled,
  placeholder,
  ariaLabel,
  className,
}: Readonly<{
  type: "CodeSystem" | "ValueSet";
  value: string;
  onChange: (value: string) => void;
  /** What is offered whatever is typed. */
  always?: readonly CanonicalOption[];
  disabled?: boolean;
  placeholder?: string;
  ariaLabel?: string;
  className?: string;
}>) {
  const lookup = useContext(Lookup);
  const list = useId();
  const [found, setFound] = useState<CanonicalOption[]>([]);

  useEffect(() => {
    if (!lookup || disabled) return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      lookup(type, value)
        .then((options) => {
          if (!cancelled) setFound(options);
        })
        .catch(() => undefined);
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [lookup, type, value, disabled]);

  const offered = new Set(found.map((option) => option.url));
  return (
    <>
      <TextInput
        mono
        aria-label={ariaLabel}
        list={list}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
        className={className ?? "w-full"}
      />
      <datalist id={list}>
        {[...found, ...always.filter((option) => !offered.has(option.url))].map(
          (option) => (
            <option key={option.url} value={option.url}>
              {option.label}
            </option>
          ),
        )}
      </datalist>
    </>
  );
}
