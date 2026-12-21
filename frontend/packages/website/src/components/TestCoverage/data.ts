import { useEffect, useState } from "react";

/** `warn`: a known failure, listed with the runner's `--allow-failure`. */
export type Result = "pass" | "warn" | "fail" | "not-run";
export type Backend = "postgres" | "elasticsearch";
export type Interaction = "create" | "read" | "update" | "patch" | "delete";
export type ParamType =
  | "string"
  | "token"
  | "reference"
  | "date"
  | "number"
  | "quantity"
  | "uri"
  | "special";

export type Assertion = {
  label: string;
  expression?: string;
  operator?: string;
  expected?: string;
  results: Record<Backend, Result>;
};

export type SupportGroup = {
  group: Interaction | "search";
  searchParameterUrl?: string;
  searchParameterCode?: string;
  searchParameterType?: ParamType;
  variant?: string;
  assertions: Assertion[];
  results: Record<Backend, Result>;
};

export type ResourceSupport = {
  resourceType: string;
  testScriptUrl: string;
  overall: Record<Backend, Result>;
  groups: SupportGroup[];
};

export type SupportData = {
  generatedAt: string;
  resources: ResourceSupport[];
};

export const BACKENDS: readonly Backend[] = ["postgres", "elasticsearch"];
export const BACKEND_NAMES: Record<Backend, string> = {
  postgres: "PostgreSQL",
  elasticsearch: "Elasticsearch",
};
export const INTERACTIONS: readonly Interaction[] = [
  "create",
  "read",
  "update",
  "patch",
  "delete",
];

// ---------------------------------------------------------------------------
// Loading: every section on a release's page shares one request.
// ---------------------------------------------------------------------------

/** The FHIR releases that have a conformance report (scripts/generate/test-support.mjs). */
export type Release = "r4" | "r5";

const REPORTS: Record<Release, string> = {
  r4: "/test-reports/support.json",
  r5: "/test-reports/support-r5.json",
};

const requests = new Map<Release, Promise<SupportData>>();

function load(release: Release): Promise<SupportData> {
  let request = requests.get(release);
  if (!request) {
    request = fetch(REPORTS[release]).then((response) => {
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return response.json() as Promise<SupportData>;
    });
    requests.set(release, request);
  }
  return request;
}

export type LoadState =
  | { status: "loading" }
  | { status: "error" }
  | { status: "ready"; data: SupportData };

export function useSupportData(release: Release): LoadState {
  const [state, setState] = useState<LoadState>({ status: "loading" });
  useEffect(() => {
    let active = true;
    load(release).then(
      (data) => active && setState({ status: "ready", data }),
      () => {
        requests.delete(release);
        if (active) setState({ status: "error" });
      },
    );
    return () => {
      active = false;
    };
  }, [release]);
  return state;
}

// ---------------------------------------------------------------------------
// Derived views
// ---------------------------------------------------------------------------

/**
 * The worst result: `fail`, then `warn` (known failures), then `pass` when
 * everything ran; `not-run` if anything didn't.
 */
export function combine(results: Result[]): Result {
  if (results.includes("fail")) return "fail";
  if (results.length === 0 || results.includes("not-run")) return "not-run";
  return results.includes("warn") ? "warn" : "pass";
}

export function groupsResult(groups: SupportGroup[], backend: Backend): Result {
  return combine(groups.map((group) => group.results[backend]));
}

/**
 * The search feature a group tests. `missing-true`/`missing-false` are one
 * feature, `:missing`. Groups without a variant are setup steps (such as
 * creating a reference target), not features.
 */
export function featureKey(variant: string | undefined): string | undefined {
  if (!variant) return undefined;
  return variant.startsWith("missing-") ? "missing" : variant;
}

/** `warn` counts known failures, which are neither passes nor new failures. */
export type Tally = { pass: number; warn: number; total: number };

function tally(results: Result[]): Tally {
  return {
    pass: results.filter((result) => result === "pass").length,
    warn: results.filter((result) => result === "warn").length,
    total: results.length,
  };
}

export type BackendSummary = {
  resourcesPassing: number;
  /** Resource types whose only failures are known ones. */
  resourcesWarning: number;
  checks: Tally;
};

export type Summary = {
  resourceTypes: number;
  searchParameters: number;
  checks: number;
  /** Checks where both backends returned the same result. */
  agreeing: number;
  backends: Record<Backend, BackendSummary>;
};

export function summarize(data: SupportData): Summary {
  const assertions = data.resources.flatMap((resource) =>
    resource.groups.flatMap((group) => group.assertions),
  );
  const parameters = new Set(
    data.resources.flatMap((resource) =>
      resource.groups
        .filter((group) => group.group === "search")
        .map((group) => `${resource.resourceType}|${group.searchParameterUrl}`),
    ),
  );

  const backend = (name: Backend): BackendSummary => ({
    resourcesPassing: data.resources.filter(
      (resource) => groupsResult(resource.groups, name) === "pass",
    ).length,
    resourcesWarning: data.resources.filter(
      (resource) => groupsResult(resource.groups, name) === "warn",
    ).length,
    checks: tally(assertions.map((assertion) => assertion.results[name])),
  });

  return {
    resourceTypes: data.resources.length,
    searchParameters: parameters.size,
    checks: assertions.length,
    agreeing: assertions.filter(
      (assertion) => assertion.results.postgres === assertion.results.elasticsearch,
    ).length,
    backends: { postgres: backend("postgres"), elasticsearch: backend("elasticsearch") },
  };
}

/** One search feature (e.g. token `:not`) across every parameter of a type. */
export type FeatureCoverage = {
  type: ParamType;
  feature: string;
  /** Distinct resource type + parameter pairs that exercise it. */
  parameters: number;
  results: Record<Backend, Tally>;
};

export function featureCoverage(data: SupportData): FeatureCoverage[] {
  const features = new Map<string, { type: ParamType; feature: string; groups: SupportGroup[][] }>();

  for (const resource of data.resources) {
    const byFeature = new Map<string, SupportGroup[]>();
    for (const group of resource.groups) {
      const feature = featureKey(group.variant);
      if (group.group !== "search" || !group.searchParameterType || !feature) continue;
      const key = [group.searchParameterType, feature, group.searchParameterUrl].join("|");
      byFeature.set(key, [...(byFeature.get(key) ?? []), group]);
    }
    for (const [key, groups] of byFeature) {
      const [type, feature] = key.split("|") as [ParamType, string];
      const featureId = `${type}|${feature}`;
      const entry = features.get(featureId) ?? { type, feature, groups: [] };
      entry.groups.push(groups);
      features.set(featureId, entry);
    }
  }

  return [...features.values()].map(({ type, feature, groups }) => ({
    type,
    feature,
    parameters: groups.length,
    results: Object.fromEntries(
      BACKENDS.map((backend) => [
        backend,
        tally(groups.map((parameterGroups) => groupsResult(parameterGroups, backend))),
      ]),
    ) as Record<Backend, Tally>,
  }));
}

/** Resource types supporting each interaction, per backend. */
export function interactionCoverage(
  data: SupportData,
): { interaction: Interaction; results: Record<Backend, Tally> }[] {
  return INTERACTIONS.map((interaction) => {
    const groups = data.resources
      .map((resource) => resource.groups.filter((group) => group.group === interaction))
      .filter((groups) => groups.length > 0);
    return {
      interaction,
      results: Object.fromEntries(
        BACKENDS.map((backend) => [
          backend,
          tally(groups.map((resourceGroups) => groupsResult(resourceGroups, backend))),
        ]),
      ) as Record<Backend, Tally>,
    };
  });
}

/** A resource's search groups, one entry per parameter. */
export type ParameterCoverage = {
  code: string;
  url?: string;
  type?: ParamType;
  features: { feature: string; groups: SupportGroup[] }[];
  assertions: Assertion[];
  results: Record<Backend, Result>;
};

export function parameterCoverage(resource: ResourceSupport): ParameterCoverage[] {
  const parameters = new Map<string, SupportGroup[]>();
  for (const group of resource.groups) {
    if (group.group !== "search") continue;
    const code = group.searchParameterCode ?? "unknown";
    parameters.set(code, [...(parameters.get(code) ?? []), group]);
  }

  return [...parameters.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([code, groups]) => {
      const features = new Map<string, SupportGroup[]>();
      for (const group of groups) {
        const key = featureKey(group.variant);
        if (key) features.set(key, [...(features.get(key) ?? []), group]);
      }
      return {
        code,
        url: groups[0].searchParameterUrl,
        type: groups[0].searchParameterType,
        features: [...features.entries()].map(([feature, featureGroups]) => ({
          feature,
          groups: featureGroups,
        })),
        assertions: groups.flatMap((group) => group.assertions),
        results: Object.fromEntries(
          BACKENDS.map((backend) => [backend, groupsResult(groups, backend)]),
        ) as Record<Backend, Result>,
      };
    });
}

/** Everything that failed on at least one backend, grouped for reading. */
export type Gap = {
  resourceType: string;
  kind: "search" | "interaction";
  /** The search parameter code, or the interaction. */
  subject: string;
  type?: ParamType;
  features: string[];
  backends: Backend[];
  /** Every failure here is a known one (`warn`). */
  expected: boolean;
};

/** Adds a failing group to `gaps`, merging features of the same subject. */
function recordGap(gaps: Map<string, Gap>, resourceType: string, group: SupportGroup): void {
  const failing = BACKENDS.filter((backend) =>
    ["fail", "warn"].includes(group.results[backend]),
  );
  if (failing.length === 0) return;
  const expected = failing.every((backend) => group.results[backend] === "warn");

  const isSearch = group.group === "search";
  const subject = isSearch ? (group.searchParameterCode ?? "search") : group.group;
  const key = `${resourceType}|${group.group}|${subject}|${failing.join(",")}|${expected}`;
  const gap = gaps.get(key) ?? {
    resourceType,
    kind: isSearch ? "search" : "interaction",
    subject,
    type: group.searchParameterType,
    features: [],
    backends: failing,
    expected,
  };
  const feature = featureKey(group.variant);
  if (feature && !gap.features.includes(feature)) gap.features.push(feature);
  gaps.set(key, gap);
}

export function knownGaps(data: SupportData): Gap[] {
  const gaps = new Map<string, Gap>();
  for (const resource of data.resources) {
    for (const group of resource.groups) {
      recordGap(gaps, resource.resourceType, group);
    }
  }
  // New failures first, then known ones.
  return [...gaps.values()].sort((a, b) => Number(a.expected) - Number(b.expected));
}
