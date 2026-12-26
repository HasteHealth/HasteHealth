/** The panes of the code system editor that are about the code system as a whole. */
import { TrashIcon } from "@heroicons/react/20/solid";
import React from "react";

import {
  PROPERTY_TYPES,
  STANDARD_PROPERTIES,
  addProperty,
  countConcepts,
  propertyUse,
  removeProperty,
  setProperty,
  withContent,
} from "./codeSystem";
import { Metadata } from "./Metadata";
import type { CodeSystem, Problem, PropertyType } from "./types";
import {
  AddButton,
  Choice,
  DraftInput,
  Field,
  IconButton,
  Note,
  TextInput,
} from "./ui";

/** How many concepts have a property, as a sentence. */
function usage(used: number): string {
  if (used === 0) return "No concept has it yet.";
  return `${used} ${used === 1 ? "concept has" : "concepts have"} it.`;
}

const TYPES = PROPERTY_TYPES.map((type) => ({ value: type, label: type }));

/** The properties the concepts of the code system may carry. */
export function PropertiesPane({
  codeSystem,
  problems,
  onChange,
  readOnly,
}: Readonly<{
  codeSystem: CodeSystem;
  problems: ReadonlyMap<string, Problem[]>;
  onChange: (codeSystem: CodeSystem) => void;
  readOnly: boolean;
}>) {
  const definitions = codeSystem.property ?? [];
  const use = propertyUse(codeSystem);
  const defined = new Set(definitions.map((definition) => definition.code));
  const standard = STANDARD_PROPERTIES.filter(
    (property) => !defined.has(property.code),
  );
  const free = () => {
    let name = "property";
    for (let suffix = 2; defined.has(name); suffix++)
      name = `property${suffix}`;
    return name;
  };

  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-ink-muted">
        A property is something recorded of every concept that has it: whether
        it is still in use, what it is a kind of, a value from another system.
        Each can be shown as a column of the table.
      </p>
      {definitions.map((definition, index) => {
        const used = use.get(definition.code) ?? 0;
        return (
          <div
            // A definition being renamed keeps its place.
            // eslint-disable-next-line react/no-array-index-key
            key={index}
            className="flex flex-col gap-2 rounded-md border border-line bg-surface p-2"
          >
            {(problems.get(`property:${index}`) ?? []).map((problem) => (
              <Note key={problem.message} tone={problem.severity}>
                {problem.message}
              </Note>
            ))}
            <div className="flex items-end gap-2">
              <Field label="Code" className="flex-1">
                <DraftInput
                  mono
                  disabled={readOnly}
                  title="Taken when the field is left: the values concepts have of it follow"
                  value={definition.code}
                  // The values of a property are found by its code, so it is
                  // not another's, nor one while it is half typed.
                  valid={(text) =>
                    text.trim() !== "" &&
                    !/\s/.test(text) &&
                    !definitions.some(
                      (other, at) => at !== index && other.code === text,
                    )
                  }
                  onCommit={(code) =>
                    onChange(setProperty(codeSystem, index, { code }))
                  }
                />
              </Field>
              <Field label="Type">
                <Choice
                  ariaLabel="Type"
                  disabled={readOnly}
                  value={definition.type}
                  options={TYPES}
                  onChange={(type: PropertyType) =>
                    onChange(setProperty(codeSystem, index, { type }))
                  }
                  className="w-28"
                />
              </Field>
              {!readOnly && (
                <span className="mb-0.5 flex">
                  <IconButton
                    label={
                      used > 0
                        ? `Remove the property and its values on ${used} concepts`
                        : "Remove the property"
                    }
                    onClick={() => onChange(removeProperty(codeSystem, index))}
                  >
                    <TrashIcon className="h-4 w-4" />
                  </IconButton>
                </span>
              )}
            </div>
            <Field label="Description">
              <TextInput
                disabled={readOnly}
                value={definition.description ?? ""}
                onChange={(event) =>
                  onChange(
                    setProperty(codeSystem, index, {
                      description: event.target.value,
                    }),
                  )
                }
              />
            </Field>
            <span className="text-xs text-ink-muted">{usage(used)}</span>
          </div>
        );
      })}
      {!readOnly && (
        <div className="flex flex-wrap items-center gap-2">
          <AddButton
            onClick={() =>
              onChange(
                addProperty(codeSystem, { code: free(), type: "string" }),
              )
            }
          >
            Add property
          </AddButton>
          {standard.length > 0 && (
            <Choice
              ariaLabel="Add a property FHIR defines"
              value=""
              options={[
                { value: "", label: "Add one FHIR defines…" },
                ...standard.map((property) => ({
                  value: property.code,
                  label: `${property.code} (${property.type})`,
                })),
              ]}
              onChange={(code) => {
                const property = standard.find((one) => one.code === code);
                if (property) onChange(addProperty(codeSystem, property));
              }}
              className="w-56"
            />
          )}
        </div>
      )}
    </div>
  );
}

const CONTENT = [
  { value: "complete", label: "Complete: every concept is here" },
  { value: "fragment", label: "Fragment: some of the concepts" },
  { value: "example", label: "Example: a few, to show what they are like" },
  { value: "not-present", label: "Not present: the concepts are elsewhere" },
  { value: "supplement", label: "Supplement: adds to another code system" },
];

/** Whether codes that differ only by case are different codes. */
const CASE = [
  { value: "", label: "Not said" },
  { value: "true", label: "Case sensitive: Abc and abc are two codes" },
  { value: "false", label: "Not case sensitive: Abc and abc are one code" },
];

const HIERARCHY = [
  { value: "", label: "Not said" },
  { value: "is-a", label: "Is a: each is a kind of what holds it" },
  { value: "part-of", label: "Part of: each is a part of what holds it" },
  { value: "grouped-by", label: "Grouped by: what holds them only groups" },
  { value: "classified-with", label: "Classified with: each in one class" },
];

/** What names and describes the code system, and what its concepts are. */
export function CodeSystemDetails({
  codeSystem,
  onChange,
  readOnly,
}: Readonly<{
  codeSystem: CodeSystem;
  onChange: (codeSystem: CodeSystem) => void;
  readOnly: boolean;
}>) {
  const set = (change: Partial<CodeSystem>) => {
    const next: CodeSystem = { ...codeSystem, ...change };
    for (const [key, value] of Object.entries(change)) {
      if (value === "" || value === undefined) delete next[key];
    }
    onChange(next);
  };
  const here = countConcepts(codeSystem.concept);
  return (
    <div className="flex flex-col gap-3">
      <Metadata
        resource={codeSystem}
        onChange={set}
        readOnly={readOnly}
        urlHint="what a Coding's system names"
        urlPlaceholder="http://example.org/fhir/CodeSystem/…"
      />
      <Field label="Content">
        <Choice
          ariaLabel="Content"
          disabled={readOnly}
          value={codeSystem.content ?? ""}
          options={CONTENT}
          onChange={(content) => onChange(withContent(codeSystem, content))}
        />
      </Field>
      {codeSystem.content !== "complete" && (
        <Field
          label="Concepts in all"
          hint={`how many the code system defines; ${here} ${here === 1 ? "is" : "are"} here`}
        >
          <DraftInput
            inputMode="numeric"
            disabled={readOnly}
            placeholder="Not said"
            value={
              codeSystem.count === undefined ? "" : String(codeSystem.count)
            }
            valid={(text) => text === "" || /^\d+$/.test(text)}
            onCommit={(text) =>
              set({ count: text === "" ? undefined : Number(text) })
            }
            className="w-32"
          />
        </Field>
      )}
      {codeSystem.content === "supplement" && (
        <Field label="Supplements" hint="the code system it adds to">
          <TextInput
            mono
            disabled={readOnly}
            value={codeSystem.supplements ?? ""}
            onChange={(event) => set({ supplements: event.target.value })}
          />
        </Field>
      )}
      <Field
        label="What it means to be under a concept"
        hint="when concepts hold others"
      >
        <Choice
          ariaLabel="Hierarchy meaning"
          disabled={readOnly}
          value={codeSystem.hierarchyMeaning ?? ""}
          options={HIERARCHY}
          onChange={(hierarchyMeaning) => set({ hierarchyMeaning })}
        />
      </Field>
      <Field
        label="Case of the codes"
        hint="not said, they are taken to differ by case"
      >
        <Choice
          ariaLabel="Case of the codes"
          disabled={readOnly}
          value={
            codeSystem.caseSensitive === undefined
              ? ""
              : String(codeSystem.caseSensitive)
          }
          options={CASE}
          onChange={(value) =>
            set({ caseSensitive: value === "" ? undefined : value === "true" })
          }
        />
      </Field>
      <Field
        label="Value set of every code"
        hint="the canonical of a value set that holds them all"
      >
        <TextInput
          mono
          disabled={readOnly}
          value={codeSystem.valueSet ?? ""}
          placeholder="http://example.org/fhir/ValueSet/…"
          onChange={(event) => set({ valueSet: event.target.value })}
        />
      </Field>
    </div>
  );
}
