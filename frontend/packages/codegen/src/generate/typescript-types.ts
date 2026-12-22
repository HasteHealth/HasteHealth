import { traversalBottomUp } from "../sdTraversal.js";

/** What the generator reads of an ElementDefinition. Every FHIR release's has this shape. */
interface ElementDefinition {
  id?: string;
  path: string;
  short?: string;
  min?: number;
  max?: string;
  contentReference?: string;
  type?: Array<{ code: string }>;
}

/** What the generator reads of a StructureDefinition. Every FHIR release's has this shape. */
export interface StructureDefinition {
  id?: string;
  kind: string;
  abstract: boolean;
  derivation?: string;
  baseDefinition?: string;
  snapshot?: { element: Array<ElementDefinition> };
}

/** A FHIR release to generate: the folder its module is written to and its definitions. */
export interface Release {
  name: string;
  structureDefinitions: ReadonlyArray<StructureDefinition>;
}

const CORE_DEFINITIONS = "http://hl7.org/fhir/StructureDefinition/";

function fhirSystemTypePredicate(type: string) {
  switch (type) {
    case "http://hl7.org/fhirpath/System.Boolean": {
      return "boolean";
    }
    case "http://hl7.org/fhirpath/System.String": {
      return "string";
    }
    case "http://hl7.org/fhirpath/System.Date": {
      return "string";
    }
    case "http://hl7.org/fhirpath/System.DateTime": {
      return "string";
    }
    case "http://hl7.org/fhirpath/System.Decimal": {
      return "number";
    }
    case "http://hl7.org/fhirpath/System.Integer": {
      return "number";
    }
    case "http://hl7.org/fhirpath/System.Time": {
      return "string";
    }
  }
}

// function to capaitalize a string
function capitalize(str: string) {
  return str.charAt(0).toUpperCase() + str.slice(1);
}

function isRoot(sd: StructureDefinition, elementDefinition: ElementDefinition) {
  return elementDefinition.path === sd.id;
}

function documentation(element: ElementDefinition) {
  if (element.short) return `  /** \n   * ${element.short}\n   */\n`;
  return "";
}

function getElementField(element: ElementDefinition, type?: string) {
  const path = element.path;
  const isRequired = element.min && element.min > 0;
  const pathSplit = path.split(".");
  let field = pathSplit[pathSplit.length - 1];
  if (type) {
    field = field.replace("[x]", capitalize(type));
  }
  // Type choice is always optional
  if (!isRequired || type) {
    field = field + "?";
  }
  return `${field}`;
}

/** The primitive a primitive is derived from: `uri` for `canonical`, none for `uri`. */
function primitiveBase(
  primitiveSd: StructureDefinition,
  primitives: ReadonlyMap<string, StructureDefinition>
): StructureDefinition | undefined {
  return primitives.get(
    primitiveSd.baseDefinition?.replace(CORE_DEFINITIONS, "") ?? ""
  );
}

/**
 * The JSON type of a primitive's value. A derived primitive has its base's: R5 gives
 * the value of `positiveInt` and `unsignedInt` as a string, though both are integers.
 */
function primitiveValueType(
  primitiveSd: StructureDefinition,
  primitives: ReadonlyMap<string, StructureDefinition>
): string | undefined {
  const base = primitiveBase(primitiveSd, primitives);
  if (base) return primitiveValueType(base, primitives);
  // FHIR writes a 64 bit integer as a JSON string.
  if (primitiveSd.id === "integer64") return "string";

  const valueType = primitiveSd.snapshot?.element.find((element) =>
    element.path.endsWith(".value")
  )?.type?.[0]?.code;
  if (!valueType) throw new Error("No type found for primitive");
  return fhirSystemTypePredicate(valueType);
}

function primitiveToTypescriptType(
  primitiveSd: StructureDefinition,
  primitives: ReadonlyMap<string, StructureDefinition>
): string {
  const primitiveType = `export type ${primitiveSd.id} = ${primitiveValueType(
    primitiveSd,
    primitives
  )}`;

  // Avoid compiler issues by ts-ignoring boolean and string
  // which don't allow type aliasing
  if (primitiveSd.id === "boolean" || primitiveSd.id === "string") {
    return `// @ts-ignore\n${primitiveType};`;
  }
  const base = primitiveBase(primitiveSd, primitives);
  const extension = base ? ` & ${base.id}` : "";
  // For primitives that aren't string or boolean, add branding to have more type constraints.
  return `${primitiveType} & { _${primitiveSd.id}: "fhir_${primitiveSd.id}"; } ${extension};`;
}

function isCollection(elementDefinition: ElementDefinition) {
  switch (elementDefinition.max) {
    case "*":
      return true;
    default:
      if (!elementDefinition.max) return false;
      return Number.parseInt(elementDefinition.max) > 1;
  }
}

function wrapAsCollection(
  elementDefinition: ElementDefinition,
  typescriptString: string
) {
  if (isCollection(elementDefinition)) {
    return `Array<${typescriptString}>`;
  } else {
    return typescriptString;
  }
}

function _typeToTypescriptType(type: string): string {
  // .id fields are often typed as http://hl7.org/fhirpath/System.String
  // setting them to fhir primitive id instead
  if (
    fhirSystemTypePredicate(type) &&
    type !== "http://hl7.org/fhirpath/System.String"
  ) {
    throw new Error("System type not supported '${type}'");
  } else if (type === "http://hl7.org/fhirpath/System.String") {
    return "id";
  }
  return type;
}

function typeToTypescriptType(
  elementDefinition: ElementDefinition,
  type: string
) {
  const typescriptType = _typeToTypescriptType(type);
  return wrapAsCollection(elementDefinition, typescriptType);
}

function isNested(element: ElementDefinition) {
  return (
    element.type?.[0]?.code === "BackboneElement" ||
    element.type?.[0]?.code === "Element"
  );
}
function getInterfaceName(element: ElementDefinition) {
  if (!element.id)
    throw new Error("Cannot create interface name for '" + element.path + "'");
  return element.id.split(".").map(capitalize).join("");
}

/*
  Resolves an elements content Reference
*/
function contentReference(sd: StructureDefinition, element: ElementDefinition) {
  const contentReference = element.contentReference?.split("#")[1];
  const referenceElement = sd.snapshot?.element.find(
    (element) => element.id === contentReference
  );
  if (!referenceElement)
    throw new Error(
      "unable to resolve contentreference: '" + element.contentReference + "'"
    );
  let referenceTypescriptType;
  if (isNested(referenceElement)) {
    referenceTypescriptType = getInterfaceName(referenceElement);
  } else {
    const type = referenceElement.type?.[0]?.code;
    if (type === undefined) {
      throw new Error(
        "No type found for content reference: '" + referenceElement.id + "'"
      );
    }
    referenceTypescriptType = typeToTypescriptType(referenceElement, type);
  }

  // Handle cardinality on reference type.
  if (element.max !== "1") {
    referenceTypescriptType = `Array<${referenceTypescriptType}>`;
  }

  return [
    `${documentation(element)}  ${getElementField(
      element
    )}: ${referenceTypescriptType};`,
  ];
}

function getPrimitiveExtension(element: ElementDefinition, type: string) {
  return `${documentation(element)}  _${getElementField(
    { ...element, min: 0 },
    type
  )}: ${typeToTypescriptType(element, "Element")}`;
}

function processLeaf(
  sd: StructureDefinition,
  element: ElementDefinition,
  primitives: ReadonlyMap<string, StructureDefinition>
) {
  if (element.contentReference) {
    return contentReference(sd, element);
  } else if (element.type?.length && element.type?.length > 1) {
    return element.type
      ?.map((type) => {
        const fields = [
          `${documentation(element)}  ${getElementField(
            element,
            type.code
          )}: ${typeToTypescriptType(element, type.code)};`,
        ];
        if (primitives.has(type.code)) {
          fields.push(getPrimitiveExtension(element, type.code));
        }
        return fields;
      })
      .flat();
  }
  const fields = [
    `${documentation(element)}  ${getElementField(
      element
    )}: ${typeToTypescriptType(element, element.type?.[0]?.code as string)};`,
  ];
  if (primitives.has(element.type?.[0]?.code as string)) {
    fields.push(
      getPrimitiveExtension(element, element.type?.[0]?.code as string)
    );
  }
  return fields;
}

interface ComplexTypeOutput {
  typescriptInterface: string;
  field: string[];
}

function processComplexToTypescript(
  sd: StructureDefinition,
  element: ElementDefinition,
  children: string[]
): ComplexTypeOutput {
  const interfaceName = getInterfaceName(element);
  // for resources include the resourceType filed
  if (isRoot(sd, element) && sd.kind === "resource") {
    children.unshift(`resourceType: "${sd.id}"`);
  }

  return {
    typescriptInterface: `export interface ${interfaceName} {
${children.join("\n")}
}`,
    field: [
      `${documentation(element)}  ${getElementField(
        element
      )}: ${wrapAsCollection(element, interfaceName)};`,
    ],
  };
}

function resourceOrComplexFhirToTypescript(
  sd: StructureDefinition,
  primitives: ReadonlyMap<string, StructureDefinition>
): string {
  let typescriptTypes = "";
  traversalBottomUp(sd, (element, children: string[]): string[] => {
    if (children.length === 0) {
      return processLeaf(sd, element, primitives);
    } else {
      const { typescriptInterface, field } = processComplexToTypescript(
        sd,
        element,
        children
      );
      typescriptTypes = `${typescriptTypes}\n${typescriptInterface}`;
      return field;
    }
  });
  return typescriptTypes;
}

// [SHARED TYPES]
// ------------------------------------------------------------------------------------------------

const EXTENSION = "Extension";
const EXTENSION_VALUE = "Extension.value[x]";

/** A release's definitions that become types, by name. */
interface Definitions {
  name: string;
  primitives: Map<string, StructureDefinition>;
  complex: Map<string, StructureDefinition>;
  resources: Map<string, StructureDefinition>;
}

function definitionsOf(release: Release): Definitions {
  const ofKind = (kind: string) =>
    new Map(
      release.structureDefinitions
        .filter((sd) => sd.kind === kind && sd.derivation !== "constraint")
        .map((sd) => [sd.id as string, sd])
    );
  const held = new Set(
    release.structureDefinitions.flatMap((sd) =>
      (sd.snapshot?.element ?? []).flatMap((element) =>
        (element.type ?? []).map((type) => type.code)
      )
    )
  );
  return {
    name: release.name,
    primitives: ofKind("primitive-type"),
    // An abstract type that no element is of (R5's `Base`, `DataType`, `PrimitiveType` and
    // `BackboneType`) is what other types derive from. No data is of it, so it has no type.
    complex: new Map(
      [...ofKind("complex-type")].filter(
        ([type, sd]) => !sd.abstract || held.has(type)
      )
    ),
    resources: ofKind("resource"),
  };
}

function typeNames({ primitives, complex, resources }: Definitions) {
  return [...primitives.keys(), ...complex.keys(), ...resources.keys()];
}

/** The types of the values a release's `Extension` holds. */
function extensionValues({ complex }: Definitions): string[] {
  return (
    complex
      .get(EXTENSION)
      ?.snapshot?.element.find((element) => element.path === EXTENSION_VALUE)
      ?.type?.map((type) => type.code) ?? []
  );
}

/**
 * `Extension` as the shared module declares it: with the values of shared types that every
 * release's `Extension` holds. Each release's own `Extension` adds the values of its own.
 */
function sharedExtension(
  sd: StructureDefinition,
  sharedValues: ReadonlySet<string>
): StructureDefinition {
  return {
    ...sd,
    snapshot: {
      element: (sd.snapshot?.element ?? []).map((element) =>
        element.path === EXTENSION_VALUE
          ? {
              ...element,
              type: element.type?.filter((type) => sharedValues.has(type.code)),
            }
          : element
      ),
    },
  };
}

/** A type's declaration as the shared module would hold it, and the types it names. */
function declaration(
  definitions: Definitions,
  type: string,
  sharedValues: ReadonlySet<string>
): { text: string; names: string[] } | undefined {
  const { primitives, complex, resources } = definitions;
  const primitive = primitives.get(type);
  if (primitive) {
    const base = primitiveBase(primitive, primitives);
    return {
      text: primitiveToTypescriptType(primitive, primitives),
      names: base ? [base.id as string] : [],
    };
  }
  const found = complex.get(type) ?? resources.get(type);
  if (!found) return undefined;
  const sd = type === EXTENSION ? sharedExtension(found, sharedValues) : found;
  const elementTypes = (sd.snapshot?.element ?? []).flatMap((element) =>
    (element.type ?? []).map((type) => _typeToTypescriptType(type.code))
  );
  return {
    text: resourceOrComplexFhirToTypescript(sd, primitives),
    // A primitive element has an `Element` beside it for its extensions.
    names: elementTypes.some((name) => primitives.has(name))
      ? [...elementTypes, "Element"]
      : elementTypes,
  };
}

function withoutDocumentation(text: string) {
  return text.replace(/ *\/\*\*[\s\S]*?\*\/\n/g, "");
}

/**
 * The types that go in the shared module: those every release declares alike, documentation
 * aside, and that name only such types. Each other type is given with why it is not shared.
 */
function sharedTypes(releases: Definitions[]): {
  shared: Set<string>;
  sharedValues: Set<string>;
  notShared: Map<string, string>;
} {
  const [oldest, ...later] = releases;
  const shared = new Set(typeNames(oldest));
  const notShared = new Map<string, string>();
  const everyExtensionHolds = extensionValues(oldest).filter((type) =>
    later.every((release) => extensionValues(release).includes(type))
  );
  const sharedValues = () =>
    new Set(everyExtensionHolds.filter((type) => shared.has(type)));

  const reasonNotShared = (type: string): string | undefined => {
    // An abstract resource is the union of a release's resources.
    if (oldest.resources.get(type)?.abstract) return "it is abstract";
    const values = sharedValues();
    const declared = declaration(oldest, type, values);
    if (!declared) return `${oldest.name} does not define it`;
    for (const release of later) {
      const other = declaration(release, type, values);
      if (!other) return `${release.name} does not define it`;
      if (
        withoutDocumentation(other.text) !== withoutDocumentation(declared.text)
      ) {
        return `${release.name} declares it differently`;
      }
    }
    const unshared = declared.names.find((name) => !shared.has(name));
    return unshared && `it names ${unshared}, which is not shared`;
  };

  // Taking a type out can take out the types that name it, so repeat until none goes.
  const settle = (judged: (type: string) => boolean) => {
    for (let size = -1; size !== shared.size; ) {
      size = shared.size;
      for (const type of [...shared].filter(judged)) {
        const reason = reasonNotShared(type);
        if (reason) {
          shared.delete(type);
          notShared.set(type, reason);
        }
      }
    }
  };
  // What `Extension` declares depends on which types are shared, so it is judged once the
  // others have settled.
  settle((type) => type !== EXTENSION);
  settle(() => true);
  return { shared, sharedValues: sharedValues(), notShared };
}

/** The interfaces and type aliases a declaration exports. */
function exportedNames(text: string): string[] {
  return [...text.matchAll(/^export (?:interface|type) (\w+)/gm)].map(
    (match) => match[1]
  );
}

// ------------------------------------------------------------------------------------------------

// Handle DomainResource and Resource by union joining existing generated types.
function generateAbstracts({ resources, complex }: Definitions) {
  // Resources
  const resourceSDs = [...resources.values()];
  const abstractResourceTypes = resourceSDs.filter((sd) => sd.abstract);
  const nonAbstractResourceTypes = resourceSDs.filter((sd) => !sd.abstract);
  const ResourceMap = `export type ResourceMap = {\n${nonAbstractResourceTypes
    .map((resource) => {
      return `  ${resource.id}: ${resource.id};`;
    })
    .join("\n")}\n}\n`;

  const ResourceType = `export type ResourceType = keyof ResourceMap`;
  const AResource = `export type AResource<T extends keyof ResourceMap> = ResourceMap[T];`;
  const ConcreteType = `export type ConcreteType = ResourceMap[keyof ResourceMap]`;
  const abstractResourceTypesTypescript = abstractResourceTypes
    .map(
      (abstractResource) => `export type ${abstractResource.id} = ConcreteType`
    )
    .join("\n");

  // Complex
  const ComplexMap = `type ComplexMap = {\n${[...complex.values()]
    .map((complex) => {
      return `  ${complex.id}: ${complex.id};`;
    })
    .join("\n")}\n}\n`;

  const ComplexTypes = `type ComplexTypes = keyof ComplexMap`;
  const DataMap = `type DataMap = ComplexMap & ResourceMap`;
  const DataType = `export type DataType = keyof DataMap`;
  const AData = `export type AData<T extends DataType> = DataMap[T];`;

  return `${ResourceMap}\n
${ResourceType}\n
${AResource}\n
${ConcreteType}\n
${abstractResourceTypesTypescript}\n
${ComplexMap}\n
${ComplexTypes}\n
${DataMap}\n
${DataType}\n
${AData}`;
}

/**
 * A release's module. It declares every primitive and data type of the release, so that its
 * `Extension` has the release's own values, and takes the shared resources from the shared
 * module, so that they are the same types in every release.
 */
function releaseModule(
  definitions: Definitions,
  shared: ReadonlySet<string>,
  sharedResourceNames: string[]
) {
  const { primitives, complex, resources } = definitions;
  const names = sharedResourceNames.join(",\n  ");
  return [...primitives.values()]
    .map((sd) => primitiveToTypescriptType(sd, primitives))
    .concat(
      [...complex.values()].map((sd) =>
        resourceOrComplexFhirToTypescript(sd, primitives)
      ),
      `\nimport type {\n  ${names},\n} from "../shared/types.js";\nexport type {\n  ${names},\n};`,
      [...resources.values()]
        .filter((sd) => !sd.abstract && !shared.has(sd.id as string))
        .map((sd) => resourceOrComplexFhirToTypescript(sd, primitives)),
      generateAbstracts(definitions)
    )
    .join("\n");
}

/**
 * Generates the TypeScript types of every release, the oldest first, and the shared module:
 * the resources every release declares alike (Haste Health's own, which belong to no release,
 * are among them) with the primitives and data types every release declares alike.
 *
 * @param mustBeShared Types that must come out shared. Generating fails otherwise.
 * @returns Each module's source by the folder it is written to: `shared`, then each release's.
 */
export function generateTypes(
  releases: ReadonlyArray<Release>,
  mustBeShared: ReadonlyArray<string> = []
): Record<string, string> {
  const definitions = releases.map(definitionsOf);
  const [oldest] = definitions;
  const { shared, sharedValues, notShared } = sharedTypes(definitions);

  const unshared = mustBeShared.filter((type) => !shared.has(type));
  if (unshared.length > 0) {
    throw new Error(
      unshared
        .map(
          (type) =>
            `${type} must be the same type in every release: ${
              notShared.get(type) ?? "no release defines it"
            }.`
        )
        .join("\n")
    );
  }

  const declared = (type: string) =>
    declaration(oldest, type, sharedValues)?.text ?? "";
  const sharedResourceNames = [...oldest.resources.keys()]
    .filter((type) => shared.has(type))
    .flatMap((type) => exportedNames(declared(type)));

  return {
    shared: typeNames(oldest)
      .filter((type) => shared.has(type))
      .map(declared)
      .join("\n"),
    ...Object.fromEntries(
      definitions.map((release) => [
        release.name,
        releaseModule(release, shared, sharedResourceNames),
      ])
    ),
  };
}
