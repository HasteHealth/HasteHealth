import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  addConcept,
  addProperty,
  allExpanded,
  pathOf,
  canRetire,
  conceptAt,
  conceptRows,
  countConcepts,
  freeCode,
  hierarchyProperty,
  importConcepts,
  indentConcept,
  isDateTime,
  isRetired,
  keyOf,
  lintCodeSystem,
  moveConcept,
  newCodeSystem,
  outdentConcept,
  removeConcept,
  removeProperty,
  reopened,
  retireConcept,
  revealed,
  propertyUse,
  propertyValues,
  setConcept,
  setProperty,
  STANDARD_PROPERTIES,
  walk,
  withContent,
  withPropertyValue,
} from "./codeSystem.ts";
import type { CodeSystem, Concept } from "./types.ts";

/** A code system of animals: two classes, one with a class of its own. */
function animals(): CodeSystem {
  return {
    ...newCodeSystem(),
    hierarchyMeaning: "is-a",
    count: 6,
    concept: [
      {
        code: "mammal",
        display: "Mammal",
        concept: [
          { code: "dog", display: "Dog" },
          {
            code: "cat",
            display: "Cat",
            definition: "A small feline",
            concept: [{ code: "lynx", display: "Lynx" }],
          },
        ],
      },
      { code: "bird", display: "Bird", concept: [{ code: "owl" }] },
    ],
  };
}

const codes = (concepts: readonly Concept[] | undefined) =>
  [...walk(concepts)].map(
    ({ concept, path }) => `${keyOf(path)}=${concept.code}`,
  );

test("a concept is found by the index at each level down to it", () => {
  const { concept } = animals();
  assert.equal(conceptAt(concept, [0, 1, 0])?.code, "lynx");
  assert.equal(conceptAt(concept, [1])?.code, "bird");
  assert.equal(conceptAt(concept, [4]), undefined);
  assert.equal(conceptAt(concept, []), undefined);
  assert.deepEqual(pathOf(keyOf([0, 1, 0])), [0, 1, 0]);
  assert.deepEqual(pathOf(""), []);
});

test("walking visits a concept before the ones below it", () => {
  assert.deepEqual(codes(animals().concept), [
    "0=mammal",
    "0.0=dog",
    "0.1=cat",
    "0.1.0=lynx",
    "1=bird",
    "1.0=owl",
  ]);
  assert.equal(countConcepts(animals().concept), 6);
  assert.equal(countConcepts(undefined), 0);
});

test("a concept is added after the last, or at an index, and is the one selected", () => {
  const last = addConcept(animals(), []);
  assert.deepEqual(last.selected, [2]);
  assert.equal(conceptAt(last.codeSystem.concept, [2])?.code, "new-code");

  const between = addConcept(animals(), [0], 1);
  assert.deepEqual(between.selected, [0, 1]);
  assert.deepEqual(
    conceptAt(between.codeSystem.concept, [0])?.concept?.map((c) => c.code),
    ["dog", "new-code", "cat"],
  );

  const under = addConcept(animals(), [0, 0]);
  assert.deepEqual(under.selected, [0, 0, 0]);
  assert.equal(
    conceptAt(under.codeSystem.concept, [0, 0, 0])?.code,
    "new-code",
  );
});

test("a new concept gets a code no other has", () => {
  const once = addConcept(animals(), []).codeSystem;
  const twice = addConcept(once, []).codeSystem;
  assert.equal(conceptAt(twice.concept, [3])?.code, "new-code-2");
  assert.equal(freeCode(twice.concept), "new-code-3");
  assert.equal(freeCode(undefined, "x"), "x");
});

test("a complete code system counts its concepts as they change, another does not", () => {
  assert.equal(addConcept(animals(), []).codeSystem.count, 7);
  assert.equal(removeConcept(animals(), [0]).codeSystem.count, 2);
  const fragment = { ...animals(), content: "fragment", count: 40 };
  assert.equal(addConcept(fragment, []).codeSystem.count, 40);
});

test("removing a concept removes the ones below it, and selects what is nearest", () => {
  const cat = removeConcept(animals(), [0, 1]);
  assert.deepEqual(codes(cat.codeSystem.concept), [
    "0=mammal",
    "0.0=dog",
    "1=bird",
    "1.0=owl",
  ]);
  assert.deepEqual(cat.selected, [0, 0]);

  // The only one below a concept: what held it is selected, and holds nothing.
  const owl = removeConcept(animals(), [1, 0]);
  assert.deepEqual(owl.selected, [1]);
  assert.equal("concept" in conceptAt(owl.codeSystem.concept, [1])!, false);

  assert.deepEqual(removeConcept(animals(), [0]).selected, [0]);
  const one: CodeSystem = { ...newCodeSystem(), concept: [{ code: "a" }] };
  const none = removeConcept(one, [0]);
  assert.equal(none.selected, undefined);
  assert.equal("concept" in none.codeSystem, false);
});

test("a concept moves among the ones beside it, and stays at either end", () => {
  const down = moveConcept(animals(), [0, 0], 1);
  assert.deepEqual(down.selected, [0, 1]);
  assert.deepEqual(
    conceptAt(down.codeSystem.concept, [0])?.concept?.map((c) => c.code),
    ["cat", "dog"],
  );
  const stays = moveConcept(animals(), [0, 0], -1);
  assert.deepEqual(stays.selected, [0, 0]);
  assert.deepEqual(codes(stays.codeSystem.concept), codes(animals().concept));
});

test("a concept goes under the one above it, and back out beside it", () => {
  const inside = indentConcept(animals(), [1]);
  assert.deepEqual(inside.selected, [0, 2]);
  assert.deepEqual(codes(inside.codeSystem.concept), [
    "0=mammal",
    "0.0=dog",
    "0.1=cat",
    "0.1.0=lynx",
    "0.2=bird",
    "0.2.0=owl",
  ]);
  const out = outdentConcept(inside.codeSystem, [0, 2]);
  assert.deepEqual(out.selected, [1]);
  assert.deepEqual(codes(out.codeSystem.concept), codes(animals().concept));

  // The first of its level has none above it; a top concept has nowhere out.
  assert.deepEqual(indentConcept(animals(), [0]).selected, [0]);
  assert.deepEqual(outdentConcept(animals(), [1]).selected, [1]);
});

test("a concept taken out lands just after what held it", () => {
  const out = outdentConcept(animals(), [0, 0]);
  assert.deepEqual(out.selected, [1]);
  assert.deepEqual(
    out.codeSystem.concept?.map((concept) => concept.code),
    ["mammal", "dog", "bird"],
  );
});

test("a text emptied is left out of the concept, but its code is kept", () => {
  const cleared = setConcept(animals(), [0, 1], { definition: "", code: "" });
  const cat = conceptAt(cleared.concept, [0, 1])!;
  assert.equal("definition" in cat, false);
  assert.equal(cat.code, "");
  assert.equal(cat.display, "Cat");
  assert.equal(cat.concept?.length, 1);
});

test("the tree shows what is open, with how deep each row is", () => {
  const closed = conceptRows(animals().concept, { expanded: new Set() });
  assert.deepEqual(
    closed.map((row) => [row.concept.code, row.depth, row.children]),
    [
      ["mammal", 0, 2],
      ["bird", 0, 1],
    ],
  );
  const open = conceptRows(animals().concept, { expanded: new Set(["0"]) });
  assert.deepEqual(
    open.map((row) => [row.concept.code, row.depth, row.expanded]),
    [
      ["mammal", 0, true],
      ["dog", 1, false],
      ["cat", 1, false],
      ["bird", 0, false],
    ],
  );
  assert.equal(
    conceptRows(animals().concept, {
      expanded: allExpanded(animals().concept),
    }).length,
    6,
  );
});

test("a search keeps what matches and what holds it, open", () => {
  const rows = conceptRows(animals().concept, {
    expanded: new Set(),
    query: " LYNX ",
  });
  assert.deepEqual(
    rows.map((row) => row.concept.code),
    ["mammal", "cat", "lynx"],
  );
  // The definition is searched too.
  assert.deepEqual(
    conceptRows(animals().concept, {
      expanded: new Set(),
      query: "feline",
    }).map((row) => row.concept.code),
    ["mammal", "cat"],
  );
});

test("the flat list is every concept at one depth, with what holds it", () => {
  const rows = conceptRows(animals().concept, {
    expanded: new Set(),
    flat: true,
  });
  assert.deepEqual(
    rows.map((row) => [row.concept.code, row.depth, row.parent]),
    [
      ["mammal", 0, undefined],
      ["dog", 0, "mammal"],
      ["cat", 0, "mammal"],
      ["lynx", 0, "cat"],
      ["bird", 0, undefined],
      ["owl", 0, "bird"],
    ],
  );
  const found = conceptRows(animals().concept, {
    expanded: new Set(),
    flat: true,
    query: "owl",
  });
  assert.deepEqual(
    found.map((row) => row.key),
    ["1.0"],
  );
});

test("the rows that were open are open after concepts move", () => {
  const before = animals();
  // mammal and cat are open; bird is not.
  const expanded = new Set(["0", "0.1"]);
  const after = moveConcept(before, [0], 1).codeSystem;
  assert.deepEqual(
    [...reopened(before.concept, after.concept, expanded)].sort(),
    ["1", "1.1"],
  );
  // A row whose concepts are gone is no longer one to open.
  const without = removeConcept(before, [0, 1, 0]).codeSystem;
  assert.deepEqual(
    [...reopened(before.concept, without.concept, expanded)],
    ["0"],
  );
});

test("what holds the concepts just imported is opened to show them", () => {
  const { codeSystem } = importConcepts(animals(), [
    { code: "wolf", parent: "dog" },
    { code: "fish" },
  ]);
  assert.deepEqual(
    [
      ...revealed(
        codeSystem.concept,
        new Set(["wolf", "fish"]),
        new Set(["1"]),
      ),
    ].sort(),
    ["0", "0.0", "1"],
  );
});

test("a concept's values of a property are read whatever their type, and written where they were", () => {
  const concept: Concept = {
    code: "dog",
    property: [
      { code: "legs", valueInteger: 4 },
      { code: "status", valueCode: "active" },
      { code: "sound", valueString: "woof" },
      { code: "sound", valueString: "bark" },
    ],
  };
  assert.deepEqual(propertyValues(concept, "sound"), ["woof", "bark"]);
  assert.deepEqual(propertyValues(concept, "none"), []);

  const status = { code: "status", type: "code" } as const;
  assert.deepEqual(withPropertyValue(concept, status, 0, "retired"), [
    { code: "legs", valueInteger: 4 },
    { code: "status", valueCode: "retired" },
    { code: "sound", valueString: "woof" },
    { code: "sound", valueString: "bark" },
  ]);
  // One more value of a property follows the ones it has.
  const sound = { code: "sound", type: "string" } as const;
  const last = { code: "last", valueCode: "y" };
  assert.deepEqual(
    withPropertyValue(
      { ...concept, property: [...(concept.property ?? []), last] },
      sound,
      2,
      "howl",
    ).map((property) => property.code),
    ["legs", "status", "sound", "sound", "sound", "last"],
  );
  // A property the concept has no value of goes after the others.
  const tame = { code: "tame", type: "boolean" } as const;
  assert.deepEqual(withPropertyValue(concept, tame, 0, true).at(-1), {
    code: "tame",
    valueBoolean: true,
  });
  // Nothing typed takes a value away, and only that one.
  assert.deepEqual(withPropertyValue(concept, sound, 0, undefined), [
    { code: "legs", valueInteger: 4 },
    { code: "status", valueCode: "active" },
    { code: "sound", valueString: "bark" },
  ]);
  assert.equal(withPropertyValue(concept, status, 0, undefined).length, 3);
});

test("a value that is changed keeps what else its entry holds", () => {
  const extension = [{ url: "http://example.org/source", valueString: "x" }];
  const concept: Concept = {
    code: "dog",
    property: [
      { code: "sound", id: "s1", extension, valueString: "woof" },
      {
        code: "kind",
        valueCoding: { system: "http://example.org/kinds", code: "pet" },
      },
    ],
  };
  assert.deepEqual(
    withPropertyValue(concept, { code: "sound", type: "string" }, 0, "bark"),
    [
      { code: "sound", id: "s1", extension, valueString: "bark" },
      concept.property![1],
    ],
  );
  // A property defined anew as another type holds its value as that type.
  assert.deepEqual(
    withPropertyValue(concept, { code: "sound", type: "code" }, 0, "bark")[0],
    { code: "sound", id: "s1", extension, valueCode: "bark" },
  );
});

test("a property is not given the code of another, or none", () => {
  const base = addProperty(withLegs(), { code: "tame", type: "boolean" });
  // Their values could not be told apart again.
  assert.equal(setProperty(base, 1, { code: "legs" }), base);
  assert.equal(setProperty(base, 1, { code: "" }), base);
  assert.equal(
    setProperty(base, 1, { code: "wild" }).property?.[1].code,
    "wild",
  );
});

test("a dateTime is one the server reads", () => {
  for (const text of [
    "2026",
    "2026-01",
    "2026-01-31",
    "2026-01-31T09:30:00Z",
    "2026-01-31T09:30:00.125+05:30",
    "2026-12-31T23:59:60-14:00",
  ]) {
    assert.equal(isDateTime(text), true, text);
  }
  for (const text of [
    "",
    "0000",
    "26",
    "2026-13",
    "2026-00-10",
    "2026-01-32",
    "2026-1-5",
    // A time is to the second, with its zone, and of a day.
    "2026-01-31T09:30Z",
    "2026-01-31T09:30:00",
    "2026-01T09:30:00Z",
    "2026-01-31T24:00:00Z",
    "2026-01-31T09:60:00Z",
    "2026-01-31T09:30:00+15:00",
    "2026-01-31T09:30:00Z ",
  ]) {
    assert.equal(isDateTime(text), false, text);
  }
});

test("a property is not defined under a code the code system uses for another", () => {
  const INACTIVE = "http://hl7.org/fhir/concept-properties#inactive";
  const STATUS = "http://hl7.org/fhir/concept-properties#status";
  const codes = (codeSystem: ReturnType<typeof animals>) =>
    (codeSystem.property ?? []).map((one) => `${one.code} ${one.uri ?? ""}`);

  // `inactive` is not a boolean here: FHIR's `status` is defined and says it.
  const coded = addProperty(animals(), { code: "inactive", type: "code" });
  assert.equal(canRetire(coded), true);
  const byStatus = retireConcept(coded, [1], true);
  assert.deepEqual(codes(byStatus), ["inactive ", `status ${STATUS}`]);
  const bird = conceptAt(byStatus.concept, [1])!;
  assert.deepEqual(bird.property, [{ code: "status", valueCode: "retired" }]);
  assert.equal(isRetired(byStatus, bird), true);
  assert.deepEqual(
    lintCodeSystem(byStatus).filter((one) =>
      /Two properties/.test(one.message),
    ),
    [],
  );

  // `inactive` is another property's code, under another URI.
  const foreign = addProperty(animals(), {
    code: "inactive",
    uri: "http://example.org/props#inactive",
    type: "boolean",
  });
  assert.deepEqual(codes(retireConcept(foreign, [1], true)), [
    "inactive http://example.org/props#inactive",
    `status ${STATUS}`,
  ]);

  // `status` is taken and `inactive` is free: FHIR's `inactive` is defined.
  const stated = addProperty(animals(), {
    code: "status",
    uri: "http://example.org/props#status",
    type: "string",
  });
  assert.deepEqual(codes(retireConcept(stated, [1], true)), [
    "status http://example.org/props#status",
    `inactive ${INACTIVE}`,
  ]);

  // Both codes are another property's: there is no way to say it.
  const both = addProperty(foreign, {
    code: "status",
    uri: "http://example.org/props#status",
    type: "string",
  });
  assert.equal(canRetire(both), false);
  assert.equal(retireConcept(both, [1], true), both);
});

test("a concept no longer in use is said so with the property the code system has for it", () => {
  // With neither, FHIR's `inactive` is defined.
  const plain = retireConcept(animals(), [0, 0], true);
  assert.deepEqual(plain.property, [
    {
      code: "inactive",
      uri: "http://hl7.org/fhir/concept-properties#inactive",
      description: "The concept is not for current use",
      type: "boolean",
    },
  ]);
  const dog = conceptAt(plain.concept, [0, 0])!;
  assert.deepEqual(dog.property, [{ code: "inactive", valueBoolean: true }]);
  assert.equal(isRetired(plain, dog), true);
  assert.equal(isRetired(plain, conceptAt(plain.concept, [0])!), false);
  const back = retireConcept(plain, [0, 0], false);
  assert.equal("property" in conceptAt(back.concept, [0, 0])!, false);

  // A code system that records a status says it there, whatever it calls it.
  const withStatus = addProperty(animals(), {
    code: "state",
    uri: "http://hl7.org/fhir/concept-properties#status",
    type: "code",
  });
  const retired = retireConcept(withStatus, [1], true);
  assert.equal(retired.property?.length, 1);
  assert.deepEqual(conceptAt(retired.concept, [1])?.property, [
    { code: "state", valueCode: "retired" },
  ]);
  assert.equal(isRetired(retired, conceptAt(retired.concept, [1])!), true);
});

test("the properties offered are ones FHIR defines", () => {
  const bundle = JSON.parse(
    readFileSync(
      new URL(
        "../../../../../../artifacts/r5/hl7-core/definitions/hl7/valuesets.min.json",
        import.meta.url,
      ),
      "utf8",
    ),
  ) as { entry: { resource: CodeSystem }[] };
  const defined = bundle.entry
    .map((entry) => entry.resource)
    .find((one) => one.url === "http://hl7.org/fhir/concept-properties");
  const codes = new Set(defined?.concept?.map((concept) => concept.code));
  assert.ok(codes.size > 0);
  for (const property of STANDARD_PROPERTIES) {
    assert.ok(codes.has(property.code), property.code);
    assert.equal(
      property.uri,
      `http://hl7.org/fhir/concept-properties#${property.code}`,
    );
  }
});

test("a code system that lists its concepts flat may say what each is under with a property", () => {
  const flat: CodeSystem = {
    ...newCodeSystem(),
    property: [
      {
        code: "subsumedBy",
        uri: "http://hl7.org/fhir/concept-properties#parent",
        type: "code",
      },
    ],
    concept: [
      { code: "a" },
      { code: "b", property: [{ code: "subsumedBy", valueCode: "a" }] },
    ],
  };
  assert.equal(hierarchyProperty(flat)?.code, "subsumedBy");
  // Concepts under each other say it themselves.
  assert.equal(hierarchyProperty(animals()), undefined);
  assert.equal(
    hierarchyProperty({
      ...flat,
      concept: [{ code: "a", concept: [{ code: "b" }] }],
    }),
    undefined,
  );
});

test("the count of a code system that is not complete is its author's, unless it counts what is here", () => {
  const fragment: CodeSystem = { ...animals(), content: "fragment", count: 6 };
  // Six are here and six is the count: it goes on counting them.
  assert.equal(addConcept(fragment, []).codeSystem.count, 7);
  // 500 in all, of which these are some.
  const part = { ...fragment, count: 500 };
  assert.equal(addConcept(part, []).codeSystem.count, 500);
  assert.equal(withContent(part, "complete").count, 6);
  assert.equal(
    "supplements" in withContent({ ...part, supplements: "x" }, "fragment"),
    false,
  );
});

test("a concept with no code does not stop the table, the search or the checks", () => {
  const broken = {
    ...animals(),
    concept: [{ display: "Nameless" } as unknown as Concept, { code: "b" }],
  };
  assert.equal(
    conceptRows(broken.concept, { expanded: new Set(), query: "b" }).length,
    1,
  );
  assert.equal(freeCode(broken.concept), "new-code");
  assert.ok(
    lintCodeSystem(broken).some(
      (one) => one.message === "A concept has no code.",
    ),
  );
});

test("the row being edited stays while what is searched for no longer matches it", () => {
  const { concept } = animals();
  const found = conceptRows(concept, { expanded: new Set(), query: "dog" });
  const dog = found.find((row) => row.concept.code === "dog")!;
  const renamed = setConcept(animals(), dog.path, {
    code: "hound",
    display: "Hound",
    definition: "",
  }).concept;
  assert.equal(
    conceptRows(renamed, { expanded: new Set(), query: "dog" }).some(
      (row) => row.key === dog.key,
    ),
    false,
  );
  for (const flat of [false, true]) {
    assert.equal(
      conceptRows(renamed, {
        expanded: new Set(),
        query: "dog",
        keep: dog.key,
        flat,
      }).some((row) => row.key === dog.key),
      true,
    );
  }
});

test("rows imported into a code system whose codes ignore case update the code they match", () => {
  const insensitive = { ...animals(), caseSensitive: false };
  const { codeSystem, added, updated } = importConcepts(insensitive, [
    { code: "DOG", display: "Hound" },
    { code: "Fox", parent: "MAMMAL" },
  ]);
  assert.deepEqual([added, updated], [1, 1]);
  assert.equal(conceptAt(codeSystem.concept, [0, 0])?.code, "dog");
  assert.equal(conceptAt(codeSystem.concept, [0, 0])?.display, "Hound");
  assert.ok(
    conceptAt(codeSystem.concept, [0])?.concept?.some(
      (one) => one.code === "Fox",
    ),
  );
});

/** The animals, with how many legs two of them have. */
function withLegs(): CodeSystem {
  const defined = addProperty(animals(), { code: "legs", type: "integer" });
  const dog = setConcept(defined, [0, 0], {
    property: [{ code: "legs", valueInteger: 4 }],
  });
  return setConcept(dog, [1, 0], {
    property: [
      { code: "legs", valueInteger: 2 },
      { code: "nocturnal", valueBoolean: true },
    ],
  });
}

test("renaming a property renames it on every concept that has it", () => {
  const renamed = setProperty(withLegs(), 0, { code: "limbs" });
  assert.equal(renamed.property?.[0].code, "limbs");
  assert.deepEqual(conceptAt(renamed.concept, [0, 0])?.property, [
    { code: "limbs", valueInteger: 4 },
  ]);
  assert.deepEqual(
    propertyValues(conceptAt(renamed.concept, [1, 0])!, "limbs"),
    [2],
  );
  assert.deepEqual(
    [...propertyUse(renamed)],
    [
      ["limbs", 2],
      ["nocturnal", 1],
    ],
  );
  // Another change leaves the concepts as they are.
  const base = withLegs();
  const described = setProperty(base, 0, { description: "How many" });
  assert.equal(described.concept, base.concept);
  assert.equal(described.property?.[0].description, "How many");
});

test("removing a property removes its values from every concept", () => {
  const removed = removeProperty(withLegs(), 0);
  assert.equal("property" in removed, false);
  assert.equal("property" in conceptAt(removed.concept, [0, 0])!, false);
  assert.deepEqual(conceptAt(removed.concept, [1, 0])?.property, [
    { code: "nocturnal", valueBoolean: true },
  ]);
  // The concepts below are kept.
  assert.equal(countConcepts(removed.concept), 6);
});

test("imported rows become concepts under the parent each names", () => {
  const { codeSystem, added, updated } = importConcepts(animals(), [
    { code: "wolf", display: "Wolf", parent: "dog" },
    { code: "fish", display: "Fish" },
    // Named before it is defined.
    { code: "trout", parent: "salmonid" },
    { code: "salmonid", parent: "fish" },
    { code: "cat", display: "House cat" },
  ]);
  assert.equal(added, 4);
  assert.equal(updated, 1);
  assert.deepEqual(codes(codeSystem.concept), [
    "0=mammal",
    "0.0=dog",
    "0.0.0=wolf",
    "0.1=cat",
    "0.1.0=lynx",
    "1=bird",
    "1.0=owl",
    "2=fish",
    "2.0=salmonid",
    "2.0.0=trout",
  ]);
  assert.equal(conceptAt(codeSystem.concept, [0, 1])?.display, "House cat");
  assert.equal(
    conceptAt(codeSystem.concept, [0, 1])?.definition,
    "A small feline",
  );
  assert.equal(codeSystem.count, 10);
  // The code system given is not changed.
  assert.equal(countConcepts(animals().concept), 6);
});

test("imported rows go under the concept chosen unless they name a parent", () => {
  const { codeSystem } = importConcepts(
    animals(),
    [
      { code: "eagle" },
      { code: "fox", parent: "mammal" },
      { code: "x", parent: "unknown" },
    ],
    [1],
  );
  assert.deepEqual(
    conceptAt(codeSystem.concept, [1])?.concept?.map((c) => c.code),
    ["owl", "eagle", "x"],
  );
  assert.equal(conceptAt(codeSystem.concept, [0, 2])?.code, "fox");
});

test("rows that name each other as parent do not hold each other", () => {
  const { codeSystem, added } = importConcepts(newCodeSystem(), [
    { code: "a", parent: "b" },
    { code: "b", parent: "a" },
    { code: "self", parent: "self" },
  ]);
  assert.equal(added, 3);
  assert.equal(countConcepts(codeSystem.concept), 3);
  assert.deepEqual(codes(codeSystem.concept), ["0=b", "0.0=a", "1=self"]);
});

const messages = (codeSystem: CodeSystem) =>
  lintCodeSystem(codeSystem).map((problem) => problem.message);

test("a new code system and the animals have nothing wrong", () => {
  assert.deepEqual(messages(newCodeSystem()), []);
  assert.deepEqual(messages(animals()), []);
  assert.deepEqual(
    messages({
      ...withLegs(),
      property: [
        { code: "legs", type: "integer" },
        { code: "nocturnal", type: "boolean" },
      ],
    }),
    [],
  );
});

test("what names a code system is asked for", () => {
  assert.deepEqual(messages({ resourceType: "CodeSystem" }), [
    "The code system has no canonical URL.",
    "The code system has no name.",
    "The code system does not say how much of it is here.",
  ]);
  assert.deepEqual(messages({ ...newCodeSystem(), name: "my codes" }), [
    "The name should start with a capital and hold only letters, digits and underscores.",
  ]);
  assert.deepEqual(messages({ ...newCodeSystem(), content: "supplement" }), [
    "A supplement names the code system it adds to.",
  ]);
  assert.deepEqual(messages({ ...animals(), count: 3 }), [
    "The count (3) is below the 6 concepts defined here (see Details).",
  ]);
});

test("a code two concepts have is a problem of the second", () => {
  const twice = setConcept(animals(), [1, 0], { code: "dog" });
  assert.deepEqual(lintCodeSystem(twice), [
    {
      severity: "error",
      message: "Two concepts have the code dog.",
      at: "1.0",
    },
  ]);
  // Codes differ by case unless the code system says they do not.
  const shouted = setConcept(animals(), [1, 0], { code: "DOG" });
  assert.deepEqual(messages(shouted), []);
  assert.deepEqual(messages({ ...shouted, caseSensitive: false }), [
    "Two concepts have the code DOG.",
  ]);
  assert.deepEqual(lintCodeSystem(setConcept(animals(), [1], { code: "" })), [
    { severity: "error", message: "A concept has no code.", at: "1" },
  ]);
});

test("a property is to be defined, once, and of the type it is defined as", () => {
  assert.deepEqual(lintCodeSystem(withLegs()), [
    {
      severity: "warning",
      message: "owl has a property the code system does not define: nocturnal.",
      at: "1.0",
    },
  ]);
  const text = setProperty(withLegs(), 0, { type: "string" });
  assert.equal(
    messages(text)[0],
    "The legs of dog is not a string, as the property is defined.",
  );
  const twice = addProperty(
    addProperty(withLegs(), { code: "legs", type: "integer" }),
    {
      code: "",
      type: "string",
    },
  );
  assert.deepEqual(
    lintCodeSystem(twice)
      .filter((problem) => problem.at?.startsWith("property:"))
      .map((problem) => [problem.at, problem.message]),
    [
      ["property:1", "Two properties have the code legs."],
      ["property:2", "A property has no code."],
    ],
  );
});

test("concepts under others ask what being under one means", () => {
  const { hierarchyMeaning, ...unsaid } = animals();
  assert.equal(hierarchyMeaning, "is-a");
  assert.deepEqual(lintCodeSystem(unsaid), [
    {
      severity: "warning",
      message:
        "Concepts are under other concepts, but the code system does not say what that means (see Details).",
      at: undefined,
    },
  ]);
});

/** A FHIR release's own code systems, as the server and the admin app load them. */
const publishedBy = (release: string): CodeSystem[] =>
  JSON.parse(
    readFileSync(
      new URL(
        `../../../../../../artifacts/${release}/hl7-core/definitions/hl7/valuesets.min.json`,
        import.meta.url,
      ),
      "utf8",
    ),
  )
    .entry.map((entry: { resource: CodeSystem }) => entry.resource)
    .filter((resource: CodeSystem) => resource.resourceType === "CodeSystem");

for (const release of ["r4", "r5"]) {
  test(`every code system FHIR ${release.toUpperCase()} publishes is shown whole, and edited without loss`, () => {
    const published = publishedBy(release);
    assert.ok(published.length > 400);
    for (const codeSystem of published) {
      const count = countConcepts(codeSystem.concept);
      const open = conceptRows(codeSystem.concept, {
        expanded: allExpanded(codeSystem.concept),
      });
      assert.equal(open.length, count, codeSystem.url);
      assert.equal(
        conceptRows(codeSystem.concept, { expanded: new Set(), flat: true })
          .length,
        count,
        codeSystem.url,
      );
      for (const row of open) {
        assert.equal(conceptAt(codeSystem.concept, row.path), row.concept);
      }
      if (count === 0) continue;
      // Adding a concept and removing it again leaves what was there.
      const added = addConcept(codeSystem, []);
      const back = removeConcept(added.codeSystem, added.selected!).codeSystem;
      assert.deepEqual(back.concept, codeSystem.concept, codeSystem.url);
      // Published code systems use properties as they define them.
      assert.deepEqual(
        lintCodeSystem(codeSystem).filter(
          (problem) =>
            problem.severity === "error" &&
            !problem.message.startsWith("The count"),
        ),
        [],
        codeSystem.url,
      );
    }
  });
}
