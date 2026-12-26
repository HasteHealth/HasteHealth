/**
 * The test data of a profile: resources with whether each should conform,
 * validated by the server against the draft as it is edited. Looking at one shows
 * what the server found, and each finding leads to the element it is about.
 */
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  TrashIcon,
  XCircleIcon,
} from "@heroicons/react/24/solid";
import classNames from "classnames";
import React, { useEffect, useRef, useState } from "react";

import { Loading } from "../../base";
import {
  ExampleOutcome,
  ProfileExample,
  ValidationIssue,
  messageOf,
  newExample,
} from "./examples";
import type { ValidationState } from "./hooks";
import {
  AddButton,
  IconButton,
  Note,
  Pill,
  Segmented,
  TextArea,
  TextInput,
} from "./ui";

const EXPECT = [
  { value: "conforms", label: "Conforms", tone: "permit" },
  { value: "fails", label: "Fails", tone: "deny" },
] as const;

function Status({
  outcome,
}: Readonly<{ outcome: ExampleOutcome | undefined }>) {
  if (!outcome) {
    return (
      <span
        className="inline-block h-5 w-5 shrink-0 rounded-full border border-dashed border-line-strong"
        title="Not validated yet"
      />
    );
  }
  if (outcome.status === "error") {
    return (
      <span title={outcome.message} className="shrink-0">
        <ExclamationTriangleIcon
          aria-label="Not validated"
          className="h-5 w-5 text-warning"
        />
      </span>
    );
  }
  return outcome.status === "pass" ? (
    <CheckCircleIcon
      aria-label="As expected"
      className="h-5 w-5 shrink-0 text-green-600"
    />
  ) : (
    <XCircleIcon
      aria-label="Not as expected"
      className="h-5 w-5 shrink-0 text-error"
    />
  );
}

function Issue({
  issue,
  onElement,
}: Readonly<{
  issue: ValidationIssue;
  onElement: (id: string) => void;
}>) {
  const serious = issue.severity === "error" || issue.severity === "fatal";
  return (
    <li className="flex flex-col gap-0.5 rounded-md border border-line bg-surface px-2 py-1.5">
      <div className="flex items-start gap-2">
        <Pill tone={serious ? "error" : "warning"}>{issue.severity}</Pill>
        <span className="min-w-0 flex-1 text-xs text-ink">{issue.message}</span>
      </div>
      <div className="flex flex-wrap items-center gap-x-3 text-xs text-ink-muted">
        {issue.location && (
          <span>
            at <span className="font-mono">{issue.location || "/"}</span>
          </span>
        )}
        {issue.element && (
          <button
            type="button"
            onClick={() => onElement(issue.element as string)}
            className="font-medium text-primary hover:underline focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
          >
            Show <span className="font-mono">{issue.element}</span>
          </button>
        )}
      </div>
    </li>
  );
}

function Outcome({
  example,
  outcome,
  onElement,
}: Readonly<{
  example: ProfileExample;
  outcome: ExampleOutcome | undefined;
  onElement: (id: string) => void;
}>) {
  if (!outcome) return null;
  if (outcome.status === "error") {
    return <p className="text-xs text-warning">{outcome.message}</p>;
  }
  const expected = example.expect === "conforms" ? "conform" : "fail";
  return (
    <div className="flex flex-col gap-1.5">
      <p className="text-xs text-ink-body">
        The resource{" "}
        <span className="font-medium text-ink">
          {outcome.conforms ? "conforms to" : "does not conform to"}
        </span>{" "}
        the profile
        {outcome.status === "pass"
          ? ", as this example expects."
          : `; this example expects it to ${expected}.`}
      </p>
      {outcome.issues.length > 0 && (
        <ul className="flex flex-col gap-1">
          {outcome.issues.map((issue, index) => (
            <Issue
              // Two findings can read the same.
              // eslint-disable-next-line react/no-array-index-key
              key={index}
              issue={issue}
              onElement={onElement}
            />
          ))}
        </ul>
      )}
    </div>
  );
}

export interface TestPaneProps {
  /** The type the profile is of, which a new example starts as. */
  type: string;
  examples: readonly ProfileExample[];
  onChange: (examples: ProfileExample[]) => void;
  validation: ValidationState;
  /** There is a server to validate with. */
  available: boolean;
  /** The profile is of a resource type: only then can test data be of it. */
  ofResource: boolean;
  selected: string | undefined;
  onSelect: (id: string | undefined) => void;
  /** Shows the element a finding names. */
  onElement: (id: string) => void;
  /** Reads `Type/id` from the server, to use what is stored as an example. */
  load?: (reference: string) => Promise<unknown>;
}

export function TestPane({
  type,
  examples,
  onChange,
  validation,
  available,
  ofResource,
  selected,
  onSelect,
  onElement,
  load,
}: Readonly<TestPaneProps>) {
  const [reference, setReference] = useState("");
  const [loadError, setLoadError] = useState<string>();
  const [loading, setLoading] = useState(false);

  const update = (id: string, change: Partial<ProfileExample>) =>
    onChange(
      examples.map((example) =>
        example.id === id ? { ...example, ...change } : example,
      ),
    );
  // The examples as they are now, for what is added once a read has ended:
  // they may have been edited while it was under way.
  const latest = useRef(examples);
  useEffect(() => {
    latest.current = examples;
  }, [examples]);
  const add = (example: (count: number) => ProfileExample) => {
    const added = example(latest.current.length);
    onChange([...latest.current, added]);
    onSelect(added.id);
  };
  const loadStored = () => {
    if (!load || reference.trim() === "") return;
    setLoading(true);
    setLoadError(undefined);
    load(reference.trim())
      .then((resource) => {
        add((count) => ({
          ...newExample(type, count),
          name: reference.trim(),
          resource: JSON.stringify(resource, null, 2),
        }));
        setReference("");
      })
      .catch((error) => setLoadError(messageOf(error)))
      .finally(() => setLoading(false));
  };

  return (
    <div className="flex flex-col gap-3">
      {!ofResource && (
        <Note tone="warning">
          Test data is a resource, and <span className="font-mono">{type}</span>{" "}
          is not a resource type: only a profile of one is checked against test
          data. Examples are kept but not checked.
        </Note>
      )}
      {ofResource && !available && (
        <Note tone="warning">
          There is no server to validate with, so the examples are kept but not
          checked.
        </Note>
      )}
      <div className="flex items-center justify-between gap-2">
        <p className="text-xs text-ink-muted">
          Each example is validated against the profile as it is edited, before
          anything is saved. The server checks cardinality, types, fixed values,
          patterns and slices; it does not evaluate invariants or check codes
          against a binding.
        </p>
        {validation.running && <Loading className="h-4 w-4 shrink-0" />}
      </div>

      {examples.length > 0 && (
        <ul className="flex flex-col gap-2">
          {examples.map((example) => {
            const outcome = validation.outcomes[example.id];
            const open = example.id === selected;
            return (
              <li
                key={example.id}
                className={classNames(
                  "flex flex-col gap-2 rounded-md border bg-surface p-2",
                  open ? "border-primary" : "border-line",
                )}
              >
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    aria-expanded={open}
                    aria-label={`${open ? "Close" : "Open"} ${example.name}`}
                    onClick={() => onSelect(open ? undefined : example.id)}
                    className="rounded-full focus:outline-hidden focus-visible:ring-1 focus-visible:ring-primary"
                  >
                    <Status outcome={outcome} />
                  </button>
                  <TextInput
                    aria-label="Name of the example"
                    value={example.name}
                    onFocus={() => onSelect(example.id)}
                    onChange={(event) =>
                      update(example.id, { name: event.target.value })
                    }
                    className="min-w-0 flex-1"
                  />
                  <Segmented
                    ariaLabel="What is expected of the example"
                    value={example.expect}
                    options={EXPECT}
                    onChange={(expect) => update(example.id, { expect })}
                  />
                  <IconButton
                    label={`Remove ${example.name}`}
                    onClick={() =>
                      onChange(
                        examples.filter((other) => other.id !== example.id),
                      )
                    }
                  >
                    <TrashIcon className="h-4 w-4" />
                  </IconButton>
                </div>
                {open && (
                  <>
                    <TextArea
                      mono
                      rows={12}
                      spellCheck={false}
                      aria-label={`${example.name} as JSON`}
                      value={example.resource}
                      onChange={(event) =>
                        update(example.id, { resource: event.target.value })
                      }
                    />
                    <Outcome
                      example={example}
                      outcome={outcome}
                      onElement={onElement}
                    />
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <AddButton onClick={() => add((count) => newExample(type, count))}>
          Add an example
        </AddButton>
        {load && (
          <>
            <TextInput
              mono
              aria-label="A stored resource to use as an example"
              placeholder={`${type}/id`}
              value={reference}
              onChange={(event) => setReference(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") loadStored();
              }}
              className="w-44"
            />
            <AddButton
              disabled={loading || !/^[A-Za-z]+\/.+/.test(reference.trim())}
              onClick={loadStored}
            >
              Use a stored resource
            </AddButton>
          </>
        )}
      </div>
      {loadError && <Note tone="error">{loadError}</Note>}
    </div>
  );
}
