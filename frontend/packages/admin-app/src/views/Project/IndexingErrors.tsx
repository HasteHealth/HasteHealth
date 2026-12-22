import { ExclamationTriangleIcon } from "@heroicons/react/24/outline";
import { useAtomValue } from "jotai";
import React, { useCallback, useEffect, useState } from "react";

import { Loading, Table, Toaster } from "@haste-health/components";
import type { HasteHealthIndexingErrors } from "@haste-health/generated-ops/r4";

import { getClient } from "../../db/client";
import { getFHIRVersion, operations } from "../../db/fhirVersion";

type ErrorRecord = NonNullable<
  HasteHealthIndexingErrors.Output["errors"]
>[number];

function MetricCard({
  title,
  value,
  detail,
}: Readonly<{
  title: string;
  value: string;
  detail: string;
}>) {
  return (
    <div className="rounded-lg border border-line bg-surface p-4 shadow-xs">
      <div className="text-sm font-medium text-ink-muted">{title}</div>
      <div className="mt-2 text-2xl font-semibold text-ink">{value}</div>
      <div className="mt-1 text-xs text-ink-muted">{detail}</div>
    </div>
  );
}

function SectionCard({
  title,
  description,
  children,
  action,
}: Readonly<{
  title: string;
  description: string;
  children: React.ReactNode;
  action?: React.ReactNode;
}>) {
  return (
    <section className="rounded-lg border border-line bg-surface p-5 shadow-xs">
      <div className="mb-4 flex items-start justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-ink">{title}</h2>
          <p className="mt-1 text-sm text-ink-muted">{description}</p>
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

function StatusBadge({ resolvedAt }: Readonly<{ resolvedAt?: string }>) {
  return resolvedAt ? (
    <span className="inline-flex items-center rounded-full bg-green-100 dark:bg-green-500/15 px-2 py-0.5 text-xs font-medium text-green-800 dark:text-green-300">
      Resolved
    </span>
  ) : (
    <span className="inline-flex items-center rounded-full bg-red-100 dark:bg-red-500/15 px-2 py-0.5 text-xs font-medium text-red-800 dark:text-red-300">
      Unresolved
    </span>
  );
}

/** The failures table, or what stands in for it while loading or empty. */
function FailedResources({
  loading,
  errors,
}: Readonly<{
  loading: boolean;
  errors: ErrorRecord[];
}>) {
  const fhirVersion = useAtomValue(getFHIRVersion);

  if (loading) {
    return (
      <div className="flex items-center gap-2 py-4 text-sm text-ink-muted">
        <Loading />
        <span>Loading indexing errors...</span>
      </div>
    );
  }

  if (errors.length === 0) {
    return (
      <div className="flex flex-col items-center gap-2 py-10 text-sm text-ink-muted">
        <ExclamationTriangleIcon className="h-8 w-8 text-ink-subtle" />
        <span>No indexing errors recorded.</span>
      </div>
    );
  }

  return (
    <Table
      fhirVersion={fhirVersion}
      columns={[
        {
          id: "id",
          content: "ID",
          selectorType: "fhirpath",
          selector: "$this.id",
        },
        {
          id: "version_id",
          content: "Version ID",
          selectorType: "fhirpath",
          selector: "$this.version_id",
        },
        {
          id: "resource_type",
          content: "Resource Type",
          selectorType: "fhirpath",
          selector: "$this.resource_type",
        },
        {
          id: "fhir_method",
          content: "Method",
          selectorType: "fhirpath",
          selector: "$this.fhir_method",
        },
        {
          id: "attempt_count",
          content: "Attempts",
          selectorType: "fhirpath",
          selector: "$this.attempt_count",
        },
        {
          id: "error_message",
          content: "Error",
          selectorType: "fhirpath",
          selector: "$this.error_message",
        },
        {
          id: "first_failed_at",
          content: "First Failed",
          selectorType: "fhirpath",
          selector: "$this.first_failed_at",
        },
        {
          id: "last_failed_at",
          content: "Last Failed",
          selectorType: "fhirpath",
          selector: "$this.last_failed_at",
        },
        {
          id: "status",
          content: "Status",
          selectorType: "fhirpath",
          selector: "$this",
          renderer: (data) => {
            const error = data[0] as ErrorRecord | undefined;
            return <StatusBadge resolvedAt={error?.resolved_at} />;
          },
        },
      ]}
      data={errors}
    />
  );
}

export default function IndexingErrors() {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);

  const [errors, setErrors] = useState<
    HasteHealthIndexingErrors.Output["errors"]
  >([]);
  const [loading, setLoading] = useState(true);
  const [resolving, setResolving] = useState(false);

  const loadErrors = useCallback(() => {
    setLoading(true);

    client
      .invoke_system(
        operations(fhirVersion).HasteHealthIndexingErrors.Op,
        {},
        fhirVersion,
        {},
      )
      .then((res) => {
        setErrors(res.errors ?? []);
      })
      .catch(() => {
        Toaster.error("Failed to load indexing errors.");
      })
      .finally(() => {
        setLoading(false);
      });
  }, [client]);

  useEffect(() => {
    loadErrors();
  }, [loadErrors]);

  const resolveAll = useCallback(() => {
    setResolving(true);

    const resolvePromise = client
      .invoke_system(
        operations(fhirVersion).HasteHealthIndexingErrors.Op,
        {},
        fhirVersion,
        { resolve: true },
      )
      .then((res) => {
        setErrors(res.errors ?? []);
      })
      .finally(() => {
        setResolving(false);
      });

    Toaster.promise(resolvePromise, {
      loading: "Marking indexing errors as resolved",
      success: "Indexing errors marked as resolved",
      error: "Failed to resolve indexing errors.",
    });
  }, [client]);

  const unresolvedCount = (errors ?? []).filter(
    (error) => !error.resolved_at,
  ).length;

  return (
    <div className="flex w-full flex-col gap-6 overflow-y-auto">
      <header className="rounded-lg border border-line bg-surface p-5 shadow-xs">
        <div className="space-y-1">
          <h1 className="text-2xl font-semibold text-ink">Indexing Errors</h1>
          <p className="text-sm text-ink-muted">
            Resources that failed to index into search. These are skipped rather
            than retried indefinitely.
          </p>
        </div>
      </header>

      <section className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <MetricCard
          title="Total Failures"
          value={(errors?.length ?? 0).toLocaleString()}
          detail="Recorded indexing failures"
        />
        <MetricCard
          title="Unresolved"
          value={unresolvedCount.toLocaleString()}
          detail="Not yet marked resolved"
        />
      </section>

      <SectionCard
        title="Failed Resources"
        description="Each row is a resource version that could not be indexed for search, along with why."
        action={
          <div className="flex items-center gap-2">
            <button
              className="rounded-md border border-line-strong px-3 py-1.5 text-xs font-medium text-ink-body hover:bg-surface-muted"
              onClick={loadErrors}
            >
              Refresh
            </button>
            <button
              className="rounded-md border border-line-strong px-3 py-1.5 text-xs font-medium text-ink-body hover:bg-surface-muted disabled:pointer-events-none disabled:opacity-50"
              onClick={resolveAll}
              disabled={resolving || unresolvedCount === 0}
            >
              Mark all resolved
            </button>
          </div>
        }
      >
        <FailedResources loading={loading} errors={errors ?? []} />
      </SectionCard>
    </div>
  );
}
