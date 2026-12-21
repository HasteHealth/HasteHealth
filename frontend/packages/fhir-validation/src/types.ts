import { Loc } from "@haste-health/fhir-pointer";
import { canonical } from "@haste-health/fhir-types/r4/types";
import {
  Data,
  FHIR_VERSION,
  Resource,
  ResourceType,
} from "@haste-health/fhir-types/versions";

/** An ElementDefinition of any FHIR version. */
export type ElementDefinition = Data<FHIR_VERSION, "ElementDefinition">;
/** A StructureDefinition of any FHIR version. */
export type StructureDefinition = Resource<FHIR_VERSION, "StructureDefinition">;

type IsTemplateKey<Pattern, T> = T extends Pattern ? T : never;

type TemplateKeys<Pattern, T> = IsTemplateKey<Pattern, keyof T>;

type TypesByTemplate<Pattern, T> = Pick<T, TemplateKeys<Pattern, T>>[keyof Pick<
  T,
  TemplateKeys<Pattern, T>
>];

type ElementDefinitionPatternTypes = TypesByTemplate<
  `pattern${string}`,
  ElementDefinition
>;

export type ElementLoc = Loc<
  StructureDefinition,
  ElementDefinition | undefined,
  Loc<StructureDefinition, ElementDefinition[]>
>;

export interface ValidationCTX {
  fhirVersion: FHIR_VERSION;
  resolveCanonical: <
    FHIRVersion extends FHIR_VERSION,
    Type extends ResourceType<FHIRVersion>
  >(
    fhirVersion: FHIRVersion,
    type: Type,
    url: canonical
  ) => Promise<Resource<FHIRVersion, Type> | undefined>;
  validateCode?(system: string, code: string): Promise<boolean>;
}
