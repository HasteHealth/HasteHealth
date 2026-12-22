import { descend, typedPointer } from "@haste-health/fhir-pointer";
import {
  OperationOutcomeIssue,
  code,
  uri,
} from "@haste-health/fhir-types/r4/types";
import {
  AllResourceTypes,
  FHIR_VERSION,
  Resource,
} from "@haste-health/fhir-types/versions";
import validate from "@haste-health/fhir-validation";
import type { ValidationCTX } from "@haste-health/fhir-validation/types";
import { isResourceType } from "@haste-health/meta-value/utilities";
import {
  OperationError,
  issueError,
  outcomeError,
} from "@haste-health/operation-outcomes";

/** An OperationDefinition and a Parameters, of any FHIR version. */
type OperationDefinition = Resource<FHIR_VERSION, "OperationDefinition">;
type Parameters = Resource<FHIR_VERSION, "Parameters">;

type ParameterDefinition = NonNullable<
  OperationDefinition["parameter"]
>[number];
type ParameterDefinitions = ParameterDefinition[];
type Parameter = NonNullable<Parameters["parameter"]>[number];

/** Whether a parameter of this type holds a resource of the version. */
function holdsResource(
  fhirVersion: FHIR_VERSION,
  type: string | undefined
): boolean {
  return (
    type === "Any" ||
    (type !== undefined && isResourceType(fhirVersion, type as uri))
  );
}

function capitalize(string: string) {
  return string.charAt(0).toUpperCase() + string.slice(1);
}

export function mapToParameter(
  fhirVersion: FHIR_VERSION,
  definition: ParameterDefinition,
  use: "out" | "in",
  valueMap: any
): Parameter[] {
  const isArray = definition.max !== "1";
  let value = valueMap[definition.name];
  if (value === undefined || value === null) return [];

  if (!isArray) value = [value];
  if (isArray && !Array.isArray(value)) value = [value];

  const params: Parameter[] = value.map(
    (value: any): Parameter => {
      if (definition.type) {
        if (definition.type === "Type")
          throw new Error("Cannot process 'Type'");
        if (holdsResource(fhirVersion, definition.type)) {
          return { name: definition.name, resource: value };
        }
        const fieldName = `value${capitalize(definition.type || "")}`;
        return {
          name: definition.name,
          [fieldName]: value,
        };
      } else if (!definition.part) {
        throw new OperationError(
          outcomeError(
            "invalid",
            `No type or part found on parameter definition ${definition.name}`
          )
        );
      }

      return {
        name: definition.name,
        part: definition.part
          .map((partDefinition) => {
            return mapToParameter(fhirVersion, partDefinition, use, value);
          })
          .flat(),
      } as Parameter;
    }
  );

  return params;
}

export function toParametersResource(
  fhirVersion: FHIR_VERSION,
  operationDefinition: OperationDefinition,
  use: "out" | "in",
  value: Record<string, unknown>
): Parameters {
  const definitions = parameterDefinitions(operationDefinition, use);
  return {
    resourceType: "Parameters",
    parameter: definitions
      .map((definition) => mapToParameter(fhirVersion, definition, use, value))
      .flat(),
  } as Parameters;
}

function parameterDefinitions(
  operationDefinition: OperationDefinition,
  use: "out" | "in"
): ParameterDefinitions {
  return (operationDefinition.parameter ?? []).filter(
    (param: ParameterDefinition) => param.use === use
  );
}

function validateNoExtraFields(
  definitions: ParameterDefinitions,
  use: "out" | "in",
  parameters: Parameter[]
) {
  const definitionNames = new Set(
    definitions
      .filter((d) => d.use === use)
      .map((definition) => definition.name)
  );
  const paramNames = new Set(parameters.map((param) => param.name));
  paramNames.forEach((paramName) => {
    if (!definitionNames.has(paramName as code)) {
      throw new OperationError(
        outcomeError("invalid", `Parameter '${paramName}' not supported`)
      );
    }
  });
}

function parseParameter(
  fhirVersion: FHIR_VERSION,
  definition: ParameterDefinition,
  use: "out" | "in",
  parameters: Parameter[]
) {
  const isRequired = definition.min > 1;
  const isArray = definition.max !== "1";

  const parsedParameters = parameters
    .map((param) => {
      if (definition.type || definition.searchType) {
        if (holdsResource(fhirVersion, definition.type)) {
          return param.resource;
        } else {
          if (!definition.type) {
            throw new OperationError(
              outcomeError(
                "invalid",
                `No type found on parameter definition ${definition.name}`
              )
            );
          }
          // if (definition.searchType)
          //   throw new OperationError(
          //     outcomeError("not-supported", `SearchType not supported`)
          //   );
          if (definition.type === "Type")
            throw new Error("Cannot process 'Type'");
          // @ts-ignore
          return param[`value${capitalize(definition.type || "")}`];
        }
        // Means this is a primitive
      } else {
        if (!definition.part)
          throw new OperationError(
            outcomeError(
              "invalid",
              `No type or part found on parameter definition ${definition.name}`
            )
          );
        validateNoExtraFields(definition.part, use, param.part || []);
        return (definition.part || []).reduce(
          (acc: Record<string, unknown>, paramDefinition) => {
            const parsedParam = parseParameter(
              fhirVersion,
              paramDefinition,
              use,
              (param.part || []).filter(
                (param) => param.name === paramDefinition.name
              )
            );
            if (parsedParam !== undefined)
              acc[paramDefinition.name] = parsedParam;
            return acc;
          },
          {}
        );
      }
    })
    .filter((v) => v !== undefined);

  if (isRequired && parsedParameters.length === 0)
    throw new OperationError(
      outcomeError("required", `Missing required parameter ${definition.name}`)
    );
  if (
    definition.max !== "*" &&
    parsedParameters.length > Number.parseInt(definition.max)
  ) {
    throw new OperationError(
      outcomeError("too-costly", `Too many parameters ${definition.name}`)
    );
  }

  if (!isArray) {
    return parsedParameters[0];
  }
  return parsedParameters.length > 0 ? parsedParameters : undefined;
}

export function parseParameters(
  fhirVersion: FHIR_VERSION,
  operationDefinition: OperationDefinition,
  use: "out" | "in",
  parameters: Parameters
) {
  const paramDefinitions = parameterDefinitions(operationDefinition, use);
  const given: Parameter[] = parameters.parameter ?? [];
  validateNoExtraFields(paramDefinitions, use, given);
  const parametersParsed: Record<string, unknown> = paramDefinitions.reduce(
    (parametersParsed: Record<string, unknown>, parameterDefinition) => {
      const curParameters = given.filter(
        (param) => param.name === parameterDefinition.name
      );
      const parsedParam = parseParameter(
        fhirVersion,
        parameterDefinition,
        use,
        curParameters
      );
      if (parsedParam !== undefined) {
        parametersParsed[parameterDefinition.name] = parsedParam;
      }
      return parametersParsed;
    },
    {}
  );

  return parametersParsed;
}

type InputOutput<I, O> = { in: I; out: O };

export function isParameters(input: unknown): input is Parameters {
  return (
    Object.prototype.hasOwnProperty.call(input, "resourceType") &&
    (input as Record<string, unknown>).resourceType === "Parameters"
  );
}

function isRecord(input: unknown): input is Record<string, unknown> {
  return typeof input === "object" && input !== null;
}

function validateRequired(
  definitions: ParameterDefinitions,
  value: Record<string, unknown>
): OperationOutcomeIssue[] {
  return definitions
    .filter((d) => d.min > 0)
    .reduce(
      (
        issues: OperationOutcomeIssue[],
        definition: ParameterDefinition
      ) => {
        if (!(definition.name in value))
          return [
            ...issues,
            issueError(
              "required",
              `Missing required parameter '${definition.name}'`
            ),
          ];

        return issues;
      },
      []
    );
}

function validateCardinalities(
  definition: ParameterDefinition,
  value: unknown[]
) {
  if (definition.min > value.length)
    throw new OperationError(
      outcomeError(
        "required",
        `Must have '${definition.min}' minimum for field ${definition.min}`
      )
    );
  if (
    definition.max !== "*" &&
    value.length > Number.parseInt(definition.max)
  ) {
    throw new OperationError(
      outcomeError("too-costly", `Too many parameters ${definition.name}`)
    );
  }
}

async function validateParameter<Use extends "in" | "out">(
  ctx: ValidationCTX,
  paramDefinition: ParameterDefinition,
  use: Use,
  value: any
): Promise<OperationOutcomeIssue[]> {
  let arr: Array<any> = (value = Array.isArray(value) ? value : [value]);
  validateCardinalities(paramDefinition, value);

  let issues: OperationOutcomeIssue[] = [];

  for (const index in arr) {
    if (paramDefinition.type) {
      const type =
        paramDefinition.type === "Any" ||
        paramDefinition.type === "Resource" ||
        paramDefinition.type === "DomainResource"
          ? arr[index].resourceType
          : paramDefinition.type;

      issues = [
        ...issues,
        ...(await validate(
          ctx,
          type,
          arr,
          descend(
            typedPointer<typeof arr, (typeof arr)[number]>(ctx.fhirVersion),
            index
          )
        )),
      ];
    } else if (!paramDefinition.part) {
      issues = [
        ...issues,
        issueError(
          "invalid",
          `Invalid definition '${paramDefinition.name}' must have either part or type`
        ),
      ];
    } else {
      issues = [
        ...issues,
        ...validateRequired(paramDefinition.part, arr[index]),
      ];

      for (const part of paramDefinition.part) {
        if (!isRecord(arr[index])) {
          issues = [
            ...issues,
            issueError(
              "invalid",
              `Parameter ${part.name} must be an object found: '${arr[index]}'`
            ),
          ];
        }
        issues = [
          ...issues,
          ...(await validateParameter(ctx, part, use, arr[index][part.name])),
        ];
      }
    }
  }
  return issues;
}

async function validateParameters<T extends IOperation<unknown, unknown>>(
  ctx: ValidationCTX,
  op: T,
  use: "in" | "out",
  value: unknown
): Promise<OperationOutcomeIssue[]> {
  let issues: OperationOutcomeIssue[] = [];
  const definitions = parameterDefinitions(op.operationDefinition, use);
  const parameterName = use === "in" ? "input" : "output";

  if (!isRecord(value))
    return [
      ...issues,
      issueError(
        "invalid",
        `Invalid ${parameterName}: Must be an object but instead is '${
          value === null ? "null" : typeof value
        }'`
      ),
    ];

  issues = [...issues, ...validateRequired(definitions, value)];

  for (const key of Object.keys(value)) {
    const paramDefinition = definitions.find((d) => d.name === key);
    if (paramDefinition === undefined) {
      issues = [
        ...issues,
        issueError(
          "invalid",
          `Invalid ${parameterName}: '${key}' not found in definition`
        ),
      ];
    } else {
      issues = [
        ...issues,
        ...(await validateParameter(ctx, paramDefinition, use, value[key])),
      ];
    }
  }

  return issues;
}

export interface OpCTX extends ValidationCTX {
  level: "system" | "type" | "instance";
}

export interface IOperation<I, O> {
  code: code;
  /** The FHIR version the operation is defined in: its definition, input and output are that version's. */
  fhirVersion: FHIR_VERSION;
  get operationDefinition(): OperationDefinition;
  parseToObject<Use extends "in" | "out">(
    use: Use,
    input: unknown
  ): InputOutput<I, O>[Use];
  parseToParameters<Use extends "in" | "out">(
    use: Use,
    input: InputOutput<I, O>[Use]
  ): Parameters | I | O;
  validate<Use extends "in" | "out">(
    ctx: OpCTX,
    use: Use,
    value: unknown
  ): Promise<OperationOutcomeIssue[]>;
}

function isStrictlyReturn(
  fhirVersion: FHIR_VERSION,
  op: OperationDefinition
): boolean {
  const outputParameters = parameterDefinitions(op, "out");
  if (outputParameters.length === 1) {
    return (
      outputParameters[0].name === "return" &&
      outputParameters[0].max === "1" &&
      outputParameters[0].min === 1 &&
      holdsResource(fhirVersion, outputParameters[0].type)
    );
  }
  return false;
}
/**
 * If, when invoking the operation, there is exactly one input parameter of type Resource (irrespective of whether other possible parameters are defined), that the operation can also be executed by a POST with that resource as the body of the request (and no parameters on the url).
 * @param op  OperationDefinition
 */
function singleResource(
  op: OperationDefinition,
  type: AllResourceTypes
): string | undefined {
  const foundName = (op.parameter ?? []).filter(
    (p: ParameterDefinition) =>
      p.type === type || p.type === "Resource" || p.type === "DomainResource"
  );
  if (foundName.length !== 1) return undefined;
  return foundName[0].name;
}

export type Executor<CTX, I, O> = (ctx: CTX, input: I) => Promise<O>;

export type OPMetadata<O> = O extends IOperation<infer Input, infer Output>
  ? { Input: Input; Output: Output }
  : never;

export class Operation<I, O> implements IOperation<I, O> {
  private readonly _operationDefinition: OperationDefinition;
  readonly fhirVersion: FHIR_VERSION;
  code: code;
  constructor(
    fhirVersion: FHIR_VERSION,
    operationDefinition: OperationDefinition
  ) {
    this.fhirVersion = fhirVersion;
    this.code = operationDefinition.code as code;
    this._operationDefinition = operationDefinition;
  }
  get operationDefinition(): OperationDefinition {
    return this._operationDefinition;
  }
  parseToObject<Use extends "in" | "out">(
    use: Use,
    passedInInput: Resource<FHIR_VERSION, AllResourceTypes>
  ): InputOutput<I, O>[Use] {
    let input = passedInInput;
    if (
      use === "out" &&
      !isParameters(input) &&
      isStrictlyReturn(this.fhirVersion, this.operationDefinition)
    ) {
      return input as InputOutput<I, O>[Use];
    }
    // Allow for single resource input.
    if (
      use === "in" &&
      input.resourceType !== "Parameters" &&
      isResourceType(this.fhirVersion, input.resourceType as uri)
    ) {
      const fieldName = singleResource(
        this.operationDefinition,
        input.resourceType
      );
      if (fieldName) {
        return {
          [fieldName]: input,
        } as InputOutput<I, O>[Use];
      }
      throw new OperationError(
        outcomeError("invalid", "Invalid input, input must be a Parameters")
      );
    } else if (!isParameters(input)) {
      throw new OperationError(
        outcomeError("invalid", "Invalid input, input must be a Parameters")
      );
    }

    const output = parseParameters(
      this.fhirVersion,
      this._operationDefinition,
      use,
      input
    );
    return output as InputOutput<I, O>[Use];
  }

  parseToParameters(use: "in" | "out", input: I | O): Parameters | I | O {
    if (
      use === "out" &&
      !isParameters(input) &&
      isStrictlyReturn(this.fhirVersion, this.operationDefinition)
    ) {
      return input;
    }
    return toParametersResource(
      this.fhirVersion,
      this._operationDefinition,
      use,
      input as Record<string, unknown>
    );
  }
  async validate<Use extends "in" | "out">(
    ctx: OpCTX,
    use: Use,
    value: unknown
  ): Promise<OperationOutcomeIssue[]> {
    if (
      isStrictlyReturn(this.fhirVersion, this.operationDefinition) &&
      use === "out"
    ) {
      const type =
        parameterDefinitions(this.operationDefinition, "out")[0]?.type ||
        "Resource";

      const fhirtype = type === "Any" ? "Resource" : type;

      const issues = await validate(ctx, fhirtype as uri, value);

      return issues;
    }
    return await validateParameters(ctx, this, use, value);
  }
}

export type Invocation = <
  T extends IOperation<unknown, unknown>,
  CTX extends OpCTX
>(
  op: T,
  ctx: CTX,
  input: OPMetadata<T>["Input"]
) => Promise<OPMetadata<T>["Output"]>;
