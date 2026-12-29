import { useState } from "react";

import { Button, Input, Toaster } from "@haste-health/components";
import type { Element } from "@haste-health/fhir-types/r4/types";

import { getErrorMessage } from "../utilities";
import { secretSetAt } from "./secretSetAt";

const DAY = new Intl.DateTimeFormat(undefined, { dateStyle: "long" });

/** "Secret set on" with its date, or that none is set. */
export function SecretSetOn({
  element,
}: Readonly<{ element: Element | undefined }>) {
  const setAt = secretSetAt(element);

  return setAt ? (
    <p className="text-sm text-ink-body">
      Secret set on{" "}
      <time dateTime={setAt.toISOString()} title={setAt.toLocaleString()}>
        {DAY.format(setAt)}
      </time>
      .
    </p>
  ) : (
    <p className="text-sm text-ink-body">No secret is set.</p>
  );
}

/** The card a resource's secret is shown and changed in. */
export function SecretSection({
  title,
  description,
  children,
}: Readonly<{
  title: string;
  description: string;
  children: React.ReactNode;
}>) {
  return (
    <section className="space-y-3 rounded-md border border-line bg-surface p-3">
      <div>
        <h3 className="text-sm font-semibold text-ink">{title}</h3>
        <p className="mt-1 text-sm text-ink-muted">{description}</p>
      </div>
      {children}
    </section>
  );
}

/**
 * Has the server generate a secret and shows it once: it is held only by this
 * component, so it is gone when the tab is left.
 */
export function GenerateSecret({
  isSet,
  generate,
}: Readonly<{
  /** A secret is set, so a new one replaces it. */
  isSet: boolean;
  generate: () => Promise<string>;
}>) {
  const [secret, setSecret] = useState<string>();
  const [confirming, setConfirming] = useState(false);
  const [generating, setGenerating] = useState(false);

  const run = () => {
    setGenerating(true);
    generate()
      .then(setSecret)
      .catch((error) => Toaster.error(getErrorMessage(error)))
      .finally(() => {
        setGenerating(false);
        setConfirming(false);
      });
  };

  return (
    <div className="space-y-3">
      {confirming ? (
        <div className="space-y-2">
          <p className="text-sm text-ink-body">
            The current secret stops working at once. Whatever uses it needs the
            new one.
          </p>
          <div className="flex gap-2">
            <Button
              buttonType="danger"
              buttonSize="small"
              disabled={generating}
              onClick={run}
            >
              Replace the secret
            </Button>
            <Button
              buttonType="secondary"
              buttonSize="small"
              disabled={generating}
              onClick={() => setConfirming(false)}
            >
              Cancel
            </Button>
          </div>
        </div>
      ) : (
        <Button
          buttonType="secondary"
          buttonSize="small"
          disabled={generating}
          onClick={isSet ? () => setConfirming(true) : run}
        >
          Generate secret
        </Button>
      )}
      {secret && (
        <div className="space-y-2">
          <Input
            readOnly
            className="font-mono"
            label="New secret"
            value={secret}
            onFocus={(event) => event.target.select()}
          />
          <div className="flex items-center gap-3">
            <Button
              buttonType="secondary"
              buttonSize="small"
              onClick={() =>
                navigator.clipboard
                  .writeText(secret)
                  .then(() => Toaster.success("Copied to clipboard"))
                  .catch(() => Toaster.error("Failed to copy value"))
              }
            >
              Copy
            </Button>
            <p className="text-sm text-ink-muted">
              Copy it now. It is not shown again.
            </p>
          </div>
        </div>
      )}
    </div>
  );
}

/** A field that takes a new secret and never shows the one that is set. */
export function ReplaceSecret({
  isSet,
  replace,
}: Readonly<{
  isSet: boolean;
  replace: (secret: string) => Promise<unknown>;
}>) {
  const [secret, setSecret] = useState("");
  const [saving, setSaving] = useState(false);

  return (
    <form
      className="space-y-2"
      onSubmit={(event) => {
        event.preventDefault();
        setSaving(true);
        Toaster.promise(replace(secret), {
          loading: "Saving the secret",
          success: () => "Secret saved",
          error: (error) => getErrorMessage(error),
        })
          .then(
            () => setSecret(""),
            // The toast has said why; what was typed is kept to try again.
            () => undefined,
          )
          .finally(() => setSaving(false));
      }}
    >
      <Input
        type="password"
        autoComplete="new-password"
        label={isSet ? "Replace secret" : "Secret"}
        value={secret}
        onChange={(event) => setSecret(event.target.value)}
      />
      <Button
        type="submit"
        buttonType="secondary"
        buttonSize="small"
        disabled={saving || secret === ""}
      >
        {isSet ? "Replace secret" : "Set secret"}
      </Button>
    </form>
  );
}
