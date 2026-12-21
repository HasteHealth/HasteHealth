// The conformance report of each FHIR release: what its core TestScripts
// checked and what the two search backends' TestReports say about it, merged
// into the compact file the release's test coverage page downloads and its
// FHIR model pages embed.
//
//   static/test-reports/support.json      R4
//   static/test-reports/support-r5.json   R5
//
// A resource type has one TestScript, named after it. A release that tests
// what the server gets wrong apart from the rest (R5) has a second one for the
// type under known-failures/, and both make up the type's entry.
//
// Options (all optional), R4's bare and every other release's after its id:
//   --testscripts <dir>         --r5-testscripts <dir>
//                               default backend/testscripts/core/base, .../core/r5
//   --postgres <bundle>         --r5-postgres <bundle>
//   --elasticsearch <bundle>    --r5-elasticsearch <bundle>
//                               a TestReport Bundle each, default
//                               backend/testreports/<backend>.json, r5-<backend>.json
//   --output <file>             --r5-output <file>
//
// A release with no TestReports at all keeps its committed file, so a run
// whose job failed still deploys the last published results.

import fs from "node:fs";
import path from "node:path";

import {
  HASTE_ARTIFACTS,
  RELEASES,
  combine,
  jsonFiles,
  readJson,
  readResources,
  relative,
  writeFile,
} from "./lib.mjs";

const CATEGORY_URL =
  "https://haste.health/fhir/StructureDefinition/testscript-category";
// Set by `testscript run --allow-failure` on a TestReport whose failure is known.
const EXPECTED_FAILURE_URL =
  "https://haste.health/fhir/StructureDefinition/testreport-expected-failure";

const BACKENDS = ["postgres", "elasticsearch"];

const HASTE_SEARCH_PARAMETERS = path.join(
  HASTE_ARTIFACTS,
  "hastehealth-core/definitions/haste-health/search_parameter",
);

function extensionValue(extension, url) {
  const part = extension?.extension?.find((item) => item.url === url);
  if (!part) return undefined;
  return Object.entries(part).find(([key]) => key.startsWith("value"))?.[1];
}

function category(action) {
  const source = action.operation ?? action.assert;
  const extension = source?.extension?.find(
    (item) => item.url === CATEGORY_URL,
  );
  if (!extension) return undefined;
  return {
    group: extensionValue(extension, "group"),
    searchParameterUrl: extensionValue(extension, "searchParameterUrl"),
    searchParameterCode: extensionValue(extension, "searchParameterCode"),
    variant: extensionValue(extension, "variant"),
  };
}

function reportsById(file) {
  return new Map(
    readResources(file)
      .filter((resource) => resource?.resourceType === "TestReport")
      .map((report) => [report.id, report]),
  );
}

function isExpectedFailure(report) {
  return (report?.extension ?? []).some(
    (extension) =>
      extension.url === EXPECTED_FAILURE_URL && extension.valueBoolean === true,
  );
}

/**
 * A TestReport action result as the website's Result: pass | warn | fail |
 * not-run. Failures in a report marked as an expected failure become `warn`.
 * (The runner's own `warning`, a failed operation whose assertions decide the
 * outcome, counts as a pass.)
 */
function toResult(result, report) {
  if (result === "fail" || result === "error") {
    return isExpectedFailure(report) ? "warn" : "fail";
  }
  if (result === "pass" || result === "warning") return "pass";
  return "not-run";
}

const failed = (action) =>
  ["fail", "error"].includes((action.operation ?? action.assert)?.result);

/**
 * An action the runner never reached, because an earlier one of its test
 * failed, shares that failure: a search the server refuses leaves its
 * assertions without a result of their own.
 */
function actionResult(report, testIndex, actionIndex, kind) {
  const actions = report?.test?.[testIndex]?.action ?? [];
  const result =
    actions[actionIndex]?.[kind]?.result ??
    (actions.slice(0, actionIndex).some(failed) ? "fail" : undefined);
  return toResult(result, report);
}

/**
 * Canonical URL -> search parameter type, from the release's HL7 bundle and
 * Haste Health's own parameters (User, AccessPolicyV2...).
 */
function searchParameterTypes(release) {
  const resources = [
    path.join(
      release.artifacts,
      "hl7-core/definitions/hl7/search-parameters.json",
    ),
    ...jsonFiles(HASTE_SEARCH_PARAMETERS),
  ].flatMap(readResources);
  return new Map(
    resources
      .filter((resource) => resource?.resourceType === "SearchParameter")
      .map((parameter) => [parameter.url, parameter.type]),
  );
}

/**
 * The groups of one resource type: the actions of its TestScripts by category,
 * with each backend's results. `reports` is one TestScript's report per
 * backend, in the order of `testScripts`.
 */
function resourceSupport(testScripts, reports, parameterTypes) {
  const groups = new Map();

  for (const [scriptIndex, testScript] of testScripts.entries()) {
    const scriptReports = reports[scriptIndex];
    for (const [testIndex, test] of (testScript.test ?? []).entries()) {
      for (const [actionIndex, action] of (test.action ?? []).entries()) {
        const metadata = category(action);
        if (!metadata?.group) continue;
        const kind = action.operation ? "operation" : "assert";
        const key = [
          metadata.group,
          metadata.searchParameterUrl,
          metadata.variant,
        ].join("|");
        const entry = groups.get(key) ?? {
          group: metadata.group,
          searchParameterUrl: metadata.searchParameterUrl,
          searchParameterCode: metadata.searchParameterCode,
          searchParameterType: parameterTypes.get(metadata.searchParameterUrl),
          variant: metadata.variant,
          assertions: [],
          results: Object.fromEntries(BACKENDS.map((backend) => [backend, []])),
        };

        if (kind === "assert") {
          entry.assertions.push({
            label: action.assert.label ?? test.name,
            expression: action.assert.expression,
            operator: action.assert.operator,
            expected: action.assert.value,
            results: Object.fromEntries(
              Object.entries(scriptReports).map(([backend, report]) => [
                backend,
                actionResult(report, testIndex, actionIndex, kind),
              ]),
            ),
          });
        }
        for (const [backend, report] of Object.entries(scriptReports)) {
          entry.results[backend].push(
            actionResult(report, testIndex, actionIndex, kind),
          );
        }
        groups.set(key, entry);
      }
    }
  }

  return {
    testScriptUrl: testScripts[0].url,
    overall: Object.fromEntries(
      BACKENDS.map((backend) => [
        backend,
        combine(
          reports.map((scriptReports) =>
            toResult(scriptReports[backend]?.result, scriptReports[backend]),
          ),
        ),
      ]),
    ),
    groups: [...groups.values()].map((group) => ({
      ...group,
      results: Object.fromEntries(
        Object.entries(group.results).map(([backend, results]) => [
          backend,
          combine(results),
        ]),
      ),
    })),
  };
}

const SUFFIX = ".testscript.json";

const testScriptFiles = (dir) =>
  fs.existsSync(dir)
    ? fs.readdirSync(dir).filter((file) => file.endsWith(SUFFIX))
    : [];

/** One release's report, or nothing when it has no TestReports and keeps its committed file. */
function releaseSupport(release, args) {
  const testscripts = args[release.option("testscripts")] ?? release.testscripts;
  const output = args[release.option("output")] ?? release.support;
  const bundles = Object.fromEntries(
    BACKENDS.map((backend) => [
      backend,
      args[release.option(backend)] ?? release.report(backend),
    ]),
  );
  const given = BACKENDS.some((backend) => args[release.option(backend)]);
  const present = Object.values(bundles).filter((file) => fs.existsSync(file));
  if (!given && present.length === 0) {
    if (!fs.existsSync(output)) {
      throw new Error(
        `No TestReports for ${release.name} and no committed ${relative(output)}.`,
      );
    }
    return undefined;
  }
  for (const file of [testscripts, ...Object.values(bundles)]) {
    if (!fs.existsSync(file)) throw new Error(`${file} does not exist.`);
  }

  const backendReports = Object.fromEntries(
    Object.entries(bundles).map(([backend, file]) => [
      backend,
      reportsById(file),
    ]),
  );
  const parameterTypes = searchParameterTypes(release);

  const knownFailures = path.join(testscripts, "known-failures");
  const known = new Set(testScriptFiles(knownFailures));
  const files = testScriptFiles(testscripts).sort();
  const strays = [...known].filter((file) => !files.includes(file));
  if (strays.length > 0) {
    throw new Error(
      `${relative(knownFailures)} tests types that have no TestScript of their own: ${strays.join(", ")}.`,
    );
  }
  const resources = files.map((file) => {
    const testScripts = [
      path.join(testscripts, file),
      ...(known.has(file) ? [path.join(knownFailures, file)] : []),
    ].map(readJson);
    const reports = testScripts.map((testScript) =>
      Object.fromEntries(
        BACKENDS.map((backend) => [
          backend,
          backendReports[backend].get(testScript.id),
        ]),
      ),
    );
    return {
      resourceType: file.slice(0, -SUFFIX.length),
      ...resourceSupport(testScripts, reports, parameterTypes),
    };
  });

  // Compact: the coverage page downloads this file at runtime.
  const report = {
    generatedAt: new Date().toISOString(),
    backends: BACKENDS,
    resources,
  };
  writeFile(output, `${JSON.stringify(report)}\n`);
  return `${relative(output)}: ${resources.length} resource types from ${files.length + known.size} TestScripts`;
}

export async function run({ args }) {
  const written = [];
  const kept = [];
  for (const release of RELEASES) {
    const summary = releaseSupport(release, args);
    if (summary) written.push(summary);
    else kept.push(release.name);
  }
  return [
    written.length ? `Wrote ${written.join("; ")}` : undefined,
    kept.length ? `kept the committed report of ${kept.join(", ")}` : undefined,
  ]
    .filter(Boolean)
    .join("; ");
}
