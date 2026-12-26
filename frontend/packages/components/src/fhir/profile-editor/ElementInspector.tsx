/**
 * What the profile says of one element, section by section: how many, of which
 * type, held to which value, bound to which codes, sliced how, and under which
 * rules. Each section shows the element as it stands and what the base allows.
 */
import { TrashIcon } from "@heroicons/react/20/solid";
import React, { useState } from "react";

import { FHIRPathEditor } from "../fhirpath/FHIRPathEditor";
import { CanonicalInput, CommitInput, useEditing } from "./controls";
import { cardinality, maxOf, resetElement, typeName } from "./model";
import { MatchSection, SliceSection, SlicingSection } from "./SlicingSection";
import { TypeSection } from "./TypeSection";
import type { Binding, BindingStrength, Invariant, Problem } from "./types";
import {
  AddButton,
  Checkbox,
  Choice,
  Field,
  IconButton,
  Note,
  Pill,
  Section,
  TextArea,
  TextInput,
} from "./ui";
import { ValueSection } from "./ValueSection";

const PRESETS = ["0..1", "1..1", "0..*", "1..*", "0..0"];

function CardinalitySection() {
  const { row, element, inherited, set, readOnly } = useEditing();
  if (!row.id.includes(".")) return null;
  // A slice the profile adds may be absent whatever the element it slices
  // requires: it starts out so. One the base defines keeps its minimum.
  const floor = inherited.min ?? 0;
  const ceiling = maxOf(inherited.max);
  const allowed = (preset: string) => {
    const [min, max] = preset.split("..");
    return Number(min) >= floor && maxOf(max) <= ceiling;
  };
  const current = cardinality(element);

  return (
    <Section
      title="Cardinality"
      description={`The base allows ${cardinality(inherited)}.`}
    >
      <div className="flex flex-wrap items-end gap-3">
        <Field label="Minimum">
          <CommitInput
            mono
            inputMode="numeric"
            disabled={readOnly}
            value={String(element.min ?? 0)}
            valid={(text) => /^\d+$/.test(text)}
            onCommit={(text) => set({ min: Number(text) })}
            className="w-16"
          />
        </Field>
        <Field label="Maximum" hint="a number or *">
          <CommitInput
            mono
            disabled={readOnly}
            value={element.max ?? "*"}
            valid={(text) => /^(\*|\d+)$/.test(text)}
            onCommit={(text) => set({ max: text })}
            className="w-16"
          />
        </Field>
        {!readOnly && (
          <div className="flex flex-wrap gap-1">
            {PRESETS.filter(allowed).map((preset) => (
              <button
                key={preset}
                type="button"
                aria-pressed={preset === current}
                title={
                  preset === "0..0" ? "Not allowed in this profile" : undefined
                }
                onClick={() => {
                  const [min, max] = preset.split("..");
                  set({ min: Number(min), max });
                }}
                className={
                  preset === current
                    ? "rounded-md bg-primary px-2 py-1 font-mono text-xs text-on-primary focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
                    : "rounded-md border border-line-strong bg-surface px-2 py-1 font-mono text-xs text-ink-body hover:bg-surface-muted focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
                }
              >
                {preset}
              </button>
            ))}
          </div>
        )}
      </div>
      <Checkbox
        label="Must support"
        hint={
          inherited.mustSupport === true
            ? "The base requires support, which a profile cannot take back."
            : "Systems claiming this profile must be able to handle the element."
        }
        checked={element.mustSupport === true}
        disabled={readOnly || inherited.mustSupport === true}
        onChange={(checked) => set({ mustSupport: checked ? true : undefined })}
      />
    </Section>
  );
}

const STRENGTHS: { value: BindingStrength; label: string }[] = [
  { value: "required", label: "Required: only these codes" },
  { value: "extensible", label: "Extensible: these, or another if none fits" },
  { value: "preferred", label: "Preferred: these are encouraged" },
  { value: "example", label: "Example: these illustrate" },
];

const BINDABLE = new Set([
  "code",
  "Coding",
  "CodeableConcept",
  "CodeableReference",
  "Quantity",
  "string",
  "uri",
  "Duration",
]);

function BindingSection() {
  const { element, inherited, set, readOnly } = useEditing();
  const binding = element.binding;
  const [adding, setAdding] = useState(false);
  const bindable =
    binding !== undefined ||
    (element.type ?? []).some((type) => BINDABLE.has(typeName(type)));
  if (!bindable) return null;

  // A profile may strengthen a binding, never weaken it.
  const least = STRENGTHS.findIndex(
    (strength) => strength.value === inherited.binding?.strength,
  );
  const strengths = least === -1 ? STRENGTHS : STRENGTHS.slice(0, least + 1);
  const update = (change: Partial<Binding>) => {
    // What has no field here (an additional binding, say) stays as it is.
    const next: Binding = {
      ...binding,
      strength: binding?.strength ?? "required",
      ...change,
    };
    if (!next.valueSet) delete next.valueSet;
    if (!next.description) delete next.description;
    set({ binding: next });
  };

  if (!binding && !adding) {
    return (
      <Section
        title="Binding"
        description="The codes this element takes its value from."
        actions={
          !readOnly && (
            <AddButton onClick={() => setAdding(true)}>
              Bind to a value set
            </AddButton>
          )
        }
      >
        {null}
      </Section>
    );
  }

  return (
    <Section
      title="Binding"
      description={
        inherited.binding
          ? `The base binds it (${inherited.binding.strength}).`
          : "The codes this element takes its value from."
      }
      actions={
        !readOnly &&
        !inherited.binding &&
        binding && (
          <AddButton
            onClick={() => {
              setAdding(false);
              set({ binding: undefined });
            }}
          >
            Remove binding
          </AddButton>
        )
      }
    >
      <Field label="Value set">
        <CanonicalInput
          kind="valueset"
          value={binding?.valueSet ?? ""}
          disabled={readOnly}
          onChange={(valueSet) => update({ valueSet })}
          placeholder="http://hl7.org/fhir/ValueSet/…"
        />
      </Field>
      <Field label="Strength">
        <Choice
          ariaLabel="Binding strength"
          disabled={readOnly}
          value={binding?.strength ?? "required"}
          options={strengths}
          onChange={(strength) => update({ strength })}
        />
      </Field>
      <Field label="Description">
        <TextInput
          disabled={readOnly}
          value={binding?.description ?? ""}
          onChange={(event) => update({ description: event.target.value })}
        />
      </Field>
    </Section>
  );
}

const SEVERITIES = [
  { value: "error", label: "Error" },
  { value: "warning", label: "Warning" },
] as const;

function InvariantsSection() {
  const { element, inherited, stated, set, readOnly, fhirVersion, keyPrefix } =
    useEditing();
  const own = stated?.constraint ?? [];
  const ownKeys = new Set(own.map((invariant) => invariant.key));
  const fromBase = (inherited.constraint ?? []).filter(
    (invariant) => !ownKeys.has(invariant.key),
  );
  const replace = (next: Invariant[]) =>
    set({ constraint: next.length > 0 ? next : undefined });
  const update = (index: number, change: Partial<Invariant>) =>
    replace(
      own.map((other, at) => (at === index ? { ...other, ...change } : other)),
    );
  const taken = new Set(
    (element.constraint ?? []).map((invariant) => invariant.key),
  );
  const add = () => {
    let number = own.length + 1;
    while (taken.has(`${keyPrefix}-${number}`)) number++;
    replace([
      ...own,
      {
        key: `${keyPrefix}-${number}`,
        severity: "error",
        human: "",
        expression: "",
      },
    ]);
  };

  return (
    <Section
      title="Invariants"
      description="Rules the element must satisfy, as FHIRPath expressions that hold true. They are published with the profile; this server does not evaluate them when it validates."
      actions={!readOnly && <AddButton onClick={add}>Add invariant</AddButton>}
    >
      {own.map((invariant, index) => (
        <div
          // The position is the identity: the key is being edited.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          className="flex flex-col gap-2 rounded-md border border-line bg-surface p-2"
        >
          <div className="flex items-end gap-2">
            <Field label="Key" className="w-32">
              <TextInput
                mono
                disabled={readOnly}
                value={invariant.key}
                onChange={(event) => update(index, { key: event.target.value })}
              />
            </Field>
            <Field label="Severity">
              <Choice
                ariaLabel="Severity"
                disabled={readOnly}
                value={invariant.severity}
                options={SEVERITIES}
                onChange={(severity) => update(index, { severity })}
              />
            </Field>
            <div className="flex-1" />
            {!readOnly && (
              <IconButton
                label={`Remove the invariant ${invariant.key}`}
                onClick={() => replace(own.filter((_, at) => at !== index))}
              >
                <TrashIcon className="h-4 w-4" />
              </IconButton>
            )}
          </div>
          <Field label="What it requires, in words">
            <TextInput
              disabled={readOnly}
              value={invariant.human}
              onChange={(event) => update(index, { human: event.target.value })}
            />
          </Field>
          <Field label="Expression">
            <FHIRPathEditor
              value={invariant.expression ?? ""}
              fhirVersion={fhirVersion}
              readOnly={readOnly}
              ariaLabel={`Expression of ${invariant.key}`}
              placeholder="family.exists() or given.exists()"
              onChange={(expression) => update(index, { expression })}
            />
          </Field>
        </div>
      ))}
      {fromBase.length > 0 && (
        <details className="text-xs text-ink-body">
          <summary className="cursor-pointer text-ink-muted">
            {fromBase.length} from the base
          </summary>
          <ul className="mt-1 flex flex-col gap-1">
            {fromBase.map((invariant) => (
              <li key={invariant.key}>
                <span className="font-mono font-semibold">{invariant.key}</span>{" "}
                {invariant.human}
              </li>
            ))}
          </ul>
        </details>
      )}
    </Section>
  );
}

function DocumentationSection() {
  const { stated, inherited, set, readOnly } = useEditing();
  const text = (key: "short" | "definition" | "comment") =>
    (stated?.[key] as string | undefined) ?? "";
  const write = (key: string) => (value: string) =>
    set({ [key]: value === "" ? undefined : value });
  return (
    <Section
      title="Documentation"
      description="What the profile says in place of the base's wording, which shows where it says nothing."
    >
      <div className="flex flex-col gap-2">
        <Field label="Short description">
          <TextInput
            disabled={readOnly}
            value={text("short")}
            placeholder={inherited.short}
            onChange={(event) => write("short")(event.target.value)}
          />
        </Field>
        <Field label="Definition">
          <TextArea
            rows={3}
            disabled={readOnly}
            value={text("definition")}
            placeholder={inherited.definition}
            onChange={(event) => write("definition")(event.target.value)}
          />
        </Field>
        <Field label="Comment">
          <TextArea
            rows={2}
            disabled={readOnly}
            value={text("comment")}
            placeholder={inherited.comment}
            onChange={(event) => write("comment")(event.target.value)}
          />
        </Field>
      </div>
    </Section>
  );
}

/** What the selected element's own JSON says, for the curious. */
function StatedSection() {
  const { stated } = useEditing();
  if (!stated) return null;
  return (
    <details className="text-xs">
      <summary className="cursor-pointer font-medium text-ink-muted">
        What the profile states (differential)
      </summary>
      <pre className="mt-1 max-h-64 overflow-auto rounded-md border border-line bg-surface p-2 font-mono text-xs text-ink-body">
        {JSON.stringify(stated, null, 2)}
      </pre>
    </details>
  );
}

export interface ElementInspectorProps {
  /** The problems of the selected element. */
  problems: readonly Problem[];
}

/** The sections for the element in the editor's context. */
export function ElementInspector({
  problems,
}: Readonly<ElementInspectorProps>) {
  const { row, element, differential, generated, apply, readOnly } =
    useEditing();

  if (row.kind === "common") {
    return (
      <Note>
        The elements under <span className="font-semibold">All slices</span> are
        the children of <span className="font-mono">{row.id}</span> itself. What
        the profile says of them holds for every value, whichever slice it falls
        in. Open the row to constrain one.
      </Note>
    );
  }

  return (
    // Remounted per element: what is half typed for one is not another's.
    <div key={row.id} className="flex flex-col gap-5">
      <div className="flex flex-col gap-1">
        <div className="flex items-start justify-between gap-2">
          <h3 className="min-w-0 break-all font-mono text-sm font-semibold text-ink">
            {row.id}
          </h3>
          {!readOnly &&
            row.constrained &&
            row.kind === "element" &&
            row.id.includes(".") && (
              <AddButton
                title="Take back everything the profile says of this element"
                onClick={() =>
                  apply(resetElement(differential, generated, row.id))
                }
              >
                Reset
              </AddButton>
            )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {row.constrained ? (
            <Pill tone="primary">Constrained by this profile</Pill>
          ) : (
            <Pill>As in the base</Pill>
          )}
          {element.isModifier && (
            <Pill tone="warning" title={element.isModifierReason as string}>
              Modifier
            </Pill>
          )}
          {element.isSummary && <Pill>Summary</Pill>}
        </div>
        {element.short && (
          <p className="text-xs text-ink-muted">{element.short}</p>
        )}
      </div>

      {problems.map((problem, index) => (
        <Note
          // Two invariants of the element may have the same problem.
          // eslint-disable-next-line react/no-array-index-key
          key={index}
          tone={problem.severity === "error" ? "error" : "warning"}
        >
          {problem.message}
        </Note>
      ))}
      {row.unavailable && (
        <Note tone="warning">
          What is below this element is defined by{" "}
          <span className="font-mono">{row.unavailable}</span>, which is not in
          this project: install the package that holds it to constrain it.
        </Note>
      )}

      <SliceSection />
      <MatchSection />
      <CardinalitySection />
      <TypeSection />
      <SlicingSection />
      <ValueSection />
      <BindingSection />
      <InvariantsSection />
      <DocumentationSection />
      <StatedSection />
    </div>
  );
}
