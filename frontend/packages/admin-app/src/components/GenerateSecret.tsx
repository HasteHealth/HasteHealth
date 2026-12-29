import { useState } from "react";

import { Button, Input, Toaster } from "@haste-health/components";

import { getErrorMessage } from "../utilities";

/**
 * Has the server generate a secret and shows it once: it is held only by this
 * component, so it is gone when the form is left.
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
              Rotate the secret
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
          {isSet ? "Rotate secret" : "Generate secret"}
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
