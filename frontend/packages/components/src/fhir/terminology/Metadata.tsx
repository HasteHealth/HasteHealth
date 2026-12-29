/** What names and describes a code system or a value set alike. */
import React from "react";

import { Checkbox, Choice, Field, TextArea, TextInput } from "./ui";

/** The fields every canonical resource has. */
export interface Described {
  url?: string;
  version?: string;
  name?: string;
  title?: string;
  status?: string;
  experimental?: boolean;
  publisher?: string;
  description?: string;
  purpose?: string;
  copyright?: string;
}

const STATUSES = ["draft", "active", "retired", "unknown"].map((status) => ({
  value: status,
  label: status,
}));

export function Metadata({
  resource,
  onChange,
  readOnly,
  urlHint,
  urlPlaceholder,
}: Readonly<{
  resource: Described;
  /** Called with what changed; an empty text is a field left out. */
  onChange: (change: Partial<Described>) => void;
  readOnly: boolean;
  urlHint: string;
  urlPlaceholder: string;
}>) {
  const text = (key: keyof Described) => ({
    disabled: readOnly,
    value: (resource[key] as string | undefined) ?? "",
    onChange: (
      event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>,
    ) => onChange({ [key]: event.target.value }),
  });
  return (
    <>
      <Field label="Name" hint="for code: letters, digits and underscores">
        <TextInput mono {...text("name")} />
      </Field>
      <Field label="Title">
        <TextInput {...text("title")} />
      </Field>
      <Field label="Canonical URL" hint={urlHint}>
        <TextInput mono placeholder={urlPlaceholder} {...text("url")} />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Status">
          <Choice
            ariaLabel="Status"
            disabled={readOnly}
            value={resource.status ?? "draft"}
            options={STATUSES}
            onChange={(status) => onChange({ status })}
          />
        </Field>
        <Field label="Version">
          <TextInput mono placeholder="1.0.0" {...text("version")} />
        </Field>
      </div>
      <Checkbox
        label="Experimental"
        hint="For testing, not for real use."
        checked={resource.experimental === true}
        disabled={readOnly}
        // Cleared, it says so: a resource that said `false` still does.
        onChange={(experimental) => onChange({ experimental })}
      />
      <Field label="Publisher">
        <TextInput {...text("publisher")} />
      </Field>
      <Field label="Description">
        <TextArea {...text("description")} />
      </Field>
      <Field label="Purpose" hint="why it is needed">
        <TextArea {...text("purpose")} />
      </Field>
      <Field label="Copyright" hint="who owns it, and how it may be used">
        <TextArea {...text("copyright")} />
      </Field>
    </>
  );
}
