/**
 * The types of an element: which of the base's types the profile still allows,
 * what a reference may point at, the profiles a value must conform to, and
 * which of those a system must support.
 */
import { XMarkIcon } from "@heroicons/react/20/solid";
import classNames from "classnames";
import React, { useEffect, useState } from "react";

import { CanonicalInput, useEditing } from "./controls";
import {
  type CanonicalList,
  isSlice,
  keptType,
  typeMustSupport,
  typeName,
  withCanonicals,
  withTypeMustSupport,
  withoutVersion,
} from "./model";
import type { ElementType } from "./types";
import { AddButton, Checkbox, IconButton, Section } from "./ui";

const CORE = "http://hl7.org/fhir/StructureDefinition/";
const REFERENCES = new Set(["Reference", "canonical", "CodeableReference"]);
const UNPROFILED = new Set(["BackboneElement", "Element"]);

function shortName(canonical: string): string {
  const url = withoutVersion(canonical);
  return url.slice(url.lastIndexOf("/") + 1);
}

/** An action said in a word beside what it acts on. */
function LinkButton({
  onClick,
  title,
  children,
}: Readonly<{
  onClick: () => void;
  title?: string;
  children: React.ReactNode;
}>) {
  return (
    <button
      type="button"
      title={title}
      onClick={onClick}
      className="shrink-0 rounded-sm text-xs font-medium text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
    >
      {children}
    </button>
  );
}

/**
 * Whether a system must support this one type, or this one target, of an
 * element it must support: the flag a profile's table shows beside the type.
 */
function SupportToggle({
  on,
  of,
  onChange,
}: Readonly<{ on: boolean; of: string; onChange: (on: boolean) => void }>) {
  const { readOnly } = useEditing();
  return (
    <button
      type="button"
      aria-pressed={on}
      aria-label={`Must support ${of}`}
      title={
        on
          ? `Systems must support ${of} here. Click to take that back.`
          : `Require systems to support ${of} here.`
      }
      disabled={readOnly}
      onClick={() => onChange(!on)}
      className={classNames(
        "shrink-0 rounded-sm px-1 text-xs font-semibold focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary disabled:cursor-not-allowed",
        on
          ? "bg-primary text-on-primary"
          : "text-ink-subtle ring-1 ring-inset ring-line-strong hover:text-primary hover:ring-primary",
      )}
    >
      S
    </button>
  );
}

interface TypeProps {
  /** The type as the base allows it. */
  allowed: ElementType;
  /** The type as the profile keeps it. */
  kept: ElementType;
  onChange: (type: ElementType) => void;
}

/** A profile to add to a list, found by its name or given by its URL. */
function ProfileAdder({
  label,
  kind,
  type,
  taken,
  onAdd,
  onCancel,
}: Readonly<{
  label: string;
  kind: "extension" | "profile";
  /** The type the profile is of, when only those fit. */
  type?: string;
  taken: readonly string[];
  onAdd: (canonical: string) => void;
  onCancel?: () => void;
}>) {
  const [adding, setAdding] = useState("");
  const url = adding.trim();
  return (
    <div className="flex items-center gap-2">
      <CanonicalInput
        kind={kind}
        type={type}
        value={adding}
        onChange={setAdding}
        ariaLabel={label}
        placeholder="Its name, or its URL"
        className="min-w-0 flex-1 placeholder:font-sans"
      />
      <AddButton
        disabled={url === "" || taken.includes(url)}
        onClick={() => {
          onAdd(url);
          setAdding("");
        }}
      >
        Add
      </AddButton>
      {onCancel && <AddButton onClick={onCancel}>Cancel</AddButton>}
    </div>
  );
}

/** One profile of a list, with whether it must be supported and its removal. */
function ProfileRow({
  canonical,
  support,
  onRemove,
}: Readonly<{
  canonical: string;
  /** Whether it must be supported, where that can be said. */
  support?: { on: boolean; onChange: (on: boolean) => void };
  onRemove?: () => void;
}>) {
  const { readOnly } = useEditing();
  return (
    <div className="flex items-center gap-2">
      <span
        className="min-w-0 flex-1 truncate font-mono text-xs text-ink"
        title={canonical}
      >
        {shortName(canonical)}
      </span>
      {support && (
        <SupportToggle
          on={support.on}
          of={shortName(canonical)}
          onChange={support.onChange}
        />
      )}
      {!readOnly && onRemove && (
        <IconButton label={`Remove ${shortName(canonical)}`} onClick={onRemove}>
          <XMarkIcon className="h-4 w-4" />
        </IconButton>
      )}
    </div>
  );
}

/** What a reference is allowed to point at, by the base's target each is of. */
interface TargetGroups {
  /** By base target: the profiles of it the reference is limited to. */
  profiles: Map<string, string[]>;
  /** Profiles of nothing the base allows, as far as is known. */
  others: string[];
}

/**
 * The profile's own targets, each under the base's target it narrows: the one of
 * its type, or `Resource` where the base allows anything.
 */
function useTargetGroups(
  base: readonly string[],
  current: readonly string[],
): TargetGroups {
  const { definitions, request } = useEditing();
  const added = current.filter((target) => !base.includes(target));
  const wanted = added.join(" ");
  useEffect(() => {
    if (wanted !== "") request(wanted.split(" "));
  }, [wanted, request]);

  const anything = base.find((target) => target === `${CORE}Resource`);
  const profiles = new Map<string, string[]>();
  const others: string[] = [];
  for (const target of added) {
    const type = definitions.get(target)?.type;
    const narrows =
      base.find((other) => type !== undefined && other === CORE + type) ??
      anything;
    if (narrows)
      profiles.set(narrows, [...(profiles.get(narrows) ?? []), target]);
    else others.push(target);
  }
  return { profiles, others };
}

/** What a Reference or a canonical of this type may point at. */
function Targets({ allowed, kept, onChange }: Readonly<TypeProps>) {
  const { element, readOnly } = useEditing();
  const base = allowed.targetProfile ?? [];
  const current = kept.targetProfile ?? [];
  const { profiles, others } = useTargetGroups(base, current);
  const [limiting, setLimiting] = useState<string>();
  if (base.length === 0 && current.length === 0) return null;

  // In the base's order, each target followed by the profiles that narrow it.
  const write = (any: readonly string[], of: ReadonlyMap<string, string[]>) =>
    onChange(
      withCanonicals(kept, "targetProfile", [
        ...base.flatMap((target) => [
          ...(any.includes(target) ? [target] : []),
          ...(of.get(target) ?? []),
        ]),
        ...others,
      ]),
    );
  const any = base.filter((target) => current.includes(target));
  const allowedHere = (target: string) =>
    any.includes(target) || (profiles.get(target)?.length ?? 0) > 0;
  const several = current.length > 1;
  // Which targets must be supported is said of a must-support element.
  const supports = (target: string) => {
    const on = typeMustSupport(kept, "targetProfile", target);
    if (!on && !(element.mustSupport === true && several)) return undefined;
    return {
      on,
      onChange: (next: boolean) =>
        onChange(withTypeMustSupport(kept, next, "targetProfile", target)),
    };
  };

  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-ink-body">May refer to</span>
      {base.map((target) => {
        const name = shortName(target);
        const narrowed = profiles.get(target) ?? [];
        const on = allowedHere(target);
        const support =
          narrowed.length === 0 && on ? supports(target) : undefined;
        const without = new Map(profiles);
        without.delete(target);
        // Nothing else is left to refer to.
        const alone =
          on &&
          current.length === narrowed.length + (any.includes(target) ? 1 : 0);
        return (
          <div key={target} className="flex flex-col gap-1">
            <div className="flex items-center gap-2">
              <div className="min-w-0 flex-1">
                <Checkbox
                  label={
                    <span className="text-xs" title={target}>
                      {name}
                      {narrowed.length > 0 && (
                        <span className="text-ink-muted">
                          {" "}
                          that conforms to
                        </span>
                      )}
                    </span>
                  }
                  checked={on}
                  disabled={readOnly || alone}
                  onChange={(checked) =>
                    checked
                      ? write([...any, target], profiles)
                      : write(
                          any.filter((other) => other !== target),
                          without,
                        )
                  }
                />
              </div>
              {support && (
                <SupportToggle
                  on={support.on}
                  of={name}
                  onChange={support.onChange}
                />
              )}
              {!readOnly && on && !alone && (
                <LinkButton
                  title={`Allow ${name} and nothing else`}
                  onClick={() =>
                    write(
                      any.filter((other) => other === target),
                      new Map(narrowed.length > 0 ? [[target, narrowed]] : []),
                    )
                  }
                >
                  Only
                </LinkButton>
              )}
              {!readOnly && on && limiting !== target && (
                <LinkButton
                  title={`Allow only a ${name} that conforms to a profile`}
                  onClick={() => setLimiting(target)}
                >
                  {narrowed.length > 0 ? "Another profile" : "Use a profile"}
                </LinkButton>
              )}
            </div>
            {(narrowed.length > 0 || limiting === target) && (
              <div className="ml-6 flex flex-col gap-1">
                {narrowed.map((profile) => (
                  <ProfileRow
                    key={profile}
                    canonical={profile}
                    support={supports(profile)}
                    onRemove={() => {
                      const left = narrowed.filter(
                        (other) => other !== profile,
                      );
                      // With no profile left to narrow it, any is allowed again.
                      write(
                        left.length === 0 ? [...any, target] : any,
                        new Map([...without, [target, left]]),
                      );
                    }}
                  />
                ))}
                {limiting === target && !readOnly && (
                  <ProfileAdder
                    label={`A profile of ${name}`}
                    kind="profile"
                    type={name === "Resource" ? undefined : name}
                    taken={current}
                    onCancel={() => setLimiting(undefined)}
                    onAdd={(profile) => {
                      // The profile stands in for the type it is a profile of.
                      onChange(
                        withCanonicals(kept, "targetProfile", [
                          ...base.flatMap((other) =>
                            other === target
                              ? [...narrowed, profile]
                              : [
                                  ...(any.includes(other) ? [other] : []),
                                  ...(profiles.get(other) ?? []),
                                ],
                          ),
                          ...others,
                        ]),
                      );
                      setLimiting(undefined);
                    }}
                  />
                )}
              </div>
            )}
          </div>
        );
      })}
      {others.map((profile) => (
        <ProfileRow
          key={profile}
          canonical={profile}
          support={supports(profile)}
          onRemove={
            current.length > 1
              ? () =>
                  onChange(
                    withCanonicals(
                      kept,
                      "targetProfile",
                      current.filter((other) => other !== profile),
                    ),
                  )
              : undefined
          }
        />
      ))}
    </div>
  );
}

/** The profiles a value of the type must conform to: one of them. */
function Profiles({
  allowed,
  kept,
  onChange,
  list,
}: Readonly<TypeProps & { list: CanonicalList }>) {
  const { row, element, readOnly } = useEditing();
  const extension = allowed.code === "Extension";
  const values = kept[list] ?? [];
  const fixed = allowed[list] ?? [];
  // Every extension is not held to one definition: a slice of them is.
  if (extension && !isSlice(row.id) && values.length === 0) return null;
  const label = extension
    ? "Definition of the extension"
    : "Profiles the value must conform to";
  const write = (next: string[]) => onChange(withCanonicals(kept, list, next));
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs font-medium text-ink-body">{label}</span>
      {values.map((value) => {
        const on = typeMustSupport(kept, list, value);
        const said = on || (element.mustSupport === true && values.length > 1);
        return (
          <ProfileRow
            key={value}
            canonical={value}
            support={
              said
                ? {
                    on,
                    onChange: (next) =>
                      onChange(withTypeMustSupport(kept, next, list, value)),
                  }
                : undefined
            }
            onRemove={
              fixed.includes(value)
                ? undefined
                : () => write(values.filter((other) => other !== value))
            }
          />
        );
      })}
      {!readOnly && (
        <ProfileAdder
          label={label}
          kind={extension ? "extension" : "profile"}
          type={allowed.code}
          taken={values}
          onAdd={(profile) => write([...values, profile])}
        />
      )}
    </div>
  );
}

/** What the profile says of a type it keeps: what it points at, or its profiles. */
function TypeConstraints(props: Readonly<TypeProps>) {
  const { allowed } = props;
  if (REFERENCES.has(allowed.code)) return <Targets {...props} />;
  // A primitive has no profile to conform to, nor has what only holds elements.
  if (!/^[A-Z]/.test(allowed.code) || UNPROFILED.has(allowed.code)) return null;
  return <Profiles {...props} list="profile" />;
}

export function TypeSection() {
  const { element, inherited, set, readOnly } = useEditing();
  const allowed = inherited.type ?? [];
  const current = element.type ?? [];
  if (allowed.length === 0) return null;

  const choice = allowed.length > 1;
  // Where the base allows any resource, the profile may keep one resource's type.
  const keptOf = (type: ElementType) => keptType(type, allowed, current);
  const toggle = (code: string) => {
    const next = allowed
      .filter((type) => (type.code === code) !== (keptOf(type) !== undefined))
      .map((type) => keptOf(type) ?? type);
    if (next.length > 0) set({ type: next });
  };
  const update = (code: string, next: ElementType) =>
    set({
      type: current.map((type) => (type.code === code ? next : type)),
    });
  // Which types must be supported is said of a must-support choice.
  const says = element.mustSupport === true && current.length > 1;

  return (
    <Section
      title="Type"
      description={
        choice ? "Clear a type to stop the element from taking it." : undefined
      }
    >
      <div className="flex flex-col gap-3">
        {allowed.map((type) => {
          const kept = keptOf(type);
          const narrowed = kept !== undefined && kept.code !== type.code;
          const supported = kept !== undefined && typeMustSupport(kept);
          return (
            <div key={type.code} className="flex flex-col gap-2">
              {choice ? (
                <div className="flex items-center gap-2">
                  <div className="min-w-0 flex-1">
                    <Checkbox
                      label={
                        <span className="font-mono text-xs">{type.code}</span>
                      }
                      checked={kept !== undefined}
                      // The last type left cannot be cleared.
                      disabled={readOnly || (kept && current.length === 1)}
                      onChange={() => toggle(type.code)}
                    />
                  </div>
                  {kept && (says || supported) && (
                    <SupportToggle
                      on={supported}
                      of={type.code}
                      onChange={(on) =>
                        update(kept.code, withTypeMustSupport(kept, on))
                      }
                    />
                  )}
                  {!readOnly && !(kept && current.length === 1) && (
                    <LinkButton
                      title={`Allow ${type.code} and no other type`}
                      onClick={() => set({ type: [kept ?? type] })}
                    >
                      Only
                    </LinkButton>
                  )}
                </div>
              ) : (
                <span className="font-mono text-xs text-ink">
                  {typeName(kept ?? type)}
                </span>
              )}
              {narrowed && (
                <span className="text-xs text-ink-muted">
                  The base allows any resource here: the profile allows this
                  one.
                </span>
              )}
              {kept && (
                // Under the checkbox's label when there is a checkbox.
                <div
                  className={classNames("flex flex-col gap-1.5", {
                    "ml-6": choice,
                  })}
                >
                  <TypeConstraints
                    // A resource the profile narrows to is held to nothing by the base.
                    allowed={narrowed ? { code: kept.code } : type}
                    kept={kept}
                    onChange={(next) => update(kept.code, next)}
                  />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </Section>
  );
}
