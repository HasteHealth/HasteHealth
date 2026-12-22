import { Command } from "commander";
import fs from "node:fs";
import path from "node:path";

import {
  FHIR_VERSION,
  FHIR_VERSIONS_SUPPORTED,
  fhirVersion,
  releaseName,
} from "@haste-health/fhir-types/versions";

type MutationOptions = { file?: string; data?: string };

export namespace conversion {
  /** Reads a FHIR version given as a release name (`r4`) or a version number (`4.0`). */
  export function asFHIRType(fhirType: string): FHIR_VERSION {
    const version =
      fhirVersion(fhirType) ??
      FHIR_VERSIONS_SUPPORTED.find((version) => version === fhirType);
    if (!version) {
      throw new Error(
        `invalid FHIR version must be one of ${FHIR_VERSIONS_SUPPORTED.flatMap(
          (version) => [`'${releaseName(version)}'`, `'${version}'`]
        ).join(", ")}`
      );
    }
    return version;
  }
}

export function getAllFiles(directory: string): string[] {
  const files: string[] = [];
  const filesInDirectory = fs.readdirSync(directory);
  for (const file of filesInDirectory) {
    const absolute = path.join(directory, file);
    if (fs.statSync(absolute).isDirectory()) {
      files.push(...getAllFiles(absolute));
    } else {
      files.push(absolute);
    }
  }
  return files;
}

export namespace dataCommand {
  export function readData(option: MutationOptions): unknown {
    if (option.file) {
      return JSON.parse(fs.readFileSync(option.file, "utf-8"));
    }

    if (option.data) {
      return JSON.parse(option.data);
    }
    throw new Error("No resource provided");
  }

  export function command(command: Command) {
    command
      .option("-f, --file <file>", "File for resource")
      .option("-d, --data <data>", "Data for resource");
    return command;
  }
}
