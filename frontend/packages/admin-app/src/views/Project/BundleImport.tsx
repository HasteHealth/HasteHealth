import { ArrowUpTrayIcon } from "@heroicons/react/24/outline";
import { useAtomValue } from "jotai";
import React, { useState } from "react";
import { generatePath, useNavigate } from "react-router";

import { Button, Input, Toaster } from "@haste-health/components";
import { Bundle } from "@haste-health/fhir-types/r4/types";

import { getClient } from "../../db/client";
import { getErrorMessage, readAsBase64 } from "../../utilities";
import { getFHIRVersion } from "../../db/fhirVersion";

export default function BatchImportView() {
  const navigate = useNavigate();
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const [bundle, setBundle] = useState<Bundle>();
  const [issues, setIssues] = useState<string[]>([]);
  const [fileName, setFileName] = useState<string | undefined>(undefined);

  return (
    <div className="flex w-full flex-col gap-6 text-ink-body">
      <header className="rounded-lg border border-line bg-surface p-5 shadow-xs">
        <h1 className="text-2xl font-semibold text-ink">Bundle Import</h1>
        <p className="mt-1 max-w-3xl text-sm text-ink-muted">
          Upload a FHIR Bundle and process it as either a batch or transaction.
          This is useful for bulk loading resources and testing import
          pipelines.
        </p>
      </header>

      <section className="w-full max-w-3xl rounded-lg border border-line bg-surface p-5 shadow-xs">
        <div className="mb-4 flex items-start gap-3">
          <div className="rounded-md bg-primary-soft p-2 text-brand-700 dark:text-brand-400">
            <ArrowUpTrayIcon className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-base font-semibold text-ink">
              Select Bundle File
            </h2>
            <p className="text-sm text-ink-muted">
              Accepted: JSON FHIR Bundle with{" "}
              <span className="font-medium">type</span> set to{" "}
              <span className="font-medium">batch</span> or{" "}
              <span className="font-medium">transaction</span>.
            </p>
          </div>
        </div>

        <Input
          label="Bundle file"
          issues={issues}
          type="file"
          onChange={(e) => {
            const file = e.target?.files?.[0];

            setIssues([]);
            setBundle(undefined);
            setFileName(undefined);

            if (!file) return;
            setFileName(file.name);

            readAsBase64(file).then(
              (data) => {
                try {
                  const json = JSON.parse(atob(data));
                  if (
                    json.resourceType !== "Bundle" ||
                    (json.type !== "batch" && json.type !== "transaction")
                  ) {
                    throw new Error(
                      "File is not a batch or transaction Bundle",
                    );
                  }
                  setBundle(json);
                } catch (e) {
                  setIssues([`${e}`]);
                }
              },
              (e) => setIssues([`${e}`]),
            );
          }}
        />

        <div className="mt-3 rounded-md border border-line bg-surface-muted px-3 py-2 text-sm text-ink-body">
          <span className="font-medium text-ink-body">Selected:</span>{" "}
          {fileName ?? "No file selected"}
        </div>

        <div className="mt-4 flex justify-end">
          <Button
            disabled={bundle === undefined}
            buttonSize="medium"
            onClick={() => {
              if (bundle) {
                const batchPromise =
                  bundle.type === "transaction"
                    ? client.transaction({}, fhirVersion, bundle)
                    : client.batch({}, fhirVersion, bundle);
                Toaster.promise(batchPromise, {
                  loading: "Uploading Bundle",
                  success: () => "Bundle was uploaded",
                  error: (error) => {
                    return getErrorMessage(error);
                  },
                }).then(() => {
                  navigate(generatePath("/", {}));
                });
              }
            }}
          >
            Import Bundle
          </Button>
        </div>
      </section>
    </div>
  );
}
