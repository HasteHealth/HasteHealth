/** Inputs the profile editor's sections share, and what they all read. */
import React, {
  createContext,
  useContext,
  useEffect,
  useId,
  useState,
} from "react";

import { FHIR_VERSION } from "@haste-health/fhir-types/versions";

import type { Definitions, Element, Generated, Row } from "./types";
import { TextInput } from "./ui";

/** A canonical resource offered while its URL is typed. */
export interface CanonicalOption {
  url: string;
  label?: string;
}

/** What kind of canonical a field holds. */
export type CanonicalKind =
  /** A ValueSet. */
  | "valueset"
  /** The definition of an extension. */
  | "extension"
  /** A profile, of `type` when one is given. */
  | "profile";

/** Finds canonical resources whose name or URL starts with `text`. */
export type CanonicalLookup = (
  kind: CanonicalKind,
  text: string,
  type?: string,
) => Promise<CanonicalOption[]>;

/** The element being edited, and how to change what the profile says of it. */
export interface Editing {
  row: Row;
  /** The element as the profile leaves it. */
  element: Element;
  /** The element as the profile found it. */
  inherited: Element;
  /** What the profile itself says of the element, if anything. */
  stated: Element | undefined;
  differential: readonly Element[];
  generated: Generated;
  /** The definitions loaded so far, and what asks for one that is not. */
  definitions: Definitions;
  request: (canonicals: readonly string[]) => void;
  readOnly: boolean;
  fhirVersion: FHIR_VERSION;
  /** A prefix for the keys of new invariants. */
  keyPrefix: string;
  /** Changes what the profile says of this element; `undefined` takes it back. */
  set: (patch: Record<string, unknown>) => void;
  /**
   * Replaces the differential, for changes to more than this element. `select`
   * is the element to show after it; `of` names what is edited, when edits of
   * it that follow each other closely are taken back as one.
   */
  apply: (differential: Element[], select?: string, of?: string) => void;
  select: (id: string) => void;
}

const Context = createContext<Editing | undefined>(undefined);
const Lookup = createContext<CanonicalLookup | undefined>(undefined);

/** Supplies what canonical fields offer as their URL is typed. */
export const LookupProvider = Lookup.Provider;

export const EditingProvider = Context.Provider;

export function useEditing(): Editing {
  const editing = useContext(Context);
  if (!editing) throw new Error("Rendered outside the profile editor");
  return editing;
}

/**
 * A text input that hands on only what `valid` accepts, so that a value half
 * typed (an empty maximum, say) never reaches the profile. It shows the given
 * value again once it is left.
 */
export function CommitInput({
  value,
  valid,
  onCommit,
  onLeave = false,
  ...props
}: Readonly<
  Omit<React.ComponentProps<typeof TextInput>, "value" | "onChange"> & {
    value: string;
    valid: (text: string) => boolean;
    onCommit: (text: string) => void;
    /**
     * Commits when the field is left or Enter is pressed, not as it is typed:
     * for a value every part-typed form of which would be valid, and wrong.
     */
    onLeave?: boolean;
  }
>) {
  const [text, setText] = useState(value);
  const [focused, setFocused] = useState(false);
  useEffect(() => {
    if (!focused) setText(value);
  }, [value, focused]);
  const commit = () => {
    if (valid(text) && text !== value) onCommit(text);
  };

  return (
    <TextInput
      {...props}
      value={text}
      aria-invalid={!valid(text)}
      onFocus={() => setFocused(true)}
      onBlur={() => {
        setFocused(false);
        if (onLeave) commit();
        setText(value);
      }}
      onKeyDown={(event) => {
        if (!onLeave) return;
        if (event.key === "Enter") commit();
        if (event.key === "Escape") setText(value);
      }}
      onChange={(event) => {
        setText(event.target.value);
        if (!onLeave && valid(event.target.value)) onCommit(event.target.value);
      }}
    />
  );
}

/** A canonical URL, with the server's matching resources offered as it is typed. */
export function CanonicalInput({
  kind,
  type,
  value,
  onChange,
  disabled,
  placeholder,
  ariaLabel,
  className,
}: Readonly<{
  kind: CanonicalKind;
  type?: string;
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  placeholder?: string;
  ariaLabel?: string;
  className?: string;
}>) {
  const lookup = useContext(Lookup);
  const list = useId();
  const [options, setOptions] = useState<CanonicalOption[]>([]);

  useEffect(() => {
    if (!lookup || disabled) return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      lookup(kind, value, type)
        .then((found) => {
          if (!cancelled) setOptions(found);
        })
        .catch(() => undefined);
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [lookup, kind, type, value, disabled]);

  return (
    <>
      <TextInput
        mono
        aria-label={ariaLabel}
        list={list}
        value={value}
        disabled={disabled}
        placeholder={placeholder ?? "http://…"}
        onChange={(event) => onChange(event.target.value)}
        className={className ?? "w-full"}
      />
      <datalist id={list}>
        {options.map((option) => (
          <option key={option.url} value={option.url}>
            {option.label}
          </option>
        ))}
      </datalist>
    </>
  );
}
