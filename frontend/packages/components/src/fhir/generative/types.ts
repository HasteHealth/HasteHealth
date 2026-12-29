/* eslint @typescript-eslint/no-explicit-any: 0 */
import React from "react";

import { Mutation } from "@haste-health/fhir-patch-building";
import { Loc } from "@haste-health/fhir-pointer";
import {
  Element,
  ElementDefinitionType,
  StructureDefinition,
} from "@haste-health/fhir-types/r4/types";

import { ClientProps } from "../types";

export type MetaProps<T, R> = Readonly<
  {
    sd: StructureDefinition;
    elementIndex: number;
    value: unknown;
    /** For a primitive, what is beside its value (`_field`): its extensions. */
    valueElement?: Element;
    pointer: Loc<T, R, any>;
    showLabel?: boolean;
    showInvalid?: boolean;
    onChange: (patches: Mutation<T, R>) => void;
    type: ElementDefinitionType | undefined;
  } & ClientProps
>;

/**
 * What a host adds beside a secret field of the form: an action of its own on
 * the secret, such as having the server generate one.
 */
export type SecretAction = (secret: {
  /** The secret element's path in its definition. */
  path: string;
  /** What the server shows in place of the secret. */
  element: Element | undefined;
}) => React.ReactNode;
