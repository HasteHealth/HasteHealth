// Fails when pnpm-lock.yaml resolves two versions of one CodeMirror or Lezer package.
//
// CodeMirror compares its extensions, facets and state fields by identity, so two
// copies of @codemirror/state (or view, language, @lezer/highlight...) in one app
// break its editors without an error at build time. The overrides in
// pnpm-workspace.yaml hold each to one version; this keeps it that way.
//
// Run from frontend/: `pnpm check:codemirror`.
import { readFileSync } from "node:fs";

const lockfile = new URL("../pnpm-lock.yaml", import.meta.url);
const text = readFileSync(lockfile, "utf8");

const SINGLETONS =
  /^(codemirror|style-mod|@codemirror\/[a-z-]+|@lezer\/[a-z-]+)$/;

/** name -> versions, from the `packages:` entries (`  '@codemirror/state@6.7.6':`). */
const versions = new Map();
let inPackages = false;
for (const line of text.split("\n")) {
  if (/^\S/.test(line)) inPackages = line.startsWith("packages:");
  if (!inPackages) continue;
  const entry = /^ {2}'?((?:@[^/@'\s]+\/)?[^@'\s]+)@([^('\s:]+)/.exec(line);
  if (!entry) continue;
  const [, name, version] = entry;
  if (!SINGLETONS.test(name)) continue;
  if (!versions.has(name)) versions.set(name, new Set());
  versions.get(name).add(version);
}

const duplicated = [...versions].filter(([, found]) => found.size > 1);
if (duplicated.length > 0) {
  console.error("CodeMirror packages resolved to more than one version:");
  for (const [name, found] of duplicated) {
    console.error(`  ${name}: ${[...found].join(", ")}`);
  }
  console.error(
    "Hold each to one version with the overrides in pnpm-workspace.yaml, then run pnpm install.",
  );
  process.exit(1);
}

console.log(
  `One version of each of ${versions.size} CodeMirror and Lezer packages.`,
);
