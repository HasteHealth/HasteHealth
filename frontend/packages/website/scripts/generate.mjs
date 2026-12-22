#!/usr/bin/env node
// Regenerates everything on the site that is derived from somewhere else.
//
// The site documents every FHIR release in scripts/generate/lib.mjs (R4, R5),
// and the steps below write each one's files.
//
//   test-support  backend/testscripts/core/{base,r5} + backend/testreports
//                   -> static/test-reports/support.json (R4), support-r5.json
//   test-suites   backend/testscripts/{us-core,g10,access-control,sql-on-fhir,carin-bb,cross-release}
//                 + their TestReports
//                   -> static/test-reports/suites/<suite>.json, static/test-reports/suites.json
//   server        the local Haste Health server (HASTE_HEALTH_* in .env): a
//                 project of each release
//                   -> static/fhir/<R4|R5>/metadata.json
//                      static/fhir/<R4|R5>/OperationDefinition/<id>.json
//                      static/mcp/tools.json
//   fhir          artifacts/ + the two above
//                   -> docs/reference/fhir/<r4|r5>/** pages,
//                      src/fhir-model/<r4|r5>/*.json,
//                      static/fhir/<R4|R5>/<Type>.json
//   social-card   support.json -> static/img/social-card.{svg,png}
//   pricing       the backend's subscription tiers (cargo) -> static/pricing/tiers.json
//
// The steps run in that order, each reading what the ones before it wrote,
// and the first failure stops the run.
//
//   pnpm generate                   everything
//   pnpm generate server fhir       only these steps
//   pnpm generate --check           fail when a committed output is stale; only
//                                   the steps that can tell (social-card, pricing)
//   pnpm generate test-support --postgres <bundle> --elasticsearch <bundle>
//                              --r5-postgres <bundle> --r5-elasticsearch <bundle>
//   pnpm generate test-suites --g10-postgres <dir> ...
//                                   step options, documented in the step's module

const STEPS = [
  "test-support",
  "test-suites",
  "server",
  "fhir",
  "social-card",
  "pricing",
];

function parse(argv) {
  const steps = [];
  const options = { check: false, args: {} };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--check") {
      options.check = true;
    } else if (arg.startsWith("--")) {
      options.args[arg.slice(2)] = argv[i + 1];
      i += 1;
    } else {
      steps.push(arg);
    }
  }
  return { steps, options };
}

const { steps, options } = parse(process.argv.slice(2));
const unknown = steps.filter((step) => !STEPS.includes(step));
if (unknown.length > 0) {
  console.error(
    `Unknown step: ${unknown.join(", ")}. Steps: ${STEPS.join(", ")}.`,
  );
  process.exit(2);
}
const selected =
  steps.length > 0 ? STEPS.filter((step) => steps.includes(step)) : STEPS;

for (const name of selected) {
  const step = await import(`./generate/${name}.mjs`);
  if (options.check && !step.check) {
    console.log(`- ${name}: has no check, skipped`);
    continue;
  }
  const started = Date.now();
  try {
    const summary = await (options.check
      ? step.check(options)
      : step.run(options));
    const seconds = ((Date.now() - started) / 1000).toFixed(1);
    console.log(`✓ ${name} (${seconds}s): ${summary}`);
  } catch (error) {
    console.error(`✗ ${name}: ${error.message}`);
    process.exit(1);
  }
}
