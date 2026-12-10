/**
 * What each expression in an AccessPolicyV3 may read, as FHIRPath scopes for the
 * FHIRPath and x-fhir-query editors. The rules are the server's, checked when a
 * policy is saved:
 *
 * | Where                                  | %request | %principal | principal-scope | request-scope, %target |
 * | -------------------------------------- | -------- | ---------- | --------------- | ---------------------- |
 * | rule.target                            | yes      | yes        | yes             | no                     |
 * | rule.condition                         | yes      | yes        | yes             | yes                    |
 * | rule.data.search                       | no       | yes        | yes             | no                     |
 * | a principal-scope attribute's operation | no       | built-ins  | no              | no                     |
 * | a request-scope attribute's operation   | yes      | built-ins  | no              | one hop                |
 *
 * A principal-scope attribute is read as `%principal.<id>` or `%<id>`, a
 * request-scope one as `%<id>`. What exists but cannot be read somewhere is in the
 * scope as `unavailable`, so the editor says why rather than that it is unknown.
 */
import type {
  FHIRPathMember,
  FHIRPathScope,
  FHIRPathType,
} from "@haste-health/lang-fp";
import { ANY, fhirType, objectType, systemType } from "@haste-health/lang-fp";
import type { XFHIRQueryShape } from "@haste-health/lang-x-fhir-query";
import { templateRanges } from "@haste-health/lang-x-fhir-query";
import type {
  AccessPolicyV3,
  AccessPolicyV3Attribute,
} from "@haste-health/fhir-types/r4/types";

/** Where in a policy an expression is. */
export type AccessPolicyV3Site =
  /** A rule's `target.expression`. */
  | { kind: "target" }
  /** A decision rule's `condition.expression`. */
  | { kind: "condition" }
  /** A constraint rule's `data.search`. */
  | { kind: "data" }
  /** The `operation.parameters` of the policy's `attribute[index]`. */
  | { kind: "operation"; attribute: number };

const STRING = systemType("String");

/** `%request.type`: the interaction. */
export const REQUEST_TYPES = [
  "create",
  "read",
  "vread",
  "update",
  "patch",
  "delete",
  "capabilities",
  "search",
  "history",
  "invoke",
  "batch",
  "transaction",
  "compartment",
] as const;

/** `%request.level`. */
export const REQUEST_LEVELS = ["system", "type", "instance"] as const;

/** `%request.channel`. */
export const REQUEST_CHANNELS = ["rest", "mcp", "operation", "bulk"] as const;

/** A resource of any type: its common elements are offered, and none is flagged. */
const RESOURCE = fhirType("Resource");

/** `%request`, as the server reflects a request. */
export function requestType(resourceTypes?: readonly string[]): FHIRPathType {
  return objectType(
    {
      type: {
        type: STRING,
        values: REQUEST_TYPES,
        documentation:
          "The interaction. An operation ($name) is 'invoke'; a request made in a compartment (Patient/1/Observation) is 'compartment'.",
      },
      level: {
        type: STRING,
        values: REQUEST_LEVELS,
        documentation:
          "What the request addresses: the whole system, a resource type, or one resource.",
      },
      resource_type: {
        type: STRING,
        values: resourceTypes,
        detail: "a resource type",
        documentation:
          "The resource type the request names. Absent for a request of the whole system and for an operation.",
      },
      id: {
        type: STRING,
        documentation:
          "The id of the resource an instance-level request names.",
      },
      channel: {
        type: STRING,
        values: REQUEST_CHANNELS,
        documentation: "How the request arrived.",
      },
      resource: {
        type: RESOURCE,
        documentation:
          "The body: the resource a create or update sends, the Bundle of a batch or transaction, the Parameters of an operation.",
      },
      parameters: {
        type: ANY,
        many: true,
        documentation:
          "The parameters of a search, a conditional update or a conditional delete.",
      },
    },
    "Request",
  );
}

/** The built-in fields of `%principal`. */
const PRINCIPAL_FIELDS: Record<string, FHIRPathMember> = {
  user: {
    type: STRING,
    documentation: "The caller's user id: the token's subject.",
  },
  practitioner: {
    type: STRING,
    documentation:
      "Practitioner/<id>, when the caller's membership links a Practitioner.",
  },
};

const TARGET = "target";

/** The resource type of a read's `Type/...` target, if it is written out. */
function readType(attribute: AccessPolicyV3Attribute): string | undefined {
  const written = /^\s*([A-Z][A-Za-z0-9]*)\//.exec(
    attribute.operation?.parameters ?? "",
  );
  return written?.[1] ?? attribute.operation?.resourceType;
}

/** What an attribute's value is: a read's resource, or a search's resources. */
function attributeMember(
  attribute: AccessPolicyV3Attribute,
  unavailable?: string,
): FHIRPathMember {
  const operation = attribute.operation;
  const type = operation?.type;
  const search = type === "search-type" || type === "search-system";
  const resourceType =
    type === "read"
      ? readType(attribute)
      : type === "search-type"
        ? operation?.resourceType
        : undefined;
  const what = [type, operation?.resourceType, operation?.parameters]
    .filter(Boolean)
    .join(" ");
  return {
    type: resourceType ? fhirType(resourceType) : ANY,
    many: search,
    documentation: `A ${attribute.scope}-scope attribute${what ? `: ${what}` : ""}.`,
    unavailable,
  };
}

const ATTRIBUTE_READ =
  /%([A-Za-z_][A-Za-z0-9_]*)(?:\.([A-Za-z_][A-Za-z0-9_]*))?/g;

/** Whether `attribute`'s operation reads another attribute (or `%target`). */
function readsAnAttribute(
  attribute: AccessPolicyV3Attribute,
  declared: ReadonlySet<string>,
): boolean {
  const parameters = attribute.operation?.parameters ?? "";
  return templateRanges(parameters).some((range) => {
    const expression = parameters.slice(range.contentFrom, range.contentTo);
    return [...expression.matchAll(ATTRIBUTE_READ)].some(([, name, member]) =>
      name === "principal"
        ? member !== undefined && !(member in PRINCIPAL_FIELDS)
        : declared.has(name) || name === TARGET,
    );
  });
}

/** Why `site` cannot read the principal-scope attribute `id`, if it cannot. */
function principalAttributeRule(
  site: AccessPolicyV3Site,
  id: string,
): string | undefined {
  return site.kind === "operation"
    ? `An attribute cannot depend on the attribute '${id}'.`
    : undefined;
}

/** Why `site` cannot read the request-scope attribute `attribute`, if it cannot. */
function requestAttributeRule(
  site: AccessPolicyV3Site,
  id: string,
  policy: AccessPolicyV3 | undefined,
  declared: ReadonlySet<string>,
): string | undefined {
  switch (site.kind) {
    case "condition":
      return undefined;
    case "target":
      return `A rule target cannot use the request-scope attribute '${id}'.`;
    case "data":
      return `A constraint cannot use the request-scope attribute '${id}'.`;
    case "operation": {
      const own = policy?.attribute?.[site.attribute];
      if (own?.scope !== "request") {
        return `An attribute cannot depend on the attribute '${id}'.`;
      }
      if (own.attributeId === id) return "An attribute cannot read itself.";
      const other = policy?.attribute?.find((a) => a.attributeId === id);
      if (other && readsAnAttribute(other, declared)) {
        return `'${id}' reads another attribute, and a request-scope attribute may read only one that reads none.`;
      }
      return undefined;
    }
  }
}

/** Why `site` cannot read `%request`, if it cannot. */
function requestRule(
  site: AccessPolicyV3Site,
  policy: AccessPolicyV3 | undefined,
): string | undefined {
  if (site.kind === "data") {
    return "A constraint can only substitute %principal values, not %request.";
  }
  if (
    site.kind === "operation" &&
    policy?.attribute?.[site.attribute]?.scope !== "request"
  ) {
    return "A principal-scope attribute cannot use %request.";
  }
  return undefined;
}

/**
 * The scope of the expression at `site` in `policy`: `%request`, `%principal` and
 * the policy's attributes, each available there or `unavailable` with the reason.
 * `resourceTypes` are the values offered for `%request.resource_type`.
 */
export function accessPolicyV3Scope(
  policy: AccessPolicyV3 | undefined,
  site: AccessPolicyV3Site,
  resourceTypes?: readonly string[],
): FHIRPathScope {
  const attributes = policy?.attribute ?? [];
  const declared = new Set(attributes.map((a) => a.attributeId as string));
  const variables: Record<string, FHIRPathMember> = {};
  const principalMembers: Record<string, FHIRPathMember> = {
    ...PRINCIPAL_FIELDS,
  };

  variables.request = {
    type: requestType(resourceTypes),
    documentation: "The request being decided.",
    unavailable: requestRule(site, policy),
  };

  // %target is a request-scope attribute every policy has, unless one is declared
  // with its name.
  if (!declared.has(TARGET)) {
    variables[TARGET] = {
      type: RESOURCE,
      documentation:
        "The resource an instance-level request reads or writes, looked up for the request.",
      unavailable: requestAttributeRule(site, TARGET, policy, declared),
    };
  }

  for (const attribute of attributes) {
    const id = attribute.attributeId as string;
    if (!id) continue;
    if (attribute.scope === "principal") {
      const member = attributeMember(
        attribute,
        principalAttributeRule(site, id),
      );
      principalMembers[id] = member;
      variables[id] = member;
    } else {
      variables[id] = attributeMember(
        attribute,
        requestAttributeRule(site, id, policy, declared),
      );
      principalMembers[id] = {
        ...variables[id],
        unavailable: `'${id}' is a request-scope attribute, not a %principal attribute; read it as %${id}.`,
      };
    }
  }

  variables.principal = {
    type: objectType(principalMembers, "Principal"),
    documentation:
      "The caller, with the policy's principal-scope attributes as members.",
  };

  // Offered in this order: the request and the caller, then what is looked up.
  const { request, principal, ...lookedUp } = variables;
  return { variables: { request, principal, ...lookedUp } };
}

/**
 * How an attribute's `operation.parameters` are written: a read's target, or a
 * search's parameters with the type searched.
 */
export function accessPolicyV3OperationQuery(
  attribute: AccessPolicyV3Attribute | undefined,
): { shape: XFHIRQueryShape; resourceType?: string } {
  const operation = attribute?.operation;
  if (operation?.type === "read") return { shape: "Read" };
  return {
    shape: "Parameters",
    resourceType:
      operation?.type === "search-type" ? operation.resourceType : undefined,
  };
}
