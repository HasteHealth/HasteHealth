/** What a code system says of one concept, and where the concept is in it. */
import {
  ArrowDownIcon,
  ArrowLeftIcon,
  ArrowRightIcon,
  ArrowUpIcon,
  ArrowUturnLeftIcon,
  NoSymbolIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/20/solid";
import classNames from "classnames";
import React from "react";

import {
  type ConceptRow,
  isDateTime,
  propertyValues,
  withPropertyValue,
} from "./codeSystem";
import type { Move } from "./ConceptGrid";
import type {
  Coding,
  Concept,
  Designation,
  Problem,
  PropertyDefinition,
} from "./types";
import {
  AddButton,
  Choice,
  DraftInput,
  Field,
  IconButton,
  Note,
  Pill,
  Section,
  TextArea,
  TextInput,
} from "./ui";

/**
 * What a designation is for. FHIR's own value set of uses names SNOMED CT's
 * two; nearly every designation HL7 publishes says "display" instead, from its
 * terminology's code system of uses.
 */
const USES: readonly { label: string; use: Coding }[] = [
  {
    label: "Display",
    use: {
      system: "http://terminology.hl7.org/CodeSystem/designation-usage",
      code: "display",
    },
  },
  {
    label: "Preferred in its language",
    use: {
      system: "http://terminology.hl7.org/CodeSystem/hl7TermMaintInfra",
      code: "preferredForLanguage",
    },
  },
  {
    label: "Fully specified name",
    use: {
      system: "http://snomed.info/sct",
      code: "900000000000003001",
      display: "Fully specified name",
    },
  },
  {
    label: "Synonym",
    use: {
      system: "http://snomed.info/sct",
      code: "900000000000013009",
      display: "Synonym",
    },
  },
];

/** What names a use among the options: its system and its code. */
function useKey(use: Coding | undefined): string {
  return use ? `${use.system ?? ""}|${use.code ?? ""}` : "";
}

/** The uses to choose from, with the one a designation has when it is another. */
function useOptions(held: Coding | undefined) {
  const options = [
    { value: "", label: "Any use" },
    ...USES.map(({ label, use }) => ({ value: useKey(use), label })),
  ];
  const key = useKey(held);
  return options.some((option) => option.value === key)
    ? options
    : [...options, { value: key, label: held?.display ?? held?.code ?? key }];
}

function Designations({
  designations,
  onChange,
  readOnly,
}: Readonly<{
  designations: readonly Designation[];
  onChange: (designations: Designation[]) => void;
  readOnly: boolean;
}>) {
  const set = (index: number, patch: Partial<Designation>) =>
    onChange(
      designations.map((designation, at) => {
        if (at !== index) return designation;
        const next = { ...designation, ...patch };
        if (!next.language) delete next.language;
        if (!next.use) delete next.use;
        return next;
      }),
    );
  return (
    <Section
      title="Designations"
      description="Other ways to say the concept: in another language, or for another use."
      actions={
        !readOnly && (
          <AddButton onClick={() => onChange([...designations, { value: "" }])}>
            Add designation
          </AddButton>
        )
      }
    >
      {designations.map((designation, index) => (
        // Designations have no identity but their place.
        // eslint-disable-next-line react/no-array-index-key
        <div key={index} className="flex items-center gap-2">
          <TextInput
            mono
            aria-label="Language"
            placeholder="en"
            title="The language, as a code: en, es, fr-CA"
            disabled={readOnly}
            value={designation.language ?? ""}
            onChange={(event) => set(index, { language: event.target.value })}
            className="w-16 shrink-0"
          />
          <Choice
            ariaLabel="Use"
            disabled={readOnly}
            value={useKey(designation.use)}
            options={useOptions(designation.use)}
            onChange={(key) => {
              // A use that is not one of these stays as the designation has it.
              if (key === useKey(designation.use)) return;
              set(index, {
                use: USES.find(({ use }) => useKey(use) === key)?.use,
              });
            }}
            className="w-40 shrink-0"
          />
          <TextInput
            aria-label="Text"
            placeholder="What it is called"
            disabled={readOnly}
            value={designation.value}
            onChange={(event) => set(index, { value: event.target.value })}
            className="min-w-0 flex-1"
          />
          {!readOnly && (
            <IconButton
              label="Remove designation"
              onClick={() =>
                onChange(designations.filter((_, at) => at !== index))
              }
            >
              <XMarkIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      ))}
    </Section>
  );
}

const INTEGER = /^-?\d+$/;
const DECIMAL = /^-?\d+(\.\d+)?([eE][+-]?\d+)?$/;

/** Whether what is typed is a value of the type, or nothing: no value. */
function typed(type: PropertyDefinition["type"], text: string): boolean {
  if (text === "") return true;
  if (type === "integer") return INTEGER.test(text);
  if (type === "decimal") return DECIMAL.test(text);
  if (type === "dateTime") return isDateTime(text);
  return type !== "code" || !/\s/.test(text);
}

/** What is typed for a value of a property, as the value its type holds. */
function parsed(type: PropertyDefinition["type"], text: string): unknown {
  if (text === "") return undefined;
  return type === "integer" || type === "decimal" ? Number(text) : text;
}

function written(value: unknown): string {
  if (value !== null && typeof value === "object") {
    return (value as Coding).code ?? "";
  }
  return value === undefined ? "" : String(value as string | number | boolean);
}

const BOOLEANS = [
  { value: "", label: "Not said" },
  { value: "true", label: "true" },
  { value: "false", label: "false" },
] as const;

const PLACEHOLDERS: Partial<Record<PropertyDefinition["type"], string>> = {
  dateTime: "2026-01-31",
  integer: "0",
  decimal: "0.0",
};

interface PropertyFieldProps {
  definition: PropertyDefinition;
  values: readonly unknown[];
  /** Sets the value at `index`; `undefined` takes it away. */
  onChange: (index: number, value: unknown) => void;
  readOnly: boolean;
}

/** A property that is true, false or not said of the concept. */
function BooleanField({
  definition,
  values,
  onChange,
  readOnly,
}: Readonly<PropertyFieldProps>) {
  return (
    <Choice
      ariaLabel={definition.code}
      disabled={readOnly}
      value={values.length > 0 ? String(values[0]) : ""}
      options={BOOLEANS}
      onChange={(next) =>
        onChange(0, next === "" ? undefined : next === "true")
      }
      className="w-32"
    />
  );
}

/** A code of another system: the system, and the code in it. */
function CodingField({
  label,
  value,
  onChange,
  readOnly,
}: Readonly<{
  label: string;
  value: Coding | undefined;
  onChange: (value: Coding | undefined) => void;
  readOnly: boolean;
}>) {
  const set = (change: Partial<Coding>) => {
    const next: Coding = { ...value, ...change };
    // What a code is called is said of that code, not of the one typed over it.
    if (change.code !== undefined && change.code !== value?.code) {
      delete next.display;
    }
    if (!next.system) delete next.system;
    if (!next.code) delete next.code;
    onChange(next.code || next.system ? next : undefined);
  };
  return (
    <div className="flex flex-col gap-0.5">
      <div className="flex gap-1">
        <DraftInput
          mono
          aria-label={`${label}: system`}
          disabled={readOnly}
          placeholder="System: http://…"
          value={value?.system ?? ""}
          onCommit={(system) => set({ system })}
          className="min-w-0 flex-1"
        />
        <DraftInput
          mono
          aria-label={`${label}: code`}
          disabled={readOnly}
          placeholder="Code"
          value={value?.code ?? ""}
          valid={(text) => !/\s/.test(text)}
          onCommit={(code) => set({ code })}
          className="w-28 shrink-0"
        />
      </div>
      {value?.display && (
        <span className="text-xs text-ink-muted">{value.display}</span>
      )}
    </div>
  );
}

/** The values a concept has for one property, with room for one more. */
function PropertyField(props: Readonly<PropertyFieldProps>) {
  const { definition, values, onChange, readOnly } = props;
  const { type } = definition;
  if (type === "boolean") return <BooleanField {...props} />;
  const numeric = type === "integer" || type === "decimal";
  // An input for each value, and one more to add another in.
  const slots = readOnly ? values : [...values, undefined];
  return (
    <div className="flex flex-col gap-1">
      {slots.map((value, index) =>
        type === "Coding" ? (
          <CodingField
            // A value has no identity but its place, which typing keeps.
            // eslint-disable-next-line react/no-array-index-key
            key={index}
            label={definition.code}
            value={value as Coding | undefined}
            readOnly={readOnly}
            onChange={(next) => onChange(index, next)}
          />
        ) : (
          <DraftInput
            // eslint-disable-next-line react/no-array-index-key
            key={index}
            mono={!numeric && type !== "string"}
            aria-label={definition.code}
            inputMode={numeric ? "decimal" : undefined}
            disabled={readOnly}
            placeholder={
              index === 0 ? (PLACEHOLDERS[type] ?? type) : "Another value"
            }
            title={
              type === "dateTime"
                ? "A year, a month or a day, or a day and a time to the second with its zone: 2026-01-31T09:30:00Z"
                : undefined
            }
            value={written(value)}
            valid={(text) => typed(type, text)}
            onCommit={(text) => onChange(index, parsed(type, text))}
            className="placeholder:font-sans"
          />
        ),
      )}
    </div>
  );
}

/** What the button that retires a concept, or takes that back, does. */
function retireLabel(retired: boolean, retirable: boolean): string {
  if (retired) return "Say the concept is in use again";
  return retirable
    ? "Say the concept is no longer in use: what was recorded with the code still means it"
    : "A concept is said to be no longer in use with a property coded inactive or status, and this code system uses both codes for something else";
}

export interface ConceptInspectorProps {
  row: ConceptRow;
  /** The properties the code system defines. */
  properties: readonly PropertyDefinition[];
  problems: readonly Problem[];
  readOnly: boolean;
  /** The code system says the concept is no longer in use. */
  retired: boolean;
  /** The code system has a way to say a concept is no longer in use. */
  retirable: boolean;
  onChange: (patch: Partial<Concept>) => void;
  onAddChild: () => void;
  onMove: (move: Move) => void;
  onRemove: () => void;
  /** Says the concept is no longer in use, or that it is again. */
  onRetire: (retired: boolean) => void;
  /** Defines a property the concept has that the code system does not. */
  onDefine: (code: string) => void;
}

export function ConceptInspector({
  row,
  properties,
  problems,
  readOnly,
  retired,
  retirable,
  onChange,
  onAddChild,
  onMove,
  onRemove,
  onRetire,
  onDefine,
}: Readonly<ConceptInspectorProps>) {
  const { concept } = row;
  const defined = new Set(properties.map((property) => property.code));
  const undefinedCodes = [
    ...new Set((concept.property ?? []).map((property) => property.code)),
  ].filter((code) => !defined.has(code));

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="flex min-w-0 items-center gap-2 text-sm font-semibold text-ink">
          <span
            className={classNames("truncate font-mono", {
              "line-through": retired,
            })}
          >
            {concept.code || "No code"}
          </span>
          {retired && <Pill>not in use</Pill>}
        </h3>
        {!readOnly && (
          <div className="flex items-center gap-1">
            <AddButton onClick={onAddChild}>Add under it</AddButton>
            <IconButton label="Move up" onClick={() => onMove("up")}>
              <ArrowUpIcon className="h-4 w-4" />
            </IconButton>
            <IconButton label="Move down" onClick={() => onMove("down")}>
              <ArrowDownIcon className="h-4 w-4" />
            </IconButton>
            <IconButton
              label="Put under the concept above"
              onClick={() => onMove("in")}
            >
              <ArrowRightIcon className="h-4 w-4" />
            </IconButton>
            <IconButton
              label="Put beside the concept that holds it"
              disabled={row.path.length < 2}
              onClick={() => onMove("out")}
            >
              <ArrowLeftIcon className="h-4 w-4" />
            </IconButton>
            <IconButton
              label={retireLabel(retired, retirable)}
              disabled={!retired && !retirable}
              onClick={() => onRetire(!retired)}
            >
              {retired ? (
                <ArrowUturnLeftIcon className="h-4 w-4" />
              ) : (
                <NoSymbolIcon className="h-4 w-4" />
              )}
            </IconButton>
            <IconButton
              label={
                row.children > 0
                  ? "Remove the concept and those under it"
                  : "Remove the concept"
              }
              onClick={onRemove}
            >
              <TrashIcon className="h-4 w-4" />
            </IconButton>
          </div>
        )}
      </div>

      {problems.map((problem, index) => (
        <Note
          // Two designations, or two properties, may have the same problem.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          tone={problem.severity === "error" ? "error" : "warning"}
        >
          {problem.message}
        </Note>
      ))}

      <div className="flex flex-col gap-3">
        <Field label="Code" hint="what a resource records">
          <TextInput
            mono
            disabled={readOnly}
            value={concept.code}
            onChange={(event) => onChange({ code: event.target.value })}
          />
        </Field>
        <Field label="Display" hint="what a person is shown">
          <TextInput
            disabled={readOnly}
            value={concept.display ?? ""}
            onChange={(event) => onChange({ display: event.target.value })}
          />
        </Field>
        <Field label="Definition" hint="what the concept means">
          <TextArea
            disabled={readOnly}
            value={concept.definition ?? ""}
            onChange={(event) => onChange({ definition: event.target.value })}
          />
        </Field>
      </div>

      <Designations
        designations={concept.designation ?? []}
        readOnly={readOnly}
        onChange={(designation) => onChange({ designation })}
      />

      <Section
        title="Properties"
        description={
          properties.length === 0
            ? "The code system defines no properties yet: add them under Properties."
            : "What the code system records of each concept."
        }
      >
        {properties.map((definition) => (
          <Field
            key={definition.code}
            label={definition.code}
            hint={definition.description}
          >
            <PropertyField
              definition={definition}
              values={propertyValues(concept, definition.code)}
              readOnly={readOnly}
              onChange={(index, value) =>
                onChange({
                  property: withPropertyValue(
                    concept,
                    definition,
                    index,
                    value,
                  ),
                })
              }
            />
          </Field>
        ))}
        {undefinedCodes.map((code) => (
          <div
            key={code}
            className="flex items-center justify-between gap-2 text-xs text-ink-body"
          >
            <span className="min-w-0 truncate">
              <span className="font-mono font-medium">{code}</span>:{" "}
              {propertyValues(concept, code).map(written).join(", ")}
            </span>
            {!readOnly && (
              <AddButton onClick={() => onDefine(code)}>
                Define the property
              </AddButton>
            )}
          </div>
        ))}
      </Section>
    </div>
  );
}
