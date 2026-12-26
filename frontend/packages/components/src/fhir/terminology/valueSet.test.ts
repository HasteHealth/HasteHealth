import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { ComposeRule, ValueSet } from "./types.ts";
import {
  PROBES,
  addRule,
  expansionRows,
  filterOperators,
  lintValueSet,
  moveRule,
  newCheck,
  newValueSet,
  previewOf,
  probed,
  removeRule,
  ruleKind,
  rulesOf,
  runChecks,
  searchExpansion,
  setRule,
  systemsOf,
  withCodes,
  withCompose,
  withKind,
} from "./valueSet.ts";

const SNOMED = "http://snomed.info/sct";
const GENDER = "http://hl7.org/fhir/administrative-gender";

/** A value set with a rule of each kind, and one exclusion. */
function mixed(): ValueSet {
  return {
    ...newValueSet(),
    compose: {
      include: [
        { system: GENDER },
        {
          system: SNOMED,
          concept: [{ code: "22298006", display: "Myocardial infarction" }],
        },
        {
          system: SNOMED,
          filter: [{ property: "concept", op: "is-a", value: "73211009" }],
        },
        { valueSet: ["http://hl7.org/fhir/ValueSet/languages"] },
      ],
      exclude: [{ system: GENDER, concept: [{ code: "unknown" }] }],
    },
  };
}

test("a rule is of the kind its codes, filters or value sets make it", () => {
  assert.deepEqual(rulesOf(mixed(), "include").map(ruleKind), [
    "all",
    "codes",
    "filter",
    "valueSets",
  ]);
  // A code system's rule that is limited to a value set is still its own kind.
  assert.equal(ruleKind({ system: GENDER, valueSet: ["http://x"] }), "all");
  // Empty lists say nothing.
  assert.equal(ruleKind({ system: GENDER, concept: [], filter: [] }), "all");
  assert.equal(ruleKind({ system: "" }), "all");
  assert.equal(ruleKind({ valueSet: [""] }), "valueSets");
});

test("rules are added to either list, and the last one removed takes the list with it", () => {
  const one = addRule(newValueSet(), "include", { system: GENDER });
  assert.deepEqual(one.compose, { include: [{ system: GENDER }] });

  const excluded = addRule(one, "exclude", { system: GENDER, concept: [] });
  assert.equal(rulesOf(excluded, "exclude").length, 1);
  const back = removeRule(excluded, "exclude", 0);
  assert.equal("exclude" in back.compose!, false);

  const none = removeRule(one, "include", 0);
  assert.equal("compose" in none, false);
  // What else the value set composes with is kept while a rule is left.
  const locked: ValueSet = {
    ...one,
    compose: { ...one.compose!, inactive: false, lockedDate: "2026-01-01" },
  };
  const changed = setRule(locked, "include", 0, { system: SNOMED });
  assert.deepEqual(changed.compose, {
    include: [{ system: SNOMED }],
    inactive: false,
    lockedDate: "2026-01-01",
  });
  // And is not lost with the last rule: it is a problem until there is one again.
  const emptied = removeRule(locked, "include", 0);
  assert.deepEqual(emptied.compose, {
    inactive: false,
    lockedDate: "2026-01-01",
  });
  assert.deepEqual(lintValueSet(emptied), [
    {
      severity: "error",
      message:
        "The value set says how its rules are read (see Details) but has no rule: add one that includes codes.",
      at: undefined,
    },
  ]);
  assert.deepEqual(addRule(emptied, "include", { system: GENDER }).compose, {
    inactive: false,
    lockedDate: "2026-01-01",
    include: [{ system: GENDER }],
  });
});

test("an expansion stored with the value set goes when its rules change", () => {
  const stored: ValueSet = {
    ...mixed(),
    expansion: { total: 1, contains: [{ system: GENDER, code: "male" }] },
  };
  for (const changed of [
    addRule(stored, "include", { system: GENDER }),
    setRule(stored, "include", 0, { system: SNOMED }),
    removeRule(stored, "exclude", 0),
    moveRule(stored, "include", 0, 1),
    withCompose(stored, { ...stored.compose!, inactive: true }),
  ]) {
    assert.equal("expansion" in changed, false);
  }
  // What names it does not change what it expands to.
  assert.equal("expansion" in { ...stored, title: "Another" }, true);
});

test("an exclusion added first leaves an empty include list beside it", () => {
  const only = addRule(newValueSet(), "exclude", { system: GENDER });
  assert.deepEqual(only.compose, {
    include: [],
    exclude: [{ system: GENDER }],
  });
  assert.deepEqual(
    lintValueSet(only).map((problem) => problem.message),
    ["The value set only excludes codes: it needs a rule that includes some."],
  );
});

test("a rule moves in its list, and stays at either end", () => {
  const moved = moveRule(mixed(), "include", 0, 1);
  assert.deepEqual(rulesOf(moved, "include").map(ruleKind), [
    "codes",
    "all",
    "filter",
    "valueSets",
  ]);
  const same = mixed();
  assert.equal(moveRule(same, "include", 0, -1), same);
  assert.equal(moveRule(same, "include", 3, 1), same);
});

test("a rule lists codes or filters them: changing the way drops the other", () => {
  const [, codes, filter] = rulesOf(mixed(), "include");
  assert.deepEqual(withKind(codes, "filter"), {
    system: SNOMED,
    filter: [{ property: "concept", op: "is-a", value: "" }],
  });
  assert.deepEqual(withKind(filter, "codes"), { system: SNOMED });
  assert.deepEqual(withKind(filter, "all"), { system: SNOMED });
  assert.deepEqual(withKind(codes, "codes"), codes);
  assert.deepEqual(withKind(filter, "filter"), filter);
  // A rule with no system yet is still a code system's rule.
  assert.deepEqual(withKind({ system: "", version: "" }, "all"), {
    system: "",
  });
});

test("codes are added once, and a display fills one that had none", () => {
  const rule: ComposeRule = {
    system: SNOMED,
    concept: [{ code: "1" }, { code: "2", display: "Two" }],
  };
  assert.deepEqual(
    withCodes(rule, [
      { code: "3", display: "Three" },
      { code: "1", display: "One" },
      { code: "2", display: "Deux" },
      { code: "3" },
    ]).concept,
    [
      { code: "1", display: "One" },
      { code: "2", display: "Two" },
      { code: "3", display: "Three" },
    ],
  );
  assert.deepEqual(withCodes({ system: SNOMED }, [{ code: "9" }]).concept, [
    { code: "9" },
  ]);
});

test("the value set to expand is the rules as far as they are finished", () => {
  const draft: ValueSet = {
    ...newValueSet(),
    text: { status: "generated", div: "<div/>" },
    expansion: { timestamp: "2026-01-01", contains: [{ code: "old" }] },
    compose: {
      lockedDate: "2026-01-01",
      include: [
        { system: "" },
        { valueSet: [""] },
        { system: GENDER, version: "" },
        {
          system: SNOMED,
          filter: [{ property: "concept", op: "is-a", value: "" }],
        },
        {
          system: SNOMED,
          filter: [
            { property: "concept", op: "is-a", value: "73211009" },
            { property: "", op: "=", value: "" },
          ],
        },
        { system: SNOMED, concept: [{ code: "1" }, { code: "" }] },
        { valueSet: ["http://example.org/vs", " "] },
      ],
      exclude: [{ system: "" }],
    },
  };
  const preview = previewOf(draft);
  assert.equal("expansion" in preview, false);
  assert.equal("text" in preview, false);
  assert.deepEqual(preview.compose, {
    lockedDate: "2026-01-01",
    include: [
      { system: GENDER },
      {
        system: SNOMED,
        filter: [{ property: "concept", op: "is-a", value: "73211009" }],
      },
      { system: SNOMED, concept: [{ code: "1" }] },
      { valueSet: ["http://example.org/vs"] },
    ],
  });
  assert.equal(Object.keys(preview.compose!).includes("exclude"), false);
  // The draft given is not changed.
  assert.equal(draft.compose?.include.length, 7);
});

test("with no finished rule that includes codes, there is nothing to expand", () => {
  assert.equal("compose" in previewOf(newValueSet()), false);
  const unfinished = addRule(newValueSet(), "include", { system: "" });
  assert.equal("compose" in previewOf(unfinished), false);
  const excludes = addRule(newValueSet(), "exclude", { system: GENDER });
  assert.equal("compose" in previewOf(excludes), false);
});

test("a finished value set is expanded by its rules, and no more of it", () => {
  const { resourceType, url, status, compose } = mixed();
  assert.deepEqual(previewOf(mixed()), { resourceType, status, url, compose });
  // What names and describes it expands to the same codes: it is not asked again.
  assert.deepEqual(
    previewOf({
      ...mixed(),
      title: "Another",
      description: "x",
      publisher: "y",
    }),
    previewOf(mixed()),
  );
  assert.equal(previewOf({ ...mixed(), version: "2" }).version, "2");
});

const nested = [
  {
    system: GENDER,
    code: "male",
    display: "Male",
    contains: [{ system: GENDER, code: "boy", display: "Boy" }],
  },
  // A grouping with no code of its own.
  {
    display: "Others",
    abstract: true,
    contains: [{ system: SNOMED, code: "1" }],
  },
  { system: SNOMED, code: "male", display: "Male (finding)", inactive: true },
];

test("the codes of an expansion are listed with how far under others each is", () => {
  assert.deepEqual(
    expansionRows(nested).map((row) => [row.code, row.depth, row.system]),
    [
      ["male", 0, GENDER],
      ["boy", 1, GENDER],
      ["1", 1, SNOMED],
      ["male", 0, SNOMED],
    ],
  );
  assert.equal(expansionRows(nested)[3].inactive, true);
  assert.deepEqual(expansionRows(undefined), []);
});

test("an expansion is searched by code, display and system", () => {
  const rows = expansionRows(nested);
  assert.equal(searchExpansion(rows, "  "), rows);
  assert.deepEqual(
    searchExpansion(rows, "BOY").map((row) => row.code),
    ["boy"],
  );
  assert.equal(searchExpansion(rows, "finding").length, 1);
  assert.equal(searchExpansion(rows, "snomed").length, 2);
  assert.equal(searchExpansion(rows, "absent").length, 0);
});

test("a check passes when the expansion holds its code, or does not, as expected", () => {
  const rows = expansionRows(nested);
  const outcomes = runChecks(
    [
      { id: "any", code: "male", expect: "in" },
      { id: "nested", system: GENDER, code: "boy", expect: "in" },
      { id: "other-system", system: SNOMED, code: "boy", expect: "in" },
      { id: "absent", code: "female", expect: "out" },
      { id: "present", system: SNOMED, code: "male", expect: "out" },
    ],
    rows,
  );
  assert.deepEqual(outcomes, {
    any: { pass: true, found: true, display: "Male" },
    nested: { pass: true, found: true, display: "Boy" },
    "other-system": { pass: false, found: false, display: undefined },
    absent: { pass: true, found: false, display: undefined },
    present: { pass: false, found: true, display: "Male (finding)" },
  });
});

test("a check of a code system that ignores case finds the code in any case", () => {
  const rows = expansionRows(nested);
  const checks = [
    { id: "system", system: GENDER, code: "MALE", expect: "in" },
    { id: "any", code: "Boy", expect: "in" },
    { id: "sensitive", system: SNOMED, code: "MALE", expect: "in" },
  ] as const;
  // Case counts unless the code system says it does not.
  assert.deepEqual(
    Object.values(runChecks(checks, rows)).map((outcome) => outcome.found),
    [false, false, false],
  );
  assert.deepEqual(
    Object.values(runChecks(checks, rows, new Set([GENDER]))).map(
      (outcome) => outcome.found,
    ),
    [true, true, false],
  );
});

test("a new check expects its code in the value set, and has an id of its own", () => {
  const check = newCheck(GENDER, "male");
  assert.deepEqual(
    { ...check, id: "" },
    { id: "", system: GENDER, code: "male", expect: "in" },
  );
  assert.equal("system" in newCheck(undefined), false);
  assert.notEqual(newCheck(undefined).id, newCheck(undefined).id);
});

test("the code systems of a value set are each named once", () => {
  assert.deepEqual(systemsOf(mixed()), [GENDER, SNOMED]);
  assert.deepEqual(systemsOf(newValueSet()), []);
});

test("the expansion of a probe shows what a server applies", () => {
  const all = ["male", "female", "other", "unknown"].map((code) => ({
    code,
    depth: 0,
  }));
  assert.equal(probed("filters", all), false);
  assert.equal(probed("exclusions", all), false);
  assert.equal(probed("filters", [{ code: "male", depth: 0 }]), true);
  assert.equal(
    probed(
      "exclusions",
      all.filter((row) => row.code !== "male"),
    ),
    true,
  );
  // An expansion that came back empty shows nothing.
  assert.equal(probed("filters", []), false);
  // A server that takes what is in both a rule's code system and its value
  // set lists the one code the probe names beside that rule.
  assert.equal(probed("intersections", [{ code: "male", depth: 0 }]), true);
  // One that lists the value set has not looked at the rule's code system.
  assert.equal(
    probed("intersections", [
      { code: "male", depth: 0 },
      { code: "draft", depth: 0 },
    ]),
    false,
  );
  assert.equal(probed("intersections", [{ code: "draft", depth: 0 }]), false);
  // One that lists the code system has not looked at the rule's value set.
  assert.equal(probed("intersections", all), false);
  assert.equal(probed("intersections", []), false);
  // The probes are value sets a server can expand as they are.
  for (const probe of Object.values(PROBES)) {
    assert.deepEqual(previewOf(probe), probe);
    assert.deepEqual(lintValueSet({ ...newValueSet(), ...probe }), []);
  }
});

test("R5 adds two filter operators to R4's", () => {
  assert.equal(filterOperators(false).length, 9);
  assert.deepEqual(filterOperators(true).slice(9), [
    "child-of",
    "descendent-leaf",
  ]);
});

const problems = (valueSet: ValueSet) =>
  lintValueSet(valueSet).map((problem) => [problem.at, problem.message]);

test("a new value set only lacks rules, and the mixed one lacks nothing", () => {
  assert.deepEqual(problems(newValueSet()), [
    [undefined, "The value set includes no codes yet."],
  ]);
  assert.deepEqual(problems(mixed()), []);
  assert.deepEqual(
    problems({ resourceType: "ValueSet", compose: mixed().compose }),
    [
      [undefined, "The value set has no canonical URL."],
      [undefined, "The value set has no name."],
    ],
  );
});

test("what is wrong with a rule is said of that rule", () => {
  const valueSet: ValueSet = {
    ...newValueSet(),
    compose: {
      include: [
        { system: "" },
        { valueSet: [""] },
        { system: GENDER, valueSet: [""] },
        { valueSet: ["http://a", "http://b"] },
        {
          system: SNOMED,
          concept: [{ code: "1" }, { code: "" }, { code: "1" }],
          filter: [{ property: "concept", op: "is-a", value: "" }],
        },
      ],
      exclude: [{ system: "" }],
    },
  };
  assert.deepEqual(problems(valueSet), [
    ["include:0", "The rule names no code system and no value set."],
    ["include:1", "The rule names no code system and no value set."],
    ["include:2", "A value set of the rule has no URL."],
    [
      "include:3",
      "Servers read a rule with several value sets differently: R4 says in one place the codes of any of them, in another the codes in all of them. To include the codes of each, give each its own rule.",
    ],
    ["include:4", "A rule lists codes or filters them, not both."],
    ["include:4", "A code of the rule is empty."],
    ["include:4", "The rule lists 1 twice."],
    ["include:4", "A filter needs a property, an operator and a value."],
    ["exclude:0", "The rule names no code system and no value set."],
  ]);
  // R5 settled what several value sets in a rule mean.
  assert.match(
    lintValueSet(valueSet, true).find((one) => one.at === "include:3")!.message,
    /^A rule with several value sets selects the codes that are in all of them/,
  );
});

test("codes or filters with no code system to be of are a problem", () => {
  const valueSet: ValueSet = {
    ...newValueSet(),
    compose: {
      include: [{ valueSet: ["http://a"], concept: [{ code: "1" }] }],
    },
  };
  assert.deepEqual(problems(valueSet), [
    [
      "include:0",
      "A rule that lists codes or filters them names the code system they are of.",
    ],
  ]);
});

test("a code one rule includes by name and another leaves out by name is said", () => {
  const valueSet: ValueSet = {
    ...newValueSet(),
    compose: {
      include: [
        { system: GENDER, concept: [{ code: "male" }, { code: "female" }] },
        { system: SNOMED, concept: [{ code: "male" }] },
      ],
      exclude: [
        { system: GENDER, concept: [{ code: "male" }, { code: "other" }] },
      ],
    },
  };
  assert.deepEqual(problems(valueSet), [
    [
      "exclude:0",
      "male is included by one rule and left out by this one: what is left out is not in the value set.",
    ],
  ]);
});

/** A FHIR release's own value sets, as the server and the admin app load them. */
const publishedBy = (release: string): ValueSet[] =>
  JSON.parse(
    readFileSync(
      new URL(
        `../../../../../../artifacts/${release}/hl7-core/definitions/hl7/valuesets.min.json`,
        import.meta.url,
      ),
      "utf8",
    ),
  )
    .entry.map((entry: { resource: ValueSet }) => entry.resource)
    .filter((resource: ValueSet) => resource.resourceType === "ValueSet");

for (const release of ["r4", "r5"]) {
  test(`every value set FHIR ${release.toUpperCase()} publishes is rules the editor has a card for`, () => {
    const published = publishedBy(release);
    assert.ok(published.length > 600);
    const kinds = new Map<string, number>();
    for (const valueSet of published) {
      for (const list of ["include", "exclude"] as const) {
        for (const rule of rulesOf(valueSet, list)) {
          const kind = ruleKind(rule);
          kinds.set(kind, (kinds.get(kind) ?? 0) + 1);
          // Changing a rule to the kind it is leaves it as it was.
          if (kind !== "valueSets") {
            assert.deepEqual(withKind(rule, kind), rule, valueSet.url);
          }
        }
      }
      // Nothing published is unfinished: its rules are expanded as they are.
      assert.deepEqual(
        previewOf(valueSet).compose,
        valueSet.compose,
        valueSet.url,
      );
      assert.deepEqual(
        lintValueSet(valueSet, release === "r5").filter(
          (problem) => problem.severity === "error",
        ),
        [],
        valueSet.url,
      );
    }
    assert.deepEqual([...kinds.keys()].sort(), [
      "all",
      "codes",
      "filter",
      "valueSets",
    ]);
  });
}
