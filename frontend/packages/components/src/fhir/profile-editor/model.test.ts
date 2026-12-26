import assert from "node:assert/strict";
import fs from "node:fs";
import { describe, test } from "node:test";

import {
  addSlice,
  awaitsDefinitions,
  buildRows,
  cardinality,
  childrenOf,
  constrain,
  discriminatorsOf,
  elementAt,
  generateSnapshot,
  heldValue,
  holderId,
  isOfResource,
  isSlice,
  keptType,
  kindOf,
  lastSegment,
  lintProfile,
  newProfile,
  ownSliceName,
  removeConstraints,
  removeSlicing,
  renameSlice,
  resetElement,
  retyped,
  snapshotIsStale,
  snapshotOf,
  typeMustSupport,
  typeName,
  typeSummary,
  valueKey,
  valueSummary,
  withBase,
  withBinding,
  withCanonicals,
  withDifferential,
  withIds,
  withTypeMustSupport,
  withUrl,
} from "./model.ts";
import type { Element, ElementType, Generated, Profile } from "./types.ts";

const ARTIFACTS = new URL("../../../../../../artifacts/r4/", import.meta.url);

/** Every StructureDefinition of the R4 core package, and of US Core 7.0.0. */
const loaded = new Map<string, Profile>();
for (const file of [
  "profiles-resources",
  "profiles-types",
  "extension-definitions",
  "profiles-others",
]) {
  const bundle = JSON.parse(
    fs.readFileSync(
      new URL(`hl7-core/definitions/hl7/${file}.min.json`, ARTIFACTS),
      "utf8",
    ),
  ) as { entry: { resource: Profile }[] };
  for (const { resource } of bundle.entry) {
    if (resource.resourceType === "StructureDefinition" && resource.url) {
      loaded.set(resource.url, resource);
    }
  }
}
const US_CORE = new URL("hl7.fhir.us.core-7.0.0/", ARTIFACTS);
const usCore: Profile[] = [];
for (const file of fs.readdirSync(US_CORE)) {
  if (!file.startsWith("StructureDefinition-")) continue;
  const profile = JSON.parse(
    fs.readFileSync(new URL(file, US_CORE), "utf8"),
  ) as Profile;
  loaded.set(profile.url as string, profile);
  usCore.push(profile);
}
const definitions = { get: (url: string) => loaded.get(url) };

const CORE = "http://hl7.org/fhir/StructureDefinition/";
const baseOf = (type: string): Element[] => {
  const base = snapshotOf(CORE + type, definitions);
  assert.ok("elements" in base);
  return base.elements;
};

/** A profile of Patient as the editor would hold it after `edit`. */
function patient(
  edit: (differential: Element[], generated: Generated) => Element[] = (d) => d,
): { profile: Profile; generated: Generated; differential: Element[] } {
  const base = baseOf("Patient");
  const start = withDifferential(newProfile("Patient"), base, [], definitions);
  const differential = edit(
    start.profile.differential?.element ?? [],
    start.generated,
  );
  const { profile, generated } = withDifferential(
    start.profile,
    base,
    differential,
    definitions,
  );
  return {
    profile,
    generated,
    differential: profile.differential?.element ?? [],
  };
}

const find = (generated: Generated, id: string): Element => {
  const element = generated.elements.find((other) => other.id === id);
  assert.ok(element, `${id} is in the snapshot`);
  return element;
};

describe("element ids", () => {
  test("their parts", () => {
    assert.deepEqual(lastSegment("Patient.identifier:mrn"), {
      name: "identifier",
      slice: "mrn",
    });
    assert.deepEqual(lastSegment("Patient.name"), { name: "name" });
    assert.equal(isSlice("Patient.identifier:mrn"), true);
    assert.equal(isSlice("Patient.identifier:mrn.system"), false);
    assert.equal(holderId("Patient.identifier:mrn"), "Patient.identifier");
    assert.equal(
      holderId("Patient.identifier:mrn.system"),
      "Patient.identifier:mrn",
    );
    assert.equal(holderId("Patient"), undefined);
  });

  test("are worked out for a differential written with paths alone", () => {
    const elements = withIds([
      { path: "Patient" },
      { path: "Patient.identifier" },
      { path: "Patient.identifier", sliceName: "mrn" },
      { path: "Patient.identifier.system" },
      { path: "Patient.name" },
    ]);
    assert.deepEqual(
      elements.map((element) => element.id),
      [
        "Patient",
        "Patient.identifier",
        "Patient.identifier:mrn",
        "Patient.identifier:mrn.system",
        "Patient.name",
      ],
    );
  });
});

describe("snapshot generation", () => {
  // The profiles HL7 publishes carry the snapshot its publisher made: generating
  // from each differential has to make the same elements, in the same order, with
  // the same cardinality, types, slicing, bindings and values.
  const ignored = (value: unknown): unknown => {
    if (typeof value === "string") return value.replace(/\|[0-9.]+$/, "");
    if (Array.isArray(value)) return value.map(ignored);
    if (value && typeof value === "object") {
      return Object.fromEntries(
        Object.entries(value)
          // The publisher read another build of the core package: its type and
          // binding extensions, and `ordered: false`, are not in this one.
          .filter(
            ([key, held]) =>
              key !== "extension" && !(key === "ordered" && held === false),
          )
          .map(([key, held]) => [key, ignored(held)]),
      );
    }
    return value;
  };
  const COMPARED = [
    "path",
    "sliceName",
    "min",
    "max",
    "type",
    "mustSupport",
    "slicing",
    "binding",
  ];

  /** The types, and the profiles they name, that an element says must be supported. */
  const supported = (element: Element): string[] =>
    (element.type ?? []).flatMap((type) => [
      ...(typeMustSupport(type) ? [type.code] : []),
      ...(["profile", "targetProfile"] as const).flatMap((list) =>
        (type[list] ?? [])
          .filter((canonical) => typeMustSupport(type, list, canonical))
          .map((canonical) => `${type.code}.${list}:${ignored(canonical)}`),
      ),
    ]);

  test("makes the snapshots US Core 7.0.0 publishes", () => {
    let compared = 0;
    for (const profile of usCore) {
      if (profile.derivation !== "constraint" || !profile.snapshot) continue;
      const base = snapshotOf(profile.baseDefinition as string, definitions);
      // One profile derives from a guide that is not in the repository.
      if ("missing" in base) continue;
      const generated = generateSnapshot(
        base.elements,
        withIds(profile.differential?.element ?? []),
        definitions,
      );
      assert.deepEqual(generated.missing, [], profile.id);
      assert.deepEqual(generated.problems, [], profile.id);
      assert.deepEqual(
        generated.elements.map((element) => element.id),
        profile.snapshot.element.map((element) => element.id),
        profile.id,
      );
      profile.snapshot.element.forEach((published, index) => {
        const made = generated.elements[index];
        assert.deepEqual(
          supported(made),
          supported(published),
          `${profile.id}: the types of ${published.id} that must be supported`,
        );
        for (const key of [
          ...COMPARED,
          ...Object.keys(published).filter((name) =>
            /^(fixed|pattern)[A-Z]/.test(name),
          ),
        ]) {
          assert.deepEqual(
            ignored(made[key]),
            ignored(published[key]),
            `${profile.id}: ${published.id}.${key}`,
          );
        }
      });
      compared++;
    }
    assert.ok(compared >= 60, `${compared} profiles compared`);
  });

  const US = "http://hl7.org/fhir/us/core/StructureDefinition/";
  /** The US Core profile `id`, and its snapshot as generated with `from`. */
  const made = (id: string, from = definitions) => {
    const profile = loaded.get(US + id) as Profile;
    const generated = generateSnapshot(
      baseOf(profile.type as string),
      withIds(profile.differential?.element ?? []),
      from,
    );
    const element = (list: readonly Element[] | undefined, at: string) =>
      list?.find((candidate) => candidate.id === at) as Element;
    return {
      generated,
      made: (at: string) => element(generated.elements, at),
      published: (at: string) => element(profile.snapshot?.element, at),
    };
  };
  const keys = (element: Element) =>
    (element.constraint as { key: string }[]).map((invariant) => invariant.key);

  test("a slice for an extension says what the extension's definition says of it", () => {
    const { generated, made: slice, published } = made("us-core-patient");
    const race = "Patient.extension:race";
    // HL7's publisher words the slice as the extension, not as `Patient.extension`.
    assert.equal(slice(race).definition, published(race).definition);
    assert.match(slice(race).definition as string, /^Concepts classifying/);
    assert.equal(slice(race).comment, undefined);
    assert.equal(slice(race).alias, undefined);
    // What the profile says of the slice itself still stands.
    assert.equal(slice(race).short, published(race).short);
    assert.equal(slice(race).max, "1");
    assert.equal(slice(race).mustSupport, published(race).mustSupport);
    // The invariants the extension brings come with it.
    assert.deepEqual(keys(slice(race)), keys(published(race)));
    assert.deepEqual(slice(race).condition, published(race).condition);
    // It is what the profile found, which the editor shows where it says nothing.
    assert.equal(
      generated.inherited.get(race)?.definition,
      published(race).definition,
    );
    assert.deepEqual(generated.wanted, []);
    assert.deepEqual(generated.missing, []);
  });

  test("without the extension's definition its slice is worded as the element it slices", () => {
    const race = US + "us-core-race";
    const { generated, made: slice } = made("us-core-patient", {
      get: (url) => (url === race ? undefined : definitions.get(url)),
    });
    assert.equal(
      slice("Patient.extension:race").definition,
      slice("Patient.extension").definition,
    );
    // The definition is asked for, and the snapshot does not wait for it.
    assert.deepEqual(generated.wanted, [race]);
    assert.deepEqual(generated.missing, []);
    assert.deepEqual(generated.problems, []);
  });

  test("a profile's examples stand beside the base's", () => {
    const { made: element, published } = made("us-core-location");
    const line = "Location.address.line";
    assert.equal((published(line).example as unknown[]).length, 2);
    assert.deepEqual(element(line).example, published(line).example);
  });

  test("a profile that says nothing has its base's elements", () => {
    const { generated } = patient();
    assert.deepEqual(
      generated.elements.map((element) => element.id),
      baseOf("Patient").map((element) => element.id),
    );
    assert.equal(generated.constrained.size, 1);
  });

  test("reads a profile saved without a snapshot through its base", () => {
    const { profile } = patient((differential, generated) =>
      constrain(differential, generated, find(generated, "Patient.name"), {
        min: 1,
      }),
    );
    const stored = {
      ...profile,
      url: "http://example.org/p",
      snapshot: undefined,
    };
    const snapshot = snapshotOf("http://example.org/p", {
      get: (url) => (url === stored.url ? stored : definitions.get(url)),
    });
    assert.ok("elements" in snapshot);
    assert.equal(
      snapshot.elements.find((element) => element.id === "Patient.name")?.min,
      1,
    );
  });

  test("says which definition it could not find", () => {
    assert.deepEqual(snapshotOf("http://example.org/none|1.0", definitions), {
      missing: "http://example.org/none",
    });
  });

  test("an element typed by a profile saved without a snapshot has what that profile makes of its children", () => {
    const url = "http://example.org/StructureDefinition/mrn";
    const mrn: Profile = {
      resourceType: "StructureDefinition",
      url,
      type: "Identifier",
      baseDefinition: `${CORE}Identifier`,
      derivation: "constraint",
      differential: {
        element: [
          { id: "Identifier.system", path: "Identifier.system", min: 1 },
        ],
      },
    };
    const differential: Element[] = [
      { id: "Patient", path: "Patient" },
      {
        id: "Patient.identifier",
        path: "Patient.identifier",
        type: [{ code: "Identifier", profile: [url] }],
      },
      {
        id: "Patient.identifier.system",
        path: "Patient.identifier.system",
        fixedUri: "http://example.org/mrn",
      },
    ];
    const generated = generateSnapshot(baseOf("Patient"), differential, {
      get: (other) => (other === url ? mrn : definitions.get(other)),
    });
    assert.deepEqual(generated.problems, []);
    assert.deepEqual(generated.missing, []);
    const system = find(generated, "Patient.identifier.system");
    assert.equal(system.min, 1);
    assert.equal(system.fixedUri, "http://example.org/mrn");

    // What that profile derives from is asked for when it is not loaded.
    const unloaded = generateSnapshot(baseOf("Patient"), differential, {
      get: (other) => {
        if (other === url) return mrn;
        return other === mrn.baseDefinition
          ? undefined
          : definitions.get(other);
      },
    });
    assert.deepEqual(unloaded.missing, [mrn.baseDefinition]);
  });

  test("a profile saved without a snapshot that types an element by itself is generated without itself", () => {
    const url = "http://example.org/StructureDefinition/nested";
    const nested: Profile = {
      resourceType: "StructureDefinition",
      url,
      type: "Extension",
      baseDefinition: `${CORE}Extension`,
      derivation: "constraint",
      differential: {
        element: [
          {
            id: "Extension.extension",
            path: "Extension.extension",
            type: [{ code: "Extension", profile: [url] }],
          },
          {
            id: "Extension.extension.url",
            path: "Extension.extension.url",
            min: 1,
          },
        ],
      },
    };
    const held = {
      get: (other: string) => (other === url ? nested : definitions.get(other)),
    };
    // Its own snapshot is not there to give the element children while it is made.
    const snapshot = snapshotOf(url, held);
    assert.ok("elements" in snapshot);
    const ids = (elements: Element[]) => elements.map((element) => element.id);
    assert.ok(!ids(snapshot.elements).includes("Extension.extension.url"));
    // Once made, it does.
    const holder = snapshot.elements.find(
      (element) => element.id === "Extension.extension",
    );
    assert.ok(holder);
    const children = childrenOf(snapshot.elements, holder, held);
    assert.ok("elements" in children);
    assert.ok(ids(children.elements).includes("Extension.extension.url"));
  });
});

describe("constraining", () => {
  test("states only what differs from the base", () => {
    const { differential, generated } = patient((d, g) =>
      constrain(d, g, find(g, "Patient.name"), { min: 1, max: "*" }),
    );
    assert.deepEqual(differential, [
      { id: "Patient", path: "Patient" },
      { id: "Patient.name", path: "Patient.name", min: 1 },
    ]);
    assert.equal(find(generated, "Patient.name").min, 1);
    assert.equal(generated.constrained.has("Patient.name"), true);
  });

  test("an element put back as it was is no longer stated", () => {
    const first = patient((d, g) =>
      constrain(d, g, find(g, "Patient.name"), { min: 1 }),
    );
    const back = constrain(
      first.differential,
      first.generated,
      find(first.generated, "Patient.name"),
      { min: 0 },
    );
    assert.deepEqual(back, [{ id: "Patient", path: "Patient" }]);
  });

  test("the differential is written in the order of the snapshot", () => {
    const { differential } = patient((d, g) => {
      const withGender = constrain(d, g, find(g, "Patient.gender"), { min: 1 });
      return constrain(withGender, g, find(g, "Patient.identifier"), {
        min: 1,
      });
    });
    assert.deepEqual(
      differential.map((element) => element.id),
      ["Patient", "Patient.identifier", "Patient.gender"],
    );
  });

  test("reaches an element the snapshot does not hold yet", () => {
    const start = patient();
    const children = childrenOf(
      start.generated.elements,
      find(start.generated, "Patient.name"),
      definitions,
    );
    assert.ok("elements" in children);
    const family = children.elements.find(
      (element) => element.id === "Patient.name.family",
    );
    assert.ok(family);
    const { generated } = patient((d, g) =>
      constrain(d, g, family, { min: 1, mustSupport: true }),
    );
    const made = find(generated, "Patient.name.family");
    assert.equal(made.min, 1);
    assert.equal(made.mustSupport, true);
    // Its siblings come with it: a snapshot holds all of a type's children or none.
    find(generated, "Patient.name.given");
  });

  test("narrows a choice to some of its types", () => {
    const { generated } = patient((d, g) =>
      constrain(d, g, find(g, "Patient.deceased[x]"), {
        type: [{ code: "boolean" }],
      }),
    );
    assert.equal(
      typeSummary(find(generated, "Patient.deceased[x]")),
      "boolean",
    );
  });

  test("a fixed value takes the place of a pattern", () => {
    const { generated } = patient((d, g) => {
      const gender = find(g, "Patient.gender");
      return constrain(
        constrain(d, g, gender, { patternCode: "female" }),
        g,
        gender,
        { patternCode: undefined, fixedCode: "female" },
      );
    });
    const gender = find(generated, "Patient.gender");
    assert.equal(valueKey(gender, "fixed"), "fixedCode");
    assert.equal(valueKey(gender, "pattern"), undefined);
  });

  test("reset takes back what is said of the element, not what is below it", () => {
    const start = patient();
    const children = childrenOf(
      start.generated.elements,
      find(start.generated, "Patient.name"),
      definitions,
    );
    assert.ok("elements" in children);
    const family = children.elements.find(
      (element) => element.id === "Patient.name.family",
    ) as Element;
    const edited = patient((d, g) =>
      constrain(
        constrain(d, g, find(g, "Patient.name"), { min: 1 }),
        g,
        family,
        {
          min: 1,
        },
      ),
    );
    assert.deepEqual(
      resetElement(edited.differential, edited.generated, "Patient.name").map(
        (element) => element.id,
      ),
      ["Patient", "Patient.name.family"],
    );
    assert.deepEqual(
      removeConstraints(
        edited.differential,
        edited.generated,
        "Patient.name",
      ).map((element) => element.id),
      ["Patient"],
    );
  });
});

describe("binding", () => {
  const VALUE_SET = "http://example.org/fhir/ValueSet/my-marital-status";
  const bind = (...changes: Parameters<typeof withBinding>[2][]) =>
    patient((d, g) => {
      const element = find(g, "Patient.maritalStatus");
      let differential = d;
      for (const change of changes) {
        const stated = differential.find((one) => one.id === element.id);
        differential = constrain(differential, g, element, {
          binding: withBinding(stated?.binding, element.binding, change),
        });
      }
      return differential;
    });
  const stated = (differential: Element[]) =>
    differential.find((one) => one.id === "Patient.maritalStatus")?.binding;

  test("what the base says of its value set is not made the profile's", () => {
    const base = find(patient().generated, "Patient.maritalStatus").binding;
    assert.ok(base?.description && base.extension);

    const { differential, generated } = bind({ valueSet: VALUE_SET });
    assert.deepEqual(stated(differential), {
      strength: "extensible",
      valueSet: VALUE_SET,
    });
    assert.deepEqual(find(generated, "Patient.maritalStatus").binding, {
      strength: "extensible",
      valueSet: VALUE_SET,
    });
  });

  test("a stronger binding to the base's value set states the strength alone", () => {
    const { differential, generated } = bind({ strength: "required" });
    assert.deepEqual(stated(differential), { strength: "required" });
    assert.deepEqual(find(generated, "Patient.maritalStatus").binding, {
      strength: "required",
      valueSet: "http://hl7.org/fhir/ValueSet/marital-status",
    });
  });

  test("what the profile says already is kept, and its own words", () => {
    const { differential } = bind(
      { valueSet: VALUE_SET },
      { description: "How the registry records it." },
      { strength: "required" },
    );
    assert.deepEqual(stated(differential), {
      strength: "required",
      valueSet: VALUE_SET,
      description: "How the registry records it.",
    });
  });

  test("saying what the base says is saying nothing", () => {
    const { differential } = bind(
      { strength: "required" },
      { strength: "extensible" },
    );
    assert.equal(stated(differential), undefined);
    assert.equal(
      differential.some((one) => one.id === "Patient.maritalStatus"),
      false,
    );
  });

  test("an element the base does not bind is bound as required", () => {
    assert.deepEqual(
      withBinding(undefined, undefined, { valueSet: VALUE_SET }),
      {
        strength: "required",
        valueSet: VALUE_SET,
      },
    );
  });
});

describe("slicing", () => {
  const sliced = () =>
    patient((d, g) => {
      const identifier = find(g, "Patient.identifier");
      const withSlicing = constrain(d, g, identifier, {
        slicing: {
          discriminator: [{ type: "value", path: "system" }],
          rules: "open",
        },
      });
      return addSlice(withSlicing, identifier, "mrn", { min: 1, max: "1" });
    });

  test("a slice starts as the element it slices, and may be absent", () => {
    const { generated } = sliced();
    const slice = find(generated, "Patient.identifier:mrn");
    assert.equal(slice.sliceName, "mrn");
    assert.equal(cardinality(slice), "1..1");
    assert.equal(slice.slicing, undefined);
    assert.equal(generated.added.has("Patient.identifier:mrn"), true);
    assert.equal(generated.inherited.get("Patient.identifier:mrn")?.min, 0);
    // It follows the element it slices.
    const ids = generated.elements.map((element) => element.id);
    assert.equal(
      ids.indexOf("Patient.identifier:mrn"),
      ids.indexOf("Patient.identifier") + 1,
    );
  });

  test("the children of a slice are constrained on their own", () => {
    const start = sliced();
    const slice = find(start.generated, "Patient.identifier:mrn");
    const children = childrenOf(start.generated.elements, slice, definitions);
    assert.ok("elements" in children);
    const system = children.elements.find(
      (element) => element.id === "Patient.identifier:mrn.system",
    );
    assert.ok(system);
    const edited = withDifferential(
      start.profile,
      baseOf("Patient"),
      constrain(start.differential, start.generated, system, {
        min: 1,
        fixedUri: "http://hospital.example.org/mrn",
      }),
      definitions,
    );
    assert.equal(
      find(edited.generated, "Patient.identifier:mrn.system").fixedUri,
      "http://hospital.example.org/mrn",
    );
    assert.deepEqual(
      edited.profile.differential?.element.map((element) => element.id),
      [
        "Patient",
        "Patient.identifier",
        "Patient.identifier:mrn",
        "Patient.identifier:mrn.system",
      ],
    );
  });

  test("renaming a slice renames what is said below it", () => {
    const start = sliced();
    const differential = [
      ...start.differential,
      {
        id: "Patient.identifier:mrn.system",
        path: "Patient.identifier.system",
        min: 1,
      },
    ];
    assert.deepEqual(
      renameSlice(differential, "Patient.identifier:mrn", "medicalRecord").map(
        (element) => [element.id, element.sliceName],
      ),
      [
        ["Patient", undefined],
        ["Patient.identifier", undefined],
        ["Patient.identifier:medicalRecord", "medicalRecord"],
        ["Patient.identifier:medicalRecord.system", undefined],
      ],
    );
  });

  test("renaming a slice of a slice keeps it in the slice it is of", () => {
    const element = (id: string, sliceName?: string): Element => ({
      id,
      path: id.replace(/:[^.]+/g, ""),
      ...(sliceName ? { sliceName } : {}),
    });
    const differential = [
      element("Patient"),
      element("Patient.identifier"),
      element("Patient.identifier:mrn", "mrn"),
      element("Patient.identifier:mrn/local", "mrn/local"),
      element("Patient.identifier:mrn/local.system"),
      element("Patient.identifier:mrn/local/ward", "mrn/local/ward"),
      element("Patient.identifier:mrn/other", "mrn/other"),
    ];
    assert.equal(ownSliceName("Patient.identifier:mrn"), "mrn");
    assert.equal(ownSliceName("Patient.identifier:mrn/local"), "local");
    assert.equal(
      ownSliceName("Patient.identifier:mrn/local.system"),
      undefined,
    );
    const named = (renamed: Element[]) =>
      renamed.slice(2).map((one) => [one.id, one.sliceName]);

    assert.deepEqual(
      named(renameSlice(differential, "Patient.identifier:mrn/local", "site")),
      [
        ["Patient.identifier:mrn", "mrn"],
        ["Patient.identifier:mrn/site", "mrn/site"],
        ["Patient.identifier:mrn/site.system", undefined],
        ["Patient.identifier:mrn/site/ward", "mrn/site/ward"],
        ["Patient.identifier:mrn/other", "mrn/other"],
      ],
    );
    // The slices of a renamed slice are named after it.
    assert.deepEqual(
      named(renameSlice(differential, "Patient.identifier:mrn", "record")),
      [
        ["Patient.identifier:record", "record"],
        ["Patient.identifier:record/local", "record/local"],
        ["Patient.identifier:record/local.system", undefined],
        ["Patient.identifier:record/local/ward", "record/local/ward"],
        ["Patient.identifier:record/other", "record/other"],
      ],
    );
  });

  test("removing a slice leaves the slicing; removing the slicing takes its slices", () => {
    const start = sliced();
    assert.deepEqual(
      removeConstraints(
        start.differential,
        start.generated,
        "Patient.identifier:mrn",
      ).map((element) => element.id),
      ["Patient", "Patient.identifier"],
    );
    assert.deepEqual(
      removeSlicing(
        start.differential,
        start.generated,
        find(start.generated, "Patient.identifier"),
      ),
      [{ id: "Patient", path: "Patient" }],
    );
  });

  test("an extension is a slice by its URL", () => {
    const url = "http://hl7.org/fhir/StructureDefinition/patient-birthPlace";
    const { generated } = patient((d, g) =>
      addSlice(d, find(g, "Patient.extension"), "birthPlace", {
        max: "1",
        type: [{ code: "Extension", profile: [url] }],
      }),
    );
    assert.deepEqual(find(generated, "Patient.extension").slicing, {
      discriminator: [{ type: "value", path: "url" }],
      ordered: false,
      rules: "open",
    });
    assert.equal(
      typeSummary(find(generated, "Patient.extension:birthPlace")),
      "Extension(patient-birthPlace)",
    );
  });

  test("a slice of a choice is one of its types", () => {
    const { generated } = patient((d, g) =>
      addSlice(d, find(g, "Patient.deceased[x]"), "deceasedDateTime", {
        type: [{ code: "dateTime" }],
      }),
    );
    assert.equal(
      find(generated, "Patient.deceased[x]").slicing?.discriminator?.[0].type,
      "type",
    );
    assert.equal(
      typeSummary(find(generated, "Patient.deceased[x]:deceasedDateTime")),
      "dateTime",
    );
  });
});

describe("rows", () => {
  test("a closed tree shows the root", () => {
    const { generated } = patient();
    const { rows } = buildRows(generated, definitions, { expanded: new Set() });
    assert.deepEqual(
      rows.map((row) => row.id),
      ["Patient"],
    );
    assert.equal(rows[0].expandable, true);
  });

  test("an open element shows the children its type defines", () => {
    const { generated } = patient();
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(["Patient", "Patient.name"]),
    });
    const family = rows.find((row) => row.id === "Patient.name.family");
    assert.ok(family);
    assert.equal(family.virtual, true);
    assert.equal(family.depth, 2);
    assert.equal(family.constrained, false);
  });

  test("a sliced element shows what holds for all slices, then each slice", () => {
    const { generated } = patient((d, g) => {
      const identifier = find(g, "Patient.identifier");
      return addSlice(
        constrain(d, g, identifier, {
          slicing: {
            discriminator: [{ type: "value", path: "system" }],
            rules: "open",
          },
        }),
        identifier,
        "mrn",
      );
    });
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(["Patient", "Patient.identifier"]),
    });
    const at = rows.findIndex((row) => row.id === "Patient.identifier");
    assert.deepEqual(
      rows.slice(at, at + 3).map((row) => [row.key, row.kind, row.depth]),
      [
        ["Patient.identifier", "element", 1],
        ["Patient.identifier#common", "common", 2],
        ["Patient.identifier:mrn", "slice", 2],
      ],
    );
    assert.equal(rows[at + 2].removable, true);
    assert.equal(
      rows.find((row) => row.id === "Patient")?.constrainedBelow,
      true,
    );
  });

  test("showing only what is constrained opens the way to it", () => {
    const { generated } = patient((d, g) =>
      constrain(d, g, find(g, "Patient.gender"), { min: 1 }),
    );
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(),
      show: "constrained",
    });
    assert.deepEqual(
      rows.map((row) => row.id),
      ["Patient", "Patient.gender"],
    );
  });

  test("finds elements by name", () => {
    const { generated } = patient();
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(),
      query: "birth",
    });
    assert.deepEqual(
      rows.map((row) => row.id),
      ["Patient", "Patient.birthDate", "Patient.multipleBirth[x]"],
    );
  });
});

describe("problems", () => {
  const messages = (profile: Profile, generated: Generated) =>
    lintProfile(profile, generated).map(
      (problem) => `${problem.element}: ${problem.message}`,
    );

  test("a new profile has none", () => {
    const { profile, generated } = patient();
    assert.deepEqual(lintProfile(profile, generated), []);
  });

  test("a profile narrows its base and never widens it", () => {
    const { profile, generated } = patient((d) => [
      ...d,
      { id: "Patient.gender", path: "Patient.gender", max: "*" },
      {
        id: "Patient.maritalStatus",
        path: "Patient.maritalStatus",
        binding: { strength: "example", valueSet: "http://example.org/vs" },
      },
      {
        id: "Patient.active",
        path: "Patient.active",
        type: [{ code: "string" }],
      },
      { id: "Patient.name", path: "Patient.name", min: 2, max: "1" },
    ]);
    assert.deepEqual(messages(profile, generated), [
      "Patient.active: string is not a type the base allows here.",
      "Patient.name: The minimum (2) is above the maximum (1).",
      "Patient.gender: The maximum cannot go above the base's (1).",
      "Patient.maritalStatus: The binding cannot be weaker than the base's (extensible).",
    ]);
  });

  test("an element that holds any resource may be narrowed to one", () => {
    const resources = new Set(["Patient", "Organization"]);
    const contained = (code: string) =>
      patient((d) => [
        ...d,
        {
          id: "Patient.contained",
          path: "Patient.contained",
          type: [{ code }],
        },
      ]);
    const said = ({ profile, generated }: ReturnType<typeof contained>) =>
      lintProfile(profile, generated, resources).map(
        (problem) => `${problem.element}: ${problem.message}`,
      );
    assert.deepEqual(said(contained("Organization")), []);
    assert.deepEqual(said(contained("DomainResource")), []);
    assert.deepEqual(said(contained("HumanName")), [
      "Patient.contained: HumanName is not a type the base allows here.",
    ]);
    // Nothing is said against a type until the resource types are known.
    const unknown = contained("HumanName");
    assert.deepEqual(lintProfile(unknown.profile, unknown.generated), []);
    // Another type is narrowed to itself alone.
    const active = patient((d) => [
      ...d,
      {
        id: "Patient.active",
        path: "Patient.active",
        type: [{ code: "Patient" }],
      },
    ]);
    assert.deepEqual(said(active), [
      "Patient.active: Patient is not a type the base allows here.",
    ]);
  });

  test("slices need a way to be told apart, and room", () => {
    const { profile, generated } = patient((d, g) => {
      const telecom = find(g, "Patient.telecom");
      const constrained = constrain(d, g, telecom, { max: "1" });
      return addSlice(
        addSlice(constrained, telecom, "phone", { min: 1 }),
        telecom,
        "email",
        { min: 1 },
      );
    });
    assert.deepEqual(messages(profile, generated), [
      "Patient.telecom: It has slices but does not say how they are told apart.",
      "Patient.telecom: Its slices need 2 values between them, more than its maximum (1).",
    ]);
  });

  test("what a profile needs to be found", () => {
    const { generated } = patient();
    assert.deepEqual(
      lintProfile({ resourceType: "StructureDefinition" }, generated).map(
        (problem) => problem.message,
      ),
      [
        "The profile has no canonical URL.",
        "The profile has no name.",
        "The profile does not say what it is a profile of.",
      ],
    );
  });

  test("a differential about an element the base does not have", () => {
    const { generated } = patient((d) => [
      ...d,
      { id: "Patient.nickname", path: "Patient.nickname", min: 1 },
    ]);
    assert.equal(generated.problems.length, 1);
    assert.equal(generated.problems[0].element, "Patient.nickname");
  });
});

const SUPPORT =
  "http://hl7.org/fhir/StructureDefinition/elementdefinition-type-must-support";
const required = { extension: [{ url: SUPPORT, valueBoolean: true }] };

describe("the types of an element", () => {
  const US = "http://hl7.org/fhir/us/core/StructureDefinition/";

  test("the resource a profile narrows any resource to is the type it keeps", () => {
    const any: ElementType = { code: "Resource" };
    const composition: ElementType = {
      code: "Composition",
      profile: [
        "http://hl7.org/fhir/uv/ips/StructureDefinition/Composition-uv-ips",
      ],
    };
    assert.equal(keptType(any, [any], [composition]), composition);
    assert.equal(keptType(any, [any], [any]), any);
    // Of a choice, only what the base does not name is the narrowed resource.
    const text: ElementType = { code: "string" };
    assert.equal(keptType(any, [text, any], [text]), undefined);
    assert.equal(keptType(any, [text, any], [text, composition]), composition);
    assert.equal(keptType(text, [text, any], [composition]), undefined);
  });
  const reference: ElementType = {
    code: "Reference",
    targetProfile: [`${US}us-core-patient`, `${CORE}Group`, `${CORE}Device`],
    _targetProfile: [required, null, null],
  };

  test("what is said of a target moves with it", () => {
    const next = withCanonicals(reference, "targetProfile", [
      `${CORE}Device`,
      `${US}us-core-patient`,
    ]);
    assert.deepEqual(next.targetProfile, [
      `${CORE}Device`,
      `${US}us-core-patient`,
    ]);
    assert.deepEqual(next._targetProfile, [null, required]);
    assert.equal(
      typeMustSupport(next, "targetProfile", `${US}us-core-patient`),
      true,
    );
    assert.equal(
      typeMustSupport(next, "targetProfile", `${CORE}Device`),
      false,
    );
  });

  test("nothing is kept beside targets of which nothing is said", () => {
    const next = withCanonicals(reference, "targetProfile", [`${CORE}Group`]);
    assert.deepEqual(next, {
      code: "Reference",
      targetProfile: [`${CORE}Group`],
    });
    assert.deepEqual(withCanonicals(reference, "targetProfile", []), {
      code: "Reference",
    });
  });

  test("support is required of a target, and of a type", () => {
    const one = withTypeMustSupport(
      reference,
      true,
      "targetProfile",
      `${CORE}Group`,
    );
    assert.deepEqual(one._targetProfile, [required, required, null]);
    const none = withTypeMustSupport(
      withTypeMustSupport(one, false, "targetProfile", `${CORE}Group`),
      false,
      "targetProfile",
      `${US}us-core-patient`,
    );
    assert.equal("_targetProfile" in none, false);

    const quantity = withTypeMustSupport({ code: "Quantity" }, true);
    assert.deepEqual(quantity, { ...required, code: "Quantity" });
    assert.equal(typeMustSupport(quantity), true);
    assert.deepEqual(withTypeMustSupport(quantity, false), {
      code: "Quantity",
    });
  });

  test("what else is said of a type or a target stays", () => {
    const other = { url: "http://example.org/other", valueString: "kept" };
    const type: ElementType = {
      code: "Reference",
      extension: [other, required.extension[0]],
      targetProfile: [`${CORE}Group`],
      _targetProfile: [{ id: "g", extension: [required.extension[0]] }],
    };
    assert.deepEqual(withTypeMustSupport(type, false).extension, [other]);
    assert.deepEqual(
      withTypeMustSupport(type, false, "targetProfile", `${CORE}Group`)
        ._targetProfile,
      [{ id: "g" }],
    );
  });

  test("reads what US Core says of its types", () => {
    const pulse = usCore.find(
      (profile) => profile.id === "us-core-pulse-oximetry",
    );
    const effective = pulse?.snapshot?.element.find(
      (element) => element.id === "Observation.effective[x]",
    );
    assert.ok(effective?.type);
    assert.deepEqual(
      effective.type.map((type) => [type.code, typeMustSupport(type)]),
      [
        ["dateTime", true],
        ["Period", false],
      ],
    );
  });
});

describe("what tells a slice apart", () => {
  const observation = (
    edit: (differential: Element[], generated: Generated) => Element[],
  ) => {
    const base = baseOf("Observation");
    const start = withDifferential(
      newProfile("Observation"),
      base,
      [],
      definitions,
    );
    return withDifferential(
      start.profile,
      base,
      edit(start.profile.differential?.element ?? [], start.generated),
      definitions,
    );
  };
  const sliced = observation((d, g) => {
    const component = find(g, "Observation.component");
    return addSlice(
      constrain(d, g, component, {
        slicing: {
          discriminator: [{ type: "pattern", path: "code" }],
          rules: "open",
        },
      }),
      component,
      "systolic",
      { min: 1, max: "1" },
    );
  });
  const systolic = { coding: [{ system: "http://loinc.org", code: "8480-6" }] };

  test("a slice is told apart as the element it slices says", () => {
    assert.deepEqual(
      discriminatorsOf(sliced.generated, "Observation.component:systolic"),
      [{ type: "pattern", path: "code" }],
    );
    assert.deepEqual(
      discriminatorsOf(sliced.generated, "Observation.component"),
      [],
    );
  });

  test("the element a discriminator leads to is there before anything is said of it", () => {
    const slice = find(sliced.generated, "Observation.component:systolic");
    const found = elementAt(sliced.generated, definitions, slice, "code");
    assert.ok("element" in found);
    assert.equal(found.element.id, "Observation.component:systolic.code");
    assert.equal(found.element.path, "Observation.component.code");
    assert.equal(heldValue(found.element), undefined);

    // Saying what it is makes it an element of the snapshot.
    const { generated, profile } = withDifferential(
      sliced.profile,
      baseOf("Observation"),
      constrain(
        sliced.profile.differential?.element ?? [],
        sliced.generated,
        found.element,
        { patternCodeableConcept: systolic },
      ),
      definitions,
    );
    assert.deepEqual(
      profile.differential?.element.map((element) => element.id),
      [
        "Observation",
        "Observation.component",
        "Observation.component:systolic",
        "Observation.component:systolic.code",
      ],
    );
    const again = elementAt(
      generated,
      definitions,
      find(generated, "Observation.component:systolic"),
      "code",
    );
    assert.ok("element" in again);
    assert.deepEqual(heldValue(again.element), {
      kind: "pattern",
      key: "patternCodeableConcept",
      value: systolic,
    });
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(["Observation", "Observation.component"]),
    });
    assert.deepEqual(
      rows.find((row) => row.id === "Observation.component:systolic")?.matches,
      ["code ~ loinc.org#8480-6"],
    );
  });

  test("a path of several steps, and the value itself", () => {
    const slice = find(sliced.generated, "Observation.component:systolic");
    const deep = elementAt(
      sliced.generated,
      definitions,
      slice,
      "code.coding.system",
    );
    assert.ok("element" in deep);
    assert.equal(
      deep.element.id,
      "Observation.component:systolic.code.coding.system",
    );
    const itself = elementAt(sliced.generated, definitions, slice, "$this");
    assert.ok("element" in itself);
    assert.equal(itself.element, slice);
  });

  test("a path that is more than names leads to nothing to show", () => {
    const slice = find(sliced.generated, "Observation.component:systolic");
    assert.ok(
      "reason" in
        elementAt(sliced.generated, definitions, slice, "value.resolve()"),
    );
    assert.ok(
      "reason" in elementAt(sliced.generated, definitions, slice, "nothing"),
    );
  });

  test("reads what tells US Core's slices apart", () => {
    const pressure = usCore.find(
      (profile) => profile.id === "us-core-blood-pressure",
    );
    assert.ok(pressure);
    // The profile is of US Core's vital signs: its base's elements come first.
    const base = snapshotOf(pressure.baseDefinition as string, definitions);
    assert.ok("elements" in base);
    const generated = generateSnapshot(
      base.elements,
      pressure.differential?.element ?? [],
      definitions,
    );
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(["Observation", "Observation.component"]),
    });
    assert.deepEqual(
      rows
        .filter((row) => row.kind === "slice" && row.id.includes("component"))
        .map((row) => [row.id, row.matches]),
      [
        ["Observation.component:systolic", ["code ~ loinc.org#8480-6"]],
        ["Observation.component:diastolic", ["code ~ loinc.org#8462-4"]],
      ],
    );
  });

  test("a value in a few characters", () => {
    assert.equal(valueSummary("official"), "official");
    assert.equal(valueSummary(true), "true");
    assert.equal(
      valueSummary({ system: "http://unitsofmeasure.org", code: "mm[Hg]" }),
      "unitsofmeasure.org#mm[Hg]",
    );
    assert.equal(
      valueSummary({ coding: [{ code: "vital-signs" }] }),
      "vital-signs",
    );
    assert.equal(valueSummary({ system: "urn:oid:1.2" }), "urn:oid:1.2");
  });
});

describe("what a profile is of", () => {
  test("only a profile of a resource type is one test data can be of", () => {
    const resources = new Set(["Patient", "Observation"]);
    const of = (type: string, kind: string) =>
      ({ ...newProfile(type), kind }) as Profile;
    assert.equal(isOfResource(of("Patient", "resource"), resources), true);
    assert.equal(
      isOfResource(of("Extension", "complex-type"), resources),
      false,
    );
    assert.equal(
      isOfResource(of("HumanName", "complex-type"), resources),
      false,
    );
    // The names of the resource types say it, whatever the profile says it is.
    assert.equal(isOfResource(of("Extension", "resource"), resources), false);
    assert.equal(
      isOfResource(of("Observation", "complex-type"), resources),
      true,
    );
    // Until they are known, the profile's own word is taken.
    const unknown = new Set<string>();
    assert.equal(isOfResource(of("Patient", "resource"), unknown), true);
    assert.equal(isOfResource(of("Extension", "complex-type"), unknown), false);
  });

  test("another base of the same type keeps what is said and not the snapshot", () => {
    const { profile } = patient((d, g) =>
      constrain(d, g, find(g, "Patient.gender"), { min: 1 }),
    );
    const written = {
      ...profile,
      snapshot: { element: baseOf("Patient") },
    } as Profile;
    const US =
      "http://hl7.org/fhir/us/core/StructureDefinition/us-core-patient";
    const next = withBase(written, US);
    assert.equal(next.baseDefinition, US);
    assert.equal("snapshot" in next, false);
    assert.equal(next.type, "Patient");
    assert.deepEqual(next.differential, written.differential);
    // The profile it was made from is as it was.
    assert.ok(written.snapshot);
  });

  const resources = new Set(["Patient", "Observation"]);

  test("the kind of a type", () => {
    assert.equal(kindOf("Patient", resources), "resource");
    assert.equal(kindOf("Extension", resources), "complex-type");
    assert.equal(kindOf("string", resources), "primitive-type");
    assert.equal(kindOf("Patient", new Set()), undefined);
  });

  test("a profile of another type starts over, under the names it was given", () => {
    const { profile } = patient((d, g) =>
      constrain(d, g, find(g, "Patient.name"), { min: 1 }),
    );
    const next = retyped(
      profile,
      "Observation",
      `${CORE}Observation`,
      "resource",
    );
    assert.equal(next.type, "Observation");
    assert.equal(next.name, "MyObservation");
    assert.equal(next.title, "My Observation");
    assert.equal(
      next.url,
      "http://example.org/fhir/StructureDefinition/my-observation",
    );
    assert.deepEqual(next.differential, {
      element: [{ id: "Observation", path: "Observation" }],
    });
    assert.equal("snapshot" in next, false);
    assert.equal("context" in next, false);

    const named = retyped(
      { ...profile, name: "Mine", url: "http://example.org/mine" },
      "Observation",
      `${CORE}Observation`,
    );
    assert.equal(named.name, "Mine");
    assert.equal(named.url, "http://example.org/mine");
    assert.equal(named.kind, "resource");
  });

  test("an extension says where it is used and what its url is", () => {
    const { profile } = patient();
    const extension = retyped(
      {
        ...profile,
        url: "http://example.org/fhir/StructureDefinition/eye-colour",
      },
      "Extension",
      `${CORE}Extension`,
      "complex-type",
    );
    assert.equal(extension.kind, "complex-type");
    assert.deepEqual(extension.context, [
      { type: "element", expression: "Element" },
    ]);
    assert.deepEqual(extension.differential?.element, [
      { id: "Extension", path: "Extension" },
      {
        id: "Extension.url",
        path: "Extension.url",
        fixedUri: "http://example.org/fhir/StructureDefinition/eye-colour",
      },
    ]);
    const generated = generateSnapshot(
      baseOf("Extension"),
      extension.differential?.element ?? [],
      definitions,
    );
    assert.deepEqual(lintProfile(extension, generated), []);

    // Its url follows the canonical, unless its author fixed it to another.
    const moved = withUrl(extension, "http://example.org/moved");
    assert.equal(
      moved.differential?.element[1].fixedUri,
      "http://example.org/moved",
    );
    const own = {
      ...extension,
      differential: {
        element: [
          extension.differential?.element[0] as Element,
          { id: "Extension.url", path: "Extension.url", fixedUri: "urn:own" },
        ],
      },
    };
    assert.equal(
      withUrl(own, "http://example.org/moved").differential?.element[1]
        .fixedUri,
      "urn:own",
    );
    assert.deepEqual(
      lintProfile(own, generated).map((problem) => problem.element),
      ["Extension.url"],
    );
    assert.equal(
      lintProfile({ ...extension, context: [] }, generated).length,
      1,
    );
  });

  test("an id and an extension's url are of the FHIR type theirs stands for", () => {
    const url = baseOf("Extension").find(
      (element) => element.id === "Extension.url",
    );
    assert.ok(url?.type);
    assert.equal(url.type[0].code, "http://hl7.org/fhirpath/System.String");
    assert.equal(typeName(url.type[0]), "uri");
    assert.equal(typeSummary(url), "uri");
    assert.equal(
      typeName({ code: "http://hl7.org/fhirpath/System.String" }),
      "string",
    );
    assert.equal(typeName({ code: "Quantity" }), "Quantity");
  });

  test("the url of a profile of anything else is only its url", () => {
    const { profile } = patient();
    const moved = withUrl(profile, "http://example.org/moved");
    assert.equal(moved.url, "http://example.org/moved");
    assert.equal(moved.differential, profile.differential);
    assert.equal("url" in withUrl(profile, ""), false);
  });

  test("US Core's extensions are as the editor asks an extension to be", () => {
    let checked = 0;
    for (const profile of usCore) {
      if (profile.type !== "Extension") continue;
      const generated = generateSnapshot(
        baseOf("Extension"),
        profile.differential?.element ?? [],
        definitions,
      );
      assert.deepEqual(
        lintProfile(profile, generated).filter(
          (problem) => problem.severity === "error",
        ),
        [],
        profile.id,
      );
      checked++;
    }
    assert.ok(checked >= 10, `${checked} extensions checked`);
  });
});

describe("profiles of profiles", () => {
  const US = "http://hl7.org/fhir/us/core/StructureDefinition/";
  /** A profile of the US Core profile `id` as the editor holds it after `edit`. */
  const derived = (
    id: string,
    edit: (differential: Element[], generated: Generated) => Element[] = (d) =>
      d,
  ) => {
    const base = snapshotOf(US + id, definitions);
    assert.ok("elements" in base);
    const type = base.elements[0].path;
    const start = withDifferential(
      { ...newProfile(type), baseDefinition: US + id },
      base.elements,
      [],
      definitions,
    );
    return withDifferential(
      start.profile,
      base.elements,
      edit(start.profile.differential?.element ?? [], start.generated),
      definitions,
    );
  };
  const published = (id: string) => {
    const profile = usCore.find((one) => one.id === id);
    assert.ok(profile);
    const base = snapshotOf(profile.baseDefinition as string, definitions);
    assert.ok("elements" in base);
    return {
      profile,
      generated: generateSnapshot(
        base.elements,
        withIds(profile.differential?.element ?? []),
        definitions,
      ),
    };
  };

  test("a choice that is one type by a slice it requires has its children under the slice", () => {
    const { generated } = published("us-core-observation-pregnancystatus");
    assert.equal(generated.settled.has("Observation.value[x]"), true);
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set([
        "Observation",
        "Observation.value[x]",
        "Observation.value[x]:valueCodeableConcept",
      ]),
    });
    const keys = rows.map((row) => row.key);
    // Nothing is offered that generating the snapshot would then refuse.
    assert.equal(keys.includes("Observation.value[x]#common"), false);
    assert.ok(
      keys.includes("Observation.value[x]:valueCodeableConcept.coding"),
    );
    const coding = rows.find(
      (row) => row.id === "Observation.value[x]:valueCodeableConcept.coding",
    );
    assert.ok(coding);
    assert.equal(
      generateSnapshot(baseOf("Observation"), [], definitions).settled.size,
      0,
    );
  });

  test("a choice the profile narrows itself has its children under it", () => {
    const { generated, profile } = derived("us-core-vital-signs", (d, g) =>
      constrain(d, g, find(g, "Observation.value[x]"), {
        type: [{ code: "Quantity" }],
      }),
    );
    assert.equal(generated.settled.size, 0);
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set(["Observation", "Observation.value[x]"]),
    });
    const code = rows.find((row) => row.id === "Observation.value[x].code");
    assert.ok(code);
    const fixed = withDifferential(
      profile,
      generated.elements,
      [],
      definitions,
    );
    assert.equal(fixed.generated.problems.length, 0);
  });

  test("the slices a type comes with are not the profile's to rename or remove", () => {
    const { generated, differential } = patient((d, g) => {
      const withRace = addSlice(d, find(g, "Patient.extension"), "race", {
        type: [{ code: "Extension", profile: [`${US}us-core-race`] }],
      });
      return [
        ...withRace,
        {
          id: "Patient.extension:race.extension:ombCategory",
          path: "Patient.extension.extension",
          sliceName: "ombCategory",
          mustSupport: true,
        },
      ];
    });
    assert.deepEqual(generated.problems, []);
    assert.deepEqual([...generated.added], ["Patient.extension:race"]);
    const { rows } = buildRows(generated, definitions, {
      expanded: new Set([
        "Patient",
        "Patient.extension",
        "Patient.extension:race",
        "Patient.extension:race.extension",
      ]),
    });
    const removable = rows.filter((row) => row.removable).map((row) => row.id);
    assert.deepEqual(removable, ["Patient.extension:race"]);
    // Taking back what is said of one takes it out of the differential.
    const category = find(
      generated,
      "Patient.extension:race.extension:ombCategory",
    );
    const without = constrain(differential, generated, category, {
      mustSupport: undefined,
    });
    assert.equal(
      without.some((element) => element.sliceName === "ombCategory"),
      false,
    );
  });

  test("a slice the base defines keeps its minimum; one the profile adds may be absent", () => {
    const loosened = derived("us-core-blood-pressure", (d, g) =>
      constrain(d, g, find(g, "Observation.component:systolic"), { min: 0 }),
    );
    assert.deepEqual(
      lintProfile(loosened.profile, loosened.generated).map(
        (problem) => `${problem.element}: ${problem.message}`,
      ),
      [
        "Observation.component:systolic: The minimum cannot go below the base's (1).",
      ],
    );
    // Vital signs require a category; a slice added to it need not be there.
    const added = derived("us-core-vital-signs", (d, g) =>
      addSlice(d, find(g, "Observation.category"), "extra", {}),
    );
    assert.equal(find(added.generated, "Observation.category").min, 1);
    assert.equal(find(added.generated, "Observation.category:extra").min, 0);
    assert.deepEqual(lintProfile(added.profile, added.generated), []);
  });

  test("a stored snapshot that leaves out what the differential says is stale", () => {
    let checked = 0;
    for (const profile of usCore) {
      const base = snapshotOf(profile.baseDefinition as string, definitions);
      if (!("elements" in base)) continue;
      const generated = generateSnapshot(
        base.elements,
        withIds(profile.differential?.element ?? []),
        definitions,
      );
      assert.equal(snapshotIsStale(profile, generated), false, profile.id);
      checked++;
    }
    assert.ok(checked >= 60, `${checked} profiles checked`);

    // The differential changed as JSON: the snapshot was not.
    const { profile } = published("us-core-patient");
    const edited = {
      ...profile,
      differential: {
        element: [
          ...(profile.differential?.element ?? []),
          {
            id: "Patient.maritalStatus",
            path: "Patient.maritalStatus",
            min: 1,
          },
        ],
      },
    };
    const generated = generateSnapshot(
      baseOf("Patient"),
      withIds(edited.differential.element),
      definitions,
    );
    assert.equal(snapshotIsStale(edited, generated), true);
    assert.equal(
      snapshotIsStale(
        { ...edited, snapshot: { element: generated.elements } },
        generated,
      ),
      false,
    );
  });

  test("an element whose definition the project lacks says so, and does not wait", () => {
    const missing = "http://example.org/fhir/StructureDefinition/not-installed";
    const { generated } = patient((d, g) =>
      addSlice(d, find(g, "Patient.extension"), "mine", {
        type: [{ code: "Extension", profile: [missing] }],
      }),
    );
    const expanded = new Set([
      "Patient",
      "Patient.extension",
      "Patient.extension:mine",
    ]);
    const waiting = buildRows(generated, definitions, { expanded });
    assert.deepEqual(waiting.missing, [missing]);
    assert.equal(
      waiting.rows.find((row) => row.id === "Patient.extension:mine")?.pending,
      true,
    );
    const told = buildRows(generated, definitions, {
      expanded,
      unavailable: new Set([missing]),
    });
    assert.deepEqual(told.missing, []);
    const row = told.rows.find((one) => one.id === "Patient.extension:mine");
    assert.equal(row?.pending, false);
    assert.equal(row?.unavailable, missing);
  });

  test("a snapshot awaits the definition of an extension until the project is known to lack it", () => {
    const extension = (url: string) =>
      patient((d, g) =>
        addSlice(d, find(g, "Patient.extension"), "mine", {
          type: [{ code: "Extension", profile: [url] }],
        }),
      ).generated;
    const missing = "http://example.org/fhir/StructureDefinition/not-installed";
    const without = extension(missing);
    assert.deepEqual(without.missing, []);
    assert.deepEqual(without.wanted, [missing]);
    assert.equal(awaitsDefinitions(without, new Set()), true);
    assert.equal(awaitsDefinitions(without, new Set([missing])), false);

    // Described by its definition, there is nothing more to wait for.
    const race = extension(`${US}us-core-race`);
    assert.deepEqual(race.wanted, []);
    assert.equal(awaitsDefinitions(race, new Set()), false);
    assert.notEqual(
      find(race, "Patient.extension:mine").short,
      find(without, "Patient.extension:mine").short,
    );
  });
});
