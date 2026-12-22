import { expect, test } from "@jest/globals";
import { fileURLToPath } from "url";

import { loadArtifacts } from "@haste-health/artifacts";
import { canonical } from "@haste-health/fhir-types/lib/generated/r5/types";
import {
  FHIR_VERSION,
  R5,
  Resource,
  ResourceType,
} from "@haste-health/fhir-types/lib/versions";
import { OpCTX } from "@haste-health/operation-execution";

import {
  ProjectInformation,
  SubscriptionStatus,
  ValueSetExpand,
} from "./ops.js";

const sds = loadArtifacts({
  fhirVersion: R5,
  loadDevelopmentPackages: true,
  resourceType: "StructureDefinition",
  currentDirectory: fileURLToPath(import.meta.url),
});

const ctx: OpCTX = {
  async resolveCanonical<
    FHIRVersion extends FHIR_VERSION,
    Type extends ResourceType<FHIRVersion>,
  >(
    fhirVersion: FHIRVersion,
    type: Type,
    url: canonical,
  ): Promise<Resource<FHIRVersion, Type> | undefined> {
    const sd = sds.find((sd) => sd.url === url);
    if (!sd) throw new Error(`Could not resolve type ${type}`);
    return sd as Resource<FHIRVersion, Type>;
  },
  level: "instance",
  fhirVersion: R5,
};

test("R5's operations are validated against R5's definitions", async () => {
  expect(ValueSetExpand.Op.fhirVersion).toEqual(R5);
  expect(await ValueSetExpand.Op.validate(ctx, "in", { url: "asdf" })).toEqual(
    [],
  );
  expect(
    await ValueSetExpand.Op.validate(ctx, "out", {
      resourceType: "ValueSet",
      status: "active",
    }),
  ).toEqual([]);
  expect(await ValueSetExpand.Op.validate(ctx, "in", { url: 5 })).toHaveLength(
    1,
  );
});

test("an operation only R5 defines", async () => {
  const input: SubscriptionStatus.Input = { status: ["active"] };
  expect(SubscriptionStatus.Op.parseToParameters("in", input)).toEqual({
    resourceType: "Parameters",
    parameter: [{ name: "status", valueCode: "active" }],
  });
});

test("a Haste Health operation holds R5's resources", async () => {
  const project = {
    resourceType: "Project",
    name: "R5 project",
    fhirVersion: "r5",
  };
  expect(
    ProjectInformation.Op.parseToObject("out", {
      resourceType: "Parameters",
      parameter: [{ name: "project", resource: project }],
    }),
  ).toEqual({ project });
  expect(await ProjectInformation.Op.validate(ctx, "out", { project })).toEqual(
    [],
  );
});
