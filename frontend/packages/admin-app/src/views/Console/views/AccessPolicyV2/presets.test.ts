import assert from "node:assert/strict";
import { test } from "node:test";

import { FULL, READ_ONLY, grantedTypes } from "./matrix.ts";
import { ADMIN_TYPES, ROLE_PRESETS, presetMatrix } from "./presets.ts";

test("a preset grants only on types the server serves", () => {
  const preset = (id: string) => {
    const found = ROLE_PRESETS.find((p) => p.id === id);
    assert.ok(found, id);
    return found;
  };

  const served = ["Patient", "Observation", "Encounter", "Organization"];
  assert.deepEqual(presetMatrix(preset("auditor"), served), {
    Patient: READ_ONLY,
    Observation: READ_ONLY,
    Encounter: READ_ONLY,
    Organization: READ_ONLY,
  });

  const clinician = presetMatrix(preset("clinician"), served);
  assert.deepEqual(clinician, {
    Observation: { ...FULL, delete: false },
    Encounter: { ...FULL, delete: false },
    Patient: READ_ONLY,
    Organization: READ_ONLY,
  });
});

test("no preset grants on the types a project is administered with", () => {
  const served = ["Patient", ...ADMIN_TYPES];
  for (const preset of ROLE_PRESETS) {
    const granted = grantedTypes(presetMatrix(preset, served));
    assert.deepEqual(
      granted.filter((type) => ADMIN_TYPES.includes(type)),
      [],
      preset.id,
    );
  }
  // Every type, for the auditor, is every other type.
  const auditor = ROLE_PRESETS.find((preset) => preset.id === "auditor");
  assert.ok(auditor);
  assert.deepEqual(presetMatrix(auditor, served), { Patient: READ_ONLY });
});

test("no preset grants delete, and each has a distinct id", () => {
  const everyType = ROLE_PRESETS.flatMap((preset) =>
    preset.grants.flatMap(([types]) => (types === "*" ? [] : types)),
  );
  for (const preset of ROLE_PRESETS) {
    const matrix = presetMatrix(preset, everyType);
    assert.ok(grantedTypes(matrix).length > 0, preset.id);
    for (const permission of Object.values(matrix)) {
      assert.equal(permission.delete, false, preset.id);
    }
  }
  assert.equal(
    new Set(ROLE_PRESETS.map((preset) => preset.id)).size,
    ROLE_PRESETS.length,
  );
});
