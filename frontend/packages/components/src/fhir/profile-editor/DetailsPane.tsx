/**
 * What a profile is, apart from its elements: how it is named and found, what it
 * is a profile of, and what it is for.
 */
import { XMarkIcon } from "@heroicons/react/20/solid";
import React, { useId, useState } from "react";

import { CanonicalInput } from "./controls";
import { kindOf, retyped, withBase, withUrl } from "./model";
import type { TypeNames } from "./server";
import type { Profile } from "./types";
import {
  AddButton,
  Checkbox,
  Choice,
  Field,
  IconButton,
  Note,
  TextArea,
  TextInput,
} from "./ui";

const CORE = "http://hl7.org/fhir/StructureDefinition/";

const STATUSES = [
  { value: "draft", label: "Draft" },
  { value: "active", label: "Active" },
  { value: "retired", label: "Retired" },
  { value: "unknown", label: "Unknown" },
];

/** Where an extension may be used: `StructureDefinition.context`. */
interface Context {
  type: "element" | "fhirpath" | "extension";
  expression: string;
}

const CONTEXTS = [
  { value: "element", label: "On the element" },
  { value: "fhirpath", label: "Where this FHIRPath selects" },
  { value: "extension", label: "Inside the extension" },
] as const;

/** The places the extension the profile defines may be used. */
function Contexts({
  contexts,
  readOnly,
  onChange,
}: Readonly<{
  contexts: readonly Context[];
  readOnly: boolean;
  onChange: (contexts: Context[]) => void;
}>) {
  const update = (index: number, change: Partial<Context>) =>
    onChange(
      contexts.map((context, at) =>
        at === index ? { ...context, ...change } : context,
      ),
    );
  return (
    <div className="flex flex-col gap-2 rounded-md border border-line bg-surface p-2">
      <span className="text-xs font-medium text-ink-body">
        Where the extension may be used{" "}
        <span className="font-normal text-ink-muted">
          Element for anywhere, or a type or an element: Patient,
          Observation.code
        </span>
      </span>
      {contexts.map((context, index) => (
        <div
          // The position is the identity: a context has no key of its own.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          className="flex items-center gap-2"
        >
          <Choice
            ariaLabel="How the place is named"
            disabled={readOnly}
            value={context.type}
            options={CONTEXTS}
            onChange={(type) => update(index, { type })}
            className="w-52 shrink-0"
          />
          <TextInput
            mono
            aria-label="Where"
            disabled={readOnly}
            value={context.expression}
            placeholder="Patient"
            // As it is typed, spaces and all: a FHIRPath expression has them.
            onChange={(event) =>
              update(index, { expression: event.target.value })
            }
            onBlur={() => {
              const trimmed = context.expression.trim();
              if (trimmed !== context.expression) {
                update(index, { expression: trimmed });
              }
            }}
            className="min-w-0 flex-1"
          />
          {!readOnly && contexts.length > 1 && (
            <IconButton
              label="Remove this place"
              onClick={() => onChange(contexts.filter((_, at) => at !== index))}
            >
              <XMarkIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      ))}
      {!readOnly && (
        <div>
          <AddButton
            onClick={() =>
              onChange([...contexts, { type: "element", expression: "" }])
            }
          >
            Add a place
          </AddButton>
        </div>
      )}
    </div>
  );
}

export interface DetailsPaneProps {
  profile: Profile;
  onChange: (profile: Profile) => void;
  readOnly: boolean;
  /** The types a profile can be of. */
  types: TypeNames;
  /** How many elements the profile constrains, which a change of type would drop. */
  constrained: number;
}

export function DetailsPane({
  profile,
  onChange,
  readOnly,
  types,
  constrained,
}: Readonly<DetailsPaneProps>) {
  const list = useId();
  const [type, setType] = useState(profile.type ?? "");
  const [base, setBase] = useState(profile.baseDefinition ?? "");

  const set = (change: Partial<Profile>) => {
    const next: Profile = { ...profile, ...change };
    for (const [key, value] of Object.entries(change)) {
      if (value === "" || value === undefined) delete next[key];
    }
    onChange(next);
  };
  const retype = (nextType: string, nextBase: string) =>
    onChange(
      retyped(profile, nextType, nextBase, kindOf(nextType, types.resources)),
    );
  const changed = type !== (profile.type ?? "");
  const rebased = base !== (profile.baseDefinition ?? "");

  return (
    <div className="flex flex-col gap-3">
      <Field label="Name" hint="for code: letters, digits and underscores">
        <TextInput
          mono
          disabled={readOnly}
          value={profile.name ?? ""}
          onChange={(event) => set({ name: event.target.value })}
        />
      </Field>
      <Field label="Title">
        <TextInput
          disabled={readOnly}
          value={profile.title ?? ""}
          onChange={(event) => set({ title: event.target.value })}
        />
      </Field>
      <Field label="Canonical URL" hint="what a resource's meta.profile names">
        <TextInput
          mono
          disabled={readOnly}
          value={profile.url ?? ""}
          placeholder="http://example.org/fhir/StructureDefinition/…"
          onChange={(event) => onChange(withUrl(profile, event.target.value))}
        />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Status">
          <Choice
            ariaLabel="Status"
            disabled={readOnly}
            value={profile.status ?? "draft"}
            options={STATUSES}
            onChange={(status) => set({ status })}
          />
        </Field>
        <Field label="Version">
          <TextInput
            mono
            disabled={readOnly}
            value={profile.version ?? ""}
            placeholder="1.0.0"
            onChange={(event) => set({ version: event.target.value })}
          />
        </Field>
      </div>
      <Checkbox
        label="Experimental"
        hint="For testing, not for real use."
        checked={profile.experimental === true}
        disabled={readOnly}
        onChange={(experimental) =>
          set({ experimental: experimental ? true : undefined })
        }
      />

      <div className="flex flex-col gap-2 rounded-md border border-line bg-surface p-2">
        <div className="flex items-end gap-2">
          <Field label="Profile of" className="min-w-0 flex-1">
            <TextInput
              mono
              list={list}
              disabled={readOnly}
              value={type}
              onChange={(event) => {
                setType(event.target.value);
                setBase(CORE + event.target.value);
              }}
            />
            <datalist id={list}>
              {types.names.map((name) => (
                <option key={name} value={name} />
              ))}
            </datalist>
          </Field>
        </div>
        <Field
          label="Derived from"
          hint="the type's definition, or another profile of it"
        >
          <CanonicalInput
            kind="profile"
            type={type}
            value={base}
            disabled={readOnly}
            placeholder={`${CORE}…`}
            onChange={setBase}
          />
        </Field>
        {(changed || rebased) && !readOnly && (
          <div className="flex flex-wrap items-center gap-2">
            <AddButton
              disabled={type.trim() === "" || base.trim() === ""}
              onClick={() =>
                changed
                  ? retype(type.trim(), base.trim())
                  : onChange(withBase(profile, base.trim()))
              }
            >
              {changed ? `Make it a profile of ${type}` : "Change the base"}
            </AddButton>
            <AddButton
              onClick={() => {
                setType(profile.type ?? "");
                setBase(profile.baseDefinition ?? "");
              }}
            >
              Cancel
            </AddButton>
          </div>
        )}
        {changed && constrained > 0 && (
          <Note tone="warning">
            The profile constrains {constrained}{" "}
            {constrained === 1 ? "element" : "elements"} of {profile.type}.
            Changing the type drops them.
          </Note>
        )}
      </div>

      {profile.type === "Extension" && (
        <Contexts
          contexts={(profile.context as Context[] | undefined) ?? []}
          readOnly={readOnly}
          onChange={(context) => set({ context })}
        />
      )}

      <Field label="Publisher">
        <TextInput
          disabled={readOnly}
          value={profile.publisher ?? ""}
          onChange={(event) => set({ publisher: event.target.value })}
        />
      </Field>
      <Field label="Description">
        <TextArea
          rows={3}
          disabled={readOnly}
          value={profile.description ?? ""}
          onChange={(event) => set({ description: event.target.value })}
        />
      </Field>
      <Field label="Purpose">
        <TextArea
          rows={2}
          disabled={readOnly}
          value={profile.purpose ?? ""}
          onChange={(event) => set({ purpose: event.target.value })}
        />
      </Field>
    </div>
  );
}
