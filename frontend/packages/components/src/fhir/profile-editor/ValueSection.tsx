/**
 * The value an element is held to: fixed (exactly this) or a pattern (at least
 * this). Codes, quantities and identifiers have fields of their own; any other
 * complex type is written as JSON.
 */
import { XMarkIcon } from "@heroicons/react/20/solid";
import React, { useEffect, useState } from "react";

import { CommitInput, useEditing } from "./controls";
import { discriminatorsOf, typeName, valueKey, valueSummary } from "./model";
import type { Element } from "./types";
import {
  AddButton,
  Choice,
  Field,
  IconButton,
  Note,
  Section,
  Segmented,
  TextArea,
  TextInput,
} from "./ui";

type Mode = "none" | "fixed" | "pattern";

/** Types that only hold other elements: a value is said of those, one by one. */
const HOLDERS = new Set(["BackboneElement", "Element", "Resource"]);

const MODES = [
  { value: "none", label: "Any value" },
  { value: "fixed", label: "Fixed" },
  { value: "pattern", label: "Pattern" },
] as const;

const NUMBERS = new Set([
  "integer",
  "integer64",
  "decimal",
  "unsignedInt",
  "positiveInt",
]);
const CODE_LIKE = new Set([
  "code",
  "uri",
  "url",
  "canonical",
  "id",
  "oid",
  "uuid",
]);
const QUANTITIES = new Set([
  "Quantity",
  "SimpleQuantity",
  "Age",
  "Count",
  "Distance",
  "Duration",
]);

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

interface Coding {
  system?: string;
  code?: string;
  display?: string;
}

/** `value` without the properties left empty, or undefined when none is left. */
function compact<T extends object>(value: T): T | undefined {
  const kept = Object.fromEntries(
    Object.entries(value).filter(
      ([, held]) =>
        held !== undefined &&
        held !== "" &&
        !(Array.isArray(held) && held.length === 0),
    ),
  );
  return Object.keys(kept).length > 0 ? (kept as T) : undefined;
}

function CodingFields({
  value,
  onChange,
  disabled,
  onRemove,
}: Readonly<{
  value: Coding;
  onChange: (value: Coding | undefined) => void;
  disabled: boolean;
  onRemove?: () => void;
}>) {
  const set = (change: Coding) => onChange(compact({ ...value, ...change }));
  return (
    <div className="flex items-end gap-2">
      <Field label="System" className="min-w-0 flex-[3]">
        <TextInput
          mono
          disabled={disabled}
          value={value.system ?? ""}
          // LOINC's system URI: an identifier FHIR fixes, shown and never requested.
          placeholder="http://loinc.org" // NOSONAR
          onChange={(event) => set({ system: event.target.value })}
        />
      </Field>
      <Field label="Code" className="min-w-0 flex-[2]">
        <TextInput
          mono
          disabled={disabled}
          value={value.code ?? ""}
          onChange={(event) => set({ code: event.target.value })}
        />
      </Field>
      <Field label="Display" className="min-w-0 flex-[2]">
        <TextInput
          disabled={disabled}
          value={value.display ?? ""}
          onChange={(event) => set({ display: event.target.value })}
        />
      </Field>
      {onRemove && !disabled && (
        <IconButton label="Remove this coding" onClick={onRemove}>
          <XMarkIcon className="h-4 w-4" />
        </IconButton>
      )}
    </div>
  );
}

function ConceptFields({
  value,
  onChange,
  disabled,
}: Readonly<{
  value: { coding?: Coding[]; text?: string };
  onChange: (value: object | undefined) => void;
  disabled: boolean;
}>) {
  // A coding being typed has nothing in it yet, so it is kept here until it has.
  const [blank, setBlank] = useState(false);
  const codings = value.coding ?? [];
  const shown: Coding[] =
    blank || codings.length === 0 ? [...codings, {}] : codings;
  // The coding still being typed has nothing in it, and is not written.
  const setCodings = (next: (Coding | undefined)[]) =>
    onChange(
      compact({
        ...value,
        coding: next.filter(
          (coding): coding is Coding =>
            coding !== undefined &&
            Object.values(coding).some(
              (part) => part !== undefined && part !== "",
            ),
        ),
      }),
    );
  return (
    <div className="flex flex-col gap-2">
      {shown.map((coding, index) => (
        <CodingFields
          // The position is the identity: a coding has no key of its own.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          value={coding}
          disabled={disabled}
          onChange={(next) => {
            if (index >= codings.length) setBlank(false);
            setCodings(shown.map((other, at) => (at === index ? next : other)));
          }}
          onRemove={
            shown.length > 1
              ? () => {
                  setBlank(false);
                  setCodings(codings.filter((_, at) => at !== index));
                }
              : undefined
          }
        />
      ))}
      {!disabled && (
        <div>
          <AddButton
            disabled={blank || codings.length === 0}
            onClick={() => setBlank(true)}
          >
            Add a coding
          </AddButton>
        </div>
      )}
      <Field label="Text">
        <TextInput
          disabled={disabled}
          value={value.text ?? ""}
          onChange={(event) =>
            onChange(compact({ ...value, text: event.target.value }))
          }
        />
      </Field>
    </div>
  );
}

function QuantityFields({
  value,
  onChange,
  disabled,
}: Readonly<{
  value: { value?: number; unit?: string; system?: string; code?: string };
  onChange: (value: object | undefined) => void;
  disabled: boolean;
}>) {
  const set = (change: object) => onChange(compact({ ...value, ...change }));
  return (
    <div className="grid grid-cols-2 gap-2">
      <Field label="Value">
        <CommitInput
          disabled={disabled}
          inputMode="decimal"
          value={value.value === undefined ? "" : String(value.value)}
          valid={(text) => text === "" || !Number.isNaN(Number(text))}
          onCommit={(text) =>
            set({ value: text === "" ? undefined : Number(text) })
          }
        />
      </Field>
      <Field label="Unit">
        <TextInput
          disabled={disabled}
          value={value.unit ?? ""}
          onChange={(event) => set({ unit: event.target.value })}
        />
      </Field>
      <Field label="System">
        <TextInput
          mono
          disabled={disabled}
          value={value.system ?? ""}
          placeholder="http://unitsofmeasure.org"
          onChange={(event) => set({ system: event.target.value })}
        />
      </Field>
      <Field label="Code">
        <TextInput
          mono
          disabled={disabled}
          value={value.code ?? ""}
          onChange={(event) => set({ code: event.target.value })}
        />
      </Field>
    </div>
  );
}

/** Any other complex value, as JSON. The profile gets it once it parses. */
function JSONField({
  value,
  onChange,
  disabled,
}: Readonly<{
  value: unknown;
  onChange: (value: unknown) => void;
  disabled: boolean;
}>) {
  const incoming = value === undefined ? "" : JSON.stringify(value, null, 2);
  const [text, setText] = useState(incoming);
  const [error, setError] = useState<string>();
  const [focused, setFocused] = useState(false);
  useEffect(() => {
    if (!focused) setText(incoming);
  }, [incoming, focused]);
  return (
    <div className="flex flex-col gap-1">
      <TextArea
        mono
        rows={5}
        aria-label="Value as JSON"
        disabled={disabled}
        value={text}
        placeholder="{ }"
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onChange={(event) => {
          setText(event.target.value);
          if (event.target.value.trim() === "") {
            setError(undefined);
            onChange(undefined);
            return;
          }
          try {
            onChange(JSON.parse(event.target.value));
            setError(undefined);
          } catch (error_) {
            setError(error_ instanceof Error ? error_.message : "Invalid JSON");
          }
        }}
      />
      {error && <span className="text-xs text-error">{error}</span>}
    </div>
  );
}

interface FieldProps {
  type: string;
  value: unknown;
  onChange: (value: unknown) => void;
  disabled: boolean;
}

function PrimitiveField({
  type,
  value,
  onChange,
  disabled,
}: Readonly<FieldProps>) {
  if (type === "boolean") {
    return (
      <Choice
        ariaLabel="Value"
        disabled={disabled}
        value={value === undefined ? "" : String(value as boolean)}
        options={[
          { value: "", label: "Choose…" },
          { value: "true", label: "true" },
          { value: "false", label: "false" },
        ]}
        onChange={(next) => onChange(next === "" ? undefined : next === "true")}
        className="w-32"
      />
    );
  }
  if (NUMBERS.has(type)) {
    return (
      <CommitInput
        aria-label="Value"
        disabled={disabled}
        inputMode="decimal"
        value={value === undefined ? "" : String(value as number)}
        valid={(text) => text === "" || !Number.isNaN(Number(text))}
        onCommit={(text) => onChange(text === "" ? undefined : Number(text))}
        className="w-40"
      />
    );
  }
  return (
    <TextInput
      aria-label="Value"
      mono={CODE_LIKE.has(type)}
      disabled={disabled}
      value={typeof value === "string" ? value : ""}
      onChange={(event) => onChange(event.target.value || undefined)}
    />
  );
}

/** The fields of a complex type that has its own. */
type ComplexFields = (
  props: Readonly<{
    value: object;
    onChange: (value: object | undefined) => void;
    disabled: boolean;
  }>,
) => React.ReactNode;

function fieldsFor(type: string): ComplexFields | undefined {
  if (type === "Coding") return CodingFields;
  if (type === "CodeableConcept") return ConceptFields;
  return QUANTITIES.has(type) ? QuantityFields : undefined;
}

export function ValueField(props: Readonly<FieldProps>) {
  const { type, value, onChange, disabled } = props;
  if (/^[a-z]/.test(type)) return <PrimitiveField {...props} />;
  const Fields = fieldsFor(type);
  // The other complex types are written as JSON.
  if (!Fields) {
    return <JSONField value={value} onChange={onChange} disabled={disabled} />;
  }
  return (
    <Fields
      value={(value ?? {}) as object}
      onChange={onChange}
      disabled={disabled}
    />
  );
}

/** The value an element holds: under which key, how, and of which type. */
function storedValue(element: Element): {
  key?: string;
  mode: Mode;
  type?: string;
} {
  for (const mode of ["fixed", "pattern"] as const) {
    const key = valueKey(element, mode);
    if (!key) continue;
    const named = key.slice(mode.length);
    const type = (element.type ?? [])
      .map(typeName)
      .find((candidate) => capitalize(candidate) === named);
    return { key, mode, type: type ?? named };
  }
  return { mode: "none" };
}

export function ValueSection() {
  const { row, element, inherited, generated, set, readOnly } = useEditing();
  const types = (element.type ?? []).map(typeName);
  const { key, mode: stored, type: storedType } = storedValue(element);
  const inheritedFixed = valueKey(inherited, "fixed");
  // An element has a pattern or a fixed value, never both: where the base gives
  // a pattern, the profile can ask for more of it and no more than that.
  const inheritedPattern = valueKey(inherited, "pattern");

  // The mode and type chosen before there is a value to hold them.
  const [chosen, setChosen] = useState<{ mode: Mode; type?: string }>({
    mode: stored,
  });
  useEffect(() => {
    setChosen({ mode: stored });
    // Another element has its own.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [row.id]);

  // Of no type, or only of types that hold elements.
  if (types.every((of) => HOLDERS.has(of))) return null;
  // The value that makes a slice what it is is asked for with the slice.
  const tellsApart = discriminatorsOf(generated, row.id).some(
    ({ type: by, path }) =>
      path === "$this" && (by === "value" || by === "pattern"),
  );
  if (tellsApart) return null;

  const mode: Mode = stored === "none" ? chosen.mode : stored;
  const type = storedType ?? chosen.type ?? types[0];
  const keyFor = (kind: Mode, of: string) => `${kind}${capitalize(of)}`;
  const value = key ? element[key] : undefined;

  const change = (nextMode: Mode, nextType: string, nextValue: unknown) => {
    setChosen({ mode: nextMode, type: nextType });
    const patch: Record<string, unknown> = {};
    if (key) patch[key] = undefined;
    if (nextMode !== "none" && nextValue !== undefined) {
      patch[keyFor(nextMode, nextType)] = nextValue;
    }
    if (Object.keys(patch).length > 0) set(patch);
  };

  return (
    <Section
      title="Value"
      description="Fixed: the value is exactly this. Pattern: the value has at least this, and may have more."
    >
      {inheritedFixed ? (
        <Note>
          The base fixes this value to{" "}
          <span className="font-mono">
            {JSON.stringify(inherited[inheritedFixed])}
          </span>
          .
        </Note>
      ) : (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <Segmented
              ariaLabel="How the value is constrained"
              value={mode}
              options={
                inheritedPattern && stored !== "fixed"
                  ? MODES.filter((one) => one.value !== "fixed")
                  : MODES
              }
              disabled={readOnly}
              onChange={(next) => change(next, type, value)}
            />
            {mode !== "none" && types.length > 1 && (
              <Choice
                ariaLabel="Type of the value"
                disabled={readOnly}
                value={type}
                options={types.map((of) => ({ value: of, label: of }))}
                // A value of one type is not a value of another.
                onChange={(next) => change(mode, next, undefined)}
                className="w-44"
              />
            )}
          </div>
          {inheritedPattern && (
            <span className="text-xs text-ink-muted">
              The base asks for at least{" "}
              <span className="font-mono">
                {valueSummary(inherited[inheritedPattern])}
              </span>
              . A profile of it can ask for more, as a pattern.
            </span>
          )}
          {mode !== "none" && (
            <ValueField
              // Fields of one element's value are not another's.
              key={`${row.id}:${type}`}
              type={type}
              value={value}
              disabled={readOnly}
              onChange={(next) => change(mode, type, next)}
            />
          )}
        </div>
      )}
    </Section>
  );
}
