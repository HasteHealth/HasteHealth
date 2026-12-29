import React from "react";

import type { Element } from "@haste-health/fhir-types/r4/types";

import { Input } from "../../base/input";
import { EditableProps } from "../types";
import { secretSetAt } from "./secretSetAt";

const DAY = new Intl.DateTimeFormat(undefined, { dateStyle: "long" });

export type FHIRSecretEditableProps = EditableProps<string> & {
  /**
   * What a server shows in place of the secret (`_secret` beside `secret`):
   * that one is set, and when.
   */
  element?: Element;
  disabled?: boolean;
  /** What the host offers beside the field: generating a secret, say. */
  action?: React.ReactNode;
};

/**
 * A secret: a value that is written and never read back. It says whether one
 * is set and takes a new one, without showing either.
 */
export const FHIRSecretEditable = ({
  onChange,
  value,
  element,
  issue,
  label,
  disabled = false,
  action,
}: FHIRSecretEditableProps) => {
  const setAt = secretSetAt(element);

  return (
    <div className="space-y-1.5">
      <p className="text-xs leading-4 text-ink-body">
        {setAt ? (
          <>
            Secret set on{" "}
            <time dateTime={setAt.toISOString()} title={setAt.toLocaleString()}>
              {DAY.format(setAt)}
            </time>
            .
          </>
        ) : (
          "No secret is set."
        )}
      </p>
      <Input
        disabled={disabled}
        label={label}
        issues={issue ? [issue] : []}
        type="password"
        autoComplete="new-password"
        placeholder={setAt ? "Enter a new secret to replace it" : undefined}
        value={value ?? ""}
        // Nothing typed leaves the secret that is set as it is.
        onChange={(e) => onChange?.(e.target.value || undefined)}
      />
      {action}
    </div>
  );
};
