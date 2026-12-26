/**
 * Slicing: dividing the values of a repeating element (or the types of a choice)
 * into named slices, each with constraints of its own. The sliced element says how
 * a value is matched to a slice (the discriminators); the slices are then elements
 * in the tree like any other. Extensions are sliced by their URL, so adding one is
 * naming its definition.
 */
import { TrashIcon, XMarkIcon } from "@heroicons/react/20/solid";
import React, { useEffect, useState } from "react";

import { CanonicalInput, CommitInput, useEditing } from "./controls";
import {
  addSlice,
  cardinality,
  constrain,
  discriminatorsOf,
  elementAt,
  heldValue,
  holderId,
  isPrimitive,
  isSlice,
  lastSegment,
  maxOf,
  ownSliceName,
  removeConstraints,
  removeSlicing,
  renameSlice,
  typeName,
  typeSummary,
  valueSummary,
  withoutVersion,
} from "./model";
import type {
  Discriminator,
  DiscriminatorType,
  Element,
  Slicing,
  SlicingRules,
} from "./types";
import {
  AddButton,
  Checkbox,
  Choice,
  Field,
  IconButton,
  Note,
  Section,
  Segmented,
  TextInput,
} from "./ui";
import { ValueField } from "./ValueSection";

const SLICE_NAME = /^[A-Za-z0-9\-_[\]@]+$/;

/** FHIR's name for each, and how what is at the path is matched to the slice's. */
const DISCRIMINATORS: { value: DiscriminatorType; label: string }[] = [
  { value: "value", label: "value: exactly equal" },
  { value: "pattern", label: "pattern: contains" },
  { value: "exists", label: "exists: present or absent" },
  { value: "type", label: "type: of a type" },
  { value: "profile", label: "profile: fits a profile" },
];

const RULES = [
  { value: "open", label: "Open" },
  { value: "closed", label: "Closed" },
  { value: "openAtEnd", label: "Open at end" },
] as const;

const RULES_MEANING: Record<SlicingRules, string> = {
  open: "Values that match no slice are allowed.",
  closed: "Every value must match a slice.",
  openAtEnd: "Values that match no slice are allowed after the ones that do.",
};

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function isExtension(element: Element): boolean {
  return /\.(extension|modifierExtension)$/.test(element.path);
}

/** How values of `element` are most often told apart, by its type. */
function suggested(element: Element): Discriminator {
  if (element.path.endsWith("[x]")) return { type: "type", path: "$this" };
  switch (element.type?.[0]?.code) {
    case "CodeableConcept":
    case "Coding":
      return { type: "pattern", path: "$this" };
    case "Identifier":
    case "ContactPoint":
      return { type: "value", path: "system" };
    case "BackboneElement":
      return { type: "pattern", path: "code" };
    default:
      return { type: "value", path: "" };
  }
}

/** A name for the slice of an extension, from the end of its URL. */
function nameFor(url: string): string {
  const whole = withoutVersion(url);
  // Without the slashes it ends with.
  let end = whole.length;
  while (end > 0 && whole[end - 1] === "/") end--;
  return whole
    .slice(whole.lastIndexOf("/", end - 1) + 1, end)
    .replace(/[^A-Za-z0-9\-_]/g, "-");
}

function useSlices(holder: string): Element[] {
  const { generated } = useEditing();
  return generated.elements.filter(
    (element) =>
      isSlice(element.id as string) &&
      holderId(element.id as string) === holder,
  );
}

/** What tells `slice` apart, in a few characters for each discriminator. */
function useMatchSummary(): (slice: Element) => string {
  const { generated, definitions } = useEditing();
  return (slice) =>
    discriminatorsOf(generated, slice.id as string)
      .map(({ path }) => {
        const found = elementAt(generated, definitions, slice, path);
        const held = "element" in found ? heldValue(found.element) : undefined;
        if (!held) return undefined;
        const value = `${held.kind === "fixed" ? "=" : "~"} ${valueSummary(held.value)}`;
        return path === "$this" ? value : `${path} ${value}`;
      })
      .filter((said) => said !== undefined)
      .join(", ");
}

/** The slices of the element, each a way to it in the tree. */
function Slices({ holder }: Readonly<{ holder: string }>) {
  const { generated, differential, apply, select, readOnly } = useEditing();
  const slices = useSlices(holder);
  const matchOf = useMatchSummary();
  if (slices.length === 0) {
    return <p className="text-xs text-ink-muted">No slices yet.</p>;
  }
  return (
    <ul className="flex flex-col divide-y divide-line rounded-md border border-line bg-surface">
      {slices.map((slice) => {
        const id = slice.id as string;
        // What it is: the value that tells it apart, or else its type.
        const what = matchOf(slice) || typeSummary(slice);
        return (
          <li key={id} className="flex items-center gap-2 px-2 py-1">
            <button
              type="button"
              onClick={() => select(id)}
              className="min-w-0 flex-1 truncate text-left font-mono text-xs font-semibold text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
            >
              {lastSegment(id).slice}
            </button>
            <span className="font-mono text-xs text-ink-muted">
              {cardinality(slice)}
            </span>
            <span
              className="max-w-48 truncate font-mono text-xs text-ink-muted"
              title={what}
            >
              {what}
            </span>
            {!readOnly && generated.added.has(id) && (
              <IconButton
                label={`Remove the slice ${lastSegment(id).slice}`}
                onClick={() =>
                  apply(removeConstraints(differential, generated, id), holder)
                }
              >
                <TrashIcon className="h-4 w-4" />
              </IconButton>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function AddExtension() {
  const { element, differential, apply } = useEditing();
  const slices = useSlices(element.id as string);
  const [url, setUrl] = useState("");
  const [name, setName] = useState<string>();
  const sliceName = name ?? nameFor(url);
  const taken = slices.some(
    (slice) => lastSegment(slice.id as string).slice === sliceName,
  );
  const ready = url.trim() !== "" && SLICE_NAME.test(sliceName) && !taken;

  return (
    <div className="flex flex-col gap-2 rounded-md border border-dashed border-line-strong p-2">
      <Field label="Definition of the extension">
        <CanonicalInput
          kind="extension"
          value={url}
          onChange={setUrl}
          placeholder="http://hl7.org/fhir/StructureDefinition/…"
        />
      </Field>
      <div className="flex items-end gap-2">
        <Field
          label="Slice name"
          hint={taken ? "already used" : undefined}
          className="min-w-0 flex-1"
        >
          <TextInput
            mono
            value={sliceName}
            onChange={(event) => setName(event.target.value)}
          />
        </Field>
        <AddButton
          disabled={!ready}
          onClick={() => {
            const id = `${element.id}:${sliceName}`;
            apply(
              addSlice(differential, element, sliceName, {
                max: maxOf(element.max) < 1 ? element.max : "1",
                type: [{ code: "Extension", profile: [url.trim()] }],
              }),
              id,
            );
            setUrl("");
            setName(undefined);
          }}
        >
          Add extension
        </AddButton>
      </div>
    </div>
  );
}

function AddSlice() {
  const { element, differential, apply } = useEditing();
  const slices = useSlices(element.id as string);
  const [name, setName] = useState("");
  const names = new Set(
    slices.map((slice) => lastSegment(slice.id as string).slice),
  );

  // A slice of a choice is one of its types, and is named for it.
  if (element.path.endsWith("[x]")) {
    const stem = lastSegment(element.path).name.slice(0, -3);
    const open = (element.type ?? []).filter(
      (type) => !names.has(stem + capitalize(type.code)),
    );
    if (open.length === 0) return null;
    return (
      <div className="flex flex-wrap gap-1.5">
        {open.map((type) => {
          const sliceName = stem + capitalize(type.code);
          return (
            <AddButton
              key={type.code}
              onClick={() =>
                apply(
                  addSlice(differential, element, sliceName, { type: [type] }),
                  `${element.id}:${sliceName}`,
                )
              }
            >
              {sliceName}
            </AddButton>
          );
        })}
      </div>
    );
  }

  const ready = SLICE_NAME.test(name) && !names.has(name);
  const add = () => {
    if (!ready) return;
    apply(addSlice(differential, element, name), `${element.id}:${name}`);
    setName("");
  };
  return (
    <div className="flex items-center gap-2">
      <TextInput
        mono
        aria-label="Name of the new slice"
        placeholder="Name of the new slice"
        value={name}
        onChange={(event) => setName(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") add();
        }}
        className="min-w-0 flex-1"
      />
      <AddButton disabled={!ready} onClick={add}>
        Add slice
      </AddButton>
    </div>
  );
}

function Discriminators({
  slicing,
  fixed,
  onChange,
}: Readonly<{
  slicing: Slicing;
  /** The base's, which a profile may not change. */
  fixed: boolean;
  onChange: (discriminator: Discriminator[]) => void;
}>) {
  const { readOnly } = useEditing();
  const discriminators = slicing.discriminator ?? [];
  const disabled = readOnly || fixed;
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-ink-body">
        Told apart by{" "}
        <span className="font-normal text-ink-muted">
          a value matches the slice whose element at this path it agrees with
        </span>
      </span>
      {discriminators.map((discriminator, index) => (
        <div
          // The position is the identity: a discriminator has no key of its own.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          className="flex items-center gap-2"
        >
          <Choice
            ariaLabel="Kind of discriminator"
            disabled={disabled}
            value={discriminator.type}
            options={DISCRIMINATORS}
            onChange={(type) =>
              onChange(
                discriminators.map((other, at) =>
                  at === index ? { ...other, type } : other,
                ),
              )
            }
            className="w-56 shrink-0"
          />
          <TextInput
            mono
            aria-label="Path of the discriminator"
            placeholder="$this, system, coding.code…"
            disabled={disabled}
            value={discriminator.path}
            onChange={(event) =>
              onChange(
                discriminators.map((other, at) =>
                  at === index ? { ...other, path: event.target.value } : other,
                ),
              )
            }
            className="min-w-0 flex-1"
          />
          {!disabled && (
            <IconButton
              label="Remove this discriminator"
              onClick={() =>
                onChange(discriminators.filter((_, at) => at !== index))
              }
            >
              <XMarkIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      ))}
      {!disabled && (
        <div>
          <AddButton
            onClick={() =>
              onChange([...discriminators, { type: "value", path: "" }])
            }
          >
            Add a discriminator
          </AddButton>
        </div>
      )}
    </div>
  );
}

/** Whether the values of `element` can be divided into slices at all. */
export function sliceable(element: Element, inherited: Element): boolean {
  const id = element.id as string;
  if (!id.includes(".") || isSlice(id)) return false;
  return (
    element.slicing !== undefined ||
    maxOf(inherited.max) > 1 ||
    (element.path.endsWith("[x]") && (inherited.type ?? []).length > 1)
  );
}

export function SlicingSection() {
  const { element, inherited, generated, differential, set, apply, readOnly } =
    useEditing();
  const id = element.id as string;
  if (!sliceable(element, inherited)) return null;

  if (isExtension(element)) {
    return (
      <Section
        title="Extensions"
        description="Each extension the profile uses is a slice of this element, matched by the URL of its definition."
      >
        <Slices holder={id} />
        {!readOnly && <AddExtension />}
      </Section>
    );
  }

  const slicing = element.slicing;
  if (!slicing) {
    return (
      <Section
        title="Slicing"
        description="Divide the values of this element into named slices, each with its own cardinality and constraints."
        actions={
          !readOnly && (
            <AddButton
              onClick={() =>
                set({
                  slicing: {
                    discriminator: [suggested(element)],
                    rules: "open",
                  },
                })
              }
            >
              Slice this element
            </AddButton>
          )
        }
      >
        {null}
      </Section>
    );
  }

  const own = inherited.slicing === undefined;
  const update = (change: Partial<Slicing>) => {
    const next: Slicing = { ...slicing, ...change };
    if (!next.description) delete next.description;
    if (!next.ordered) delete next.ordered;
    set({ slicing: next });
  };

  return (
    <Section
      title="Slicing"
      actions={
        !readOnly &&
        own && (
          <AddButton
            onClick={() =>
              apply(removeSlicing(differential, generated, element))
            }
          >
            Remove slicing
          </AddButton>
        )
      }
    >
      {!own && (
        <Note>
          The base slices this element. A profile can add slices and close the
          slicing, but not change how the slices are told apart.
        </Note>
      )}
      <Discriminators
        slicing={slicing}
        fixed={!own}
        onChange={(discriminator) => update({ discriminator })}
      />
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Segmented
          ariaLabel="Whether other values are allowed"
          value={slicing.rules}
          options={RULES}
          disabled={readOnly}
          onChange={(rules) => update({ rules })}
        />
        <Checkbox
          label="Slices come in order"
          checked={slicing.ordered === true}
          disabled={readOnly || !own}
          onChange={(ordered) => update({ ordered })}
        />
      </div>
      <p className="text-xs text-ink-muted">{RULES_MEANING[slicing.rules]}</p>
      <Field label="Slices">
        <Slices holder={id} />
      </Field>
      {!readOnly && <AddSlice />}
    </Section>
  );
}

const PRESENCE = [
  { value: "present", label: "Present" },
  { value: "absent", label: "Absent" },
] as const;

/** Whether a slice has the element, as its cardinality says. */
function presenceOf(target: Element): "present" | "absent" | "" {
  if ((target.min ?? 0) >= 1) return "present";
  return target.max === "0" ? "absent" : "";
}

/** What a discriminator asks of the element it points at, and how to say it. */
interface MatchProps {
  discriminator: Discriminator;
  /** The element at the discriminator's path. */
  target: Element;
  /** How that element is named in a sentence. */
  at: React.ReactNode;
  write: (patch: Record<string, unknown>) => void;
}

/** A slice told apart by whether it has the element. */
function PresenceMatch({
  discriminator,
  target,
  at,
  write,
}: Readonly<MatchProps>) {
  const { readOnly } = useEditing();
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-ink-body">
      <span>In this slice {at} is</span>
      <Segmented
        ariaLabel={`Whether ${discriminator.path} is present`}
        value={presenceOf(target)}
        options={PRESENCE}
        disabled={readOnly}
        onChange={(next) =>
          write(
            next === "present"
              ? { min: 1, max: undefined }
              : { min: undefined, max: "0" },
          )
        }
      />
    </div>
  );
}

/** A slice told apart by the type of the element. */
function TypeMatch({ discriminator, target, at, write }: Readonly<MatchProps>) {
  const { readOnly } = useEditing();
  const types = target.type ?? [];
  const one = types.length === 1;
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-ink-body">
      <span>In this slice {at} is a</span>
      <Choice
        ariaLabel={`Type of ${discriminator.path}`}
        disabled={readOnly || one}
        value={one ? types[0].code : ""}
        options={[
          ...(one ? [] : [{ value: "", label: "Choose…" }]),
          ...types.map((type) => ({ value: type.code, label: type.code })),
        ]}
        onChange={(code) => {
          const type = types.find((other) => other.code === code);
          if (type) write({ type: [type] });
        }}
        className="w-44"
      />
    </div>
  );
}

/** A slice told apart by the value of the element, fixed or a pattern. */
function ValueMatch({
  discriminator,
  target,
  at,
  write,
  shown,
}: Readonly<MatchProps & { shown: React.ReactNode }>) {
  const { readOnly } = useEditing();
  const types = target.type ?? [];
  const held = heldValue(target);
  const named = held?.key.slice(held.kind.length);
  const type = named
    ? (types.map(typeName).find((other) => capitalize(other) === named) ??
      named)
    : typeName(types[0]);
  // A value is exact where it can be: a code, a URL. A pattern says at least.
  const exact = discriminator.type === "value" && isPrimitive(type);
  const kind = held?.kind ?? (exact ? "fixed" : "pattern");
  const bound =
    !held && target.binding?.strength === "required" && target.binding.valueSet;
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-xs text-ink-body">
        A value is in this slice when{" "}
        {discriminator.path === "$this" ? "it" : at}{" "}
        {kind === "fixed" ? "is exactly" : "has at least"}
      </span>
      <ValueField
        key={`${target.id}:${type}`}
        type={type}
        value={held?.value}
        disabled={readOnly}
        onChange={(next) =>
          write({
            ...(held ? { [held.key]: undefined } : {}),
            ...(next === undefined
              ? {}
              : { [`${kind}${capitalize(type)}`]: next }),
          })
        }
      />
      {bound && (
        <span className="text-xs text-ink-muted">
          Without a value here, it is one of the codes of{" "}
          <span className="font-mono">{bound}</span>.
        </span>
      )}
      {shown}
    </div>
  );
}

/** What one discriminator asks of the slice, edited where it is asked. */
function Match({ discriminator }: Readonly<{ discriminator: Discriminator }>) {
  const {
    element,
    generated,
    definitions,
    request,
    differential,
    apply,
    select,
  } = useEditing();
  const { type: by, path } = discriminator;
  const found = elementAt(generated, definitions, element, path);
  const missing = "missing" in found ? found.missing : undefined;
  useEffect(() => {
    if (missing) request([missing]);
  }, [missing, request]);

  const itself = path === "$this";
  const at = <span className="font-mono">{itself ? "the value" : path}</span>;
  if (!("element" in found)) {
    return (
      <p className="text-xs text-ink-muted">
        {missing ? (
          <>Reading what {at} is…</>
        ) : (
          <>
            By {by} of {at}, which is constrained in the tree.
          </>
        )}
      </p>
    );
  }
  const target = found.element;
  const asked: MatchProps = {
    discriminator,
    target,
    at,
    write: (patch) => apply(constrain(differential, generated, target, patch)),
  };
  const typed = (target.type ?? []).length > 0;
  if (by === "exists") return <PresenceMatch {...asked} />;
  if (by === "type" && typed) return <TypeMatch {...asked} />;

  const shown = !itself && (
    <button
      type="button"
      onClick={() => select(target.id as string)}
      className="self-start text-xs font-medium text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
    >
      Show {path} in the tree
    </button>
  );
  if ((by === "value" || by === "pattern") && typed) {
    return <ValueMatch {...asked} shown={shown} />;
  }
  return (
    <div className="flex flex-col gap-1 text-xs text-ink-body">
      <span>
        Told apart by the {by} of {at}.
      </span>
      {shown}
    </div>
  );
}

/**
 * What makes a value one of this slice: the discriminators of the sliced element
 * say where to look, and the slice says what is there.
 */
export function MatchSection() {
  const { row, generated } = useEditing();
  const discriminators = discriminatorsOf(generated, row.id);
  if (row.kind !== "slice" || discriminators.length === 0) return null;
  return (
    <Section
      title="What is in this slice"
      description="How a value is told to be of this slice, by what the sliced element says to look at."
    >
      {discriminators.map((discriminator) => (
        <Match
          key={`${discriminator.type}:${discriminator.path}`}
          discriminator={discriminator}
        />
      ))}
    </Section>
  );
}

/** The name of a slice, and removing it. */
export function SliceSection() {
  const { row, generated, differential, apply, readOnly } = useEditing();
  if (row.kind !== "slice") return null;
  const id = row.id;
  const holder = holderId(id) as string;
  // Of a slice of a slice, the part that is its own: it stays in the slice it is of.
  const name = ownSliceName(id) as string;
  const siblings = new Set(
    generated.elements
      .filter(
        (element) =>
          holderId(element.id as string) === holder && element.id !== id,
      )
      .map((element) => ownSliceName(element.id as string)),
  );

  return (
    <Section title="Slice">
      {row.removable ? (
        <div className="flex items-end gap-2">
          <Field label="Name" className="min-w-0 flex-1">
            <CommitInput
              mono
              // Every start of a name is a name: it is taken when it is whole.
              onLeave
              disabled={readOnly}
              value={name}
              valid={(text) => SLICE_NAME.test(text) && !siblings.has(text)}
              onCommit={(text) => {
                if (text === name) return;
                apply(
                  renameSlice(differential, id, text),
                  `${id.slice(0, id.length - name.length)}${text}`,
                );
              }}
            />
          </Field>
          {!readOnly && (
            <AddButton
              onClick={() =>
                apply(removeConstraints(differential, generated, id), holder)
              }
            >
              Remove slice
            </AddButton>
          )}
        </div>
      ) : (
        <Note>
          The base defines this slice. It can be constrained here but not
          removed; set its maximum to 0 to forbid it.
        </Note>
      )}
    </Section>
  );
}
