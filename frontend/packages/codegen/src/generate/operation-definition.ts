import * as r4 from "@haste-health/fhir-types/r4/sets";
import * as r5 from "@haste-health/fhir-types/r5/sets";
import {
  FHIR_VERSION,
  R4,
  R5,
  Resource,
  releaseName,
} from "@haste-health/fhir-types/versions";

const RESOURCE_TYPES = {
  [R4]: r4.resourceTypes,
  [R5]: r5.resourceTypes,
} satisfies Record<FHIR_VERSION, Set<string>>;

/** An OperationDefinition's parameter, of any FHIR version. */
type Parameter = NonNullable<
  Resource<FHIR_VERSION, "OperationDefinition">["parameter"]
>[number];

function generateParameterType(parameters: Parameter[]): string {
  if (parameters.length === 0) return `Record<string, never>`;
  const fields = parameters
    .map((p) => {
      const isArray = p.max !== "1";
      const required = p.min > 0;

      const fieldName = `"${p.name}"${required ? "" : "?"}`;
      const type = p.type === "Any" ? "Resource" : p.type;

      const singularValue = p.type
        ? `fhirTypes.${type}`
        : generateParameterType(p.part || []);
      const value = isArray ? `Array<${singularValue}>` : singularValue;

      return `${fieldName}: ${value}`;
    })
    .join(",\n");
  return `{${fields}}`;
}

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function getName(op: Resource<FHIR_VERSION, "OperationDefinition">): string {
  if (!op.id) throw new Error("Must have id for generating operation");
  return capitalize(
    op.id
      .split("-")
      .map((s) => capitalize(s))
      .join("")
  );
}

function generateOutput(
  fhirVersion: FHIR_VERSION,
  parameters: Parameter[]
): string {
  if (
    parameters.length === 1 &&
    parameters[0].name === "return" &&
    (parameters[0].type === "Any" ||
      RESOURCE_TYPES[fhirVersion].has(parameters[0].type || ""))
  ) {
    return `fhirTypes.${
      parameters[0].type === "Any" ? "Resource" : parameters[0].type
    }`;
  }
  return generateParameterType(parameters);
}

export function generateOp(
  fhirVersion: FHIR_VERSION,
  op: Resource<FHIR_VERSION, "OperationDefinition">
): string {
  const namespace = getName(op);
  const interfaceName = "IOp";
  const operationName = "Op";
  const inputName = `Input`;
  const outputName = `Output`;
  const inputParameters = (op.parameter || []).filter((op) => op.use === "in");
  const outputParameters = (op.parameter || []).filter(
    (op) => op.use === "out"
  );

  const inputType = `export type ${inputName} = ${generateParameterType(
    inputParameters
  )}`;

  const outputType = `export type ${outputName} = ${generateOutput(
    fhirVersion,
    outputParameters
  )}`;

  const operationType = `export type ${interfaceName} = IOperation<${inputName}, ${outputName}>`;
  const operationInstance = `export const ${operationName}: ${interfaceName} = new Operation<${inputName}, ${outputName}>(${JSON.stringify(
    fhirVersion
  )}, ${JSON.stringify(op)} as fhirTypes.OperationDefinition)`;

  return `export namespace ${namespace} {
  ${[inputType, outputType, operationType, operationInstance].join("\n")}}`;
}

export default async function operationGeneration<Version extends FHIR_VERSION>(
  fhirVersion: Version,
  operations: Readonly<Array<Resource<Version, "OperationDefinition">>>
): Promise<string> {
  const code = [
    `import type * as fhirTypes from "@haste-health/fhir-types/${releaseName(
      fhirVersion
    )}/types";`,
    `import { Operation, IOperation } from "@haste-health/operation-execution";`,
    ...operations.map((op) => generateOp(fhirVersion, op)),
  ].join("\n");

  return code;
}
