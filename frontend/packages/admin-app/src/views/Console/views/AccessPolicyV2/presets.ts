/**
 * Starting points for a policy's matrix: what a role usually needs, by
 * resource type. Choosing one fills the matrix in, to be edited from there.
 */
import { NONE, type Matrix, type Permission } from "./matrix.ts";

const WRITE: Partial<Permission> = { create: true, read: true, update: true };
const READ: Partial<Permission> = { read: true };

/**
 * The types a project is administered with, rather than its records: its
 * users and clients, how they sign in, the policies themselves, and the
 * subscriptions that send its data elsewhere.
 *
 * A role's "every type" leaves them out. Reading them is not part of reading
 * a project's records, and a User is read across the whole tenant, not one
 * project. Each is still a row, to be ticked when that is what is meant.
 */
export const ADMIN_TYPES: readonly string[] = [
  "AccessPolicyV2",
  "AccessPolicyV2Assignment",
  "AccessPolicyV3",
  "AccessPolicyV3Assignment",
  "ClientApplication",
  "DeidentificationPolicy",
  "IdentityProvider",
  "Membership",
  "Project",
  "Subscription",
  "User",
];

/** A starting point for a role: what it may do, by resource type. */
export interface RolePreset {
  id: string;
  label: string;
  /**
   * Applied in order. `"*"` is every type the server serves apart from
   * {@link ADMIN_TYPES}.
   */
  grants: [types: readonly string[] | "*", permission: Partial<Permission>][];
}

/** Who a patient is and where care happens, which most roles read. */
const DIRECTORY = [
  "Location",
  "Organization",
  "Practitioner",
  "PractitionerRole",
];

export const ROLE_PRESETS: RolePreset[] = [
  {
    id: "auditor",
    label: "Auditor (read all records)",
    grants: [["*", READ]],
  },
  {
    id: "clinician",
    label: "Clinician",
    grants: [
      [
        [
          "AllergyIntolerance",
          "CarePlan",
          "CareTeam",
          "Condition",
          "DiagnosticReport",
          "DocumentReference",
          "Encounter",
          "Goal",
          "Immunization",
          "MedicationAdministration",
          "MedicationDispense",
          "MedicationRequest",
          "NutritionOrder",
          "Observation",
          "Procedure",
          "QuestionnaireResponse",
          "ServiceRequest",
          "Specimen",
        ],
        WRITE,
      ],
      [
        [
          ...DIRECTORY,
          "Coverage",
          "Device",
          "HealthcareService",
          "Medication",
          "Patient",
          "RelatedPerson",
        ],
        READ,
      ],
    ],
  },
  {
    id: "nurse",
    label: "Nurse",
    grants: [
      [
        [
          "AllergyIntolerance",
          "CarePlan",
          "CareTeam",
          "Condition",
          "Encounter",
          "Goal",
          "MedicationAdministration",
          "Observation",
          "Procedure",
          "QuestionnaireResponse",
          "ServiceRequest",
          "Specimen",
          "Task",
        ],
        WRITE,
      ],
      [
        [
          ...DIRECTORY,
          "Coverage",
          "Device",
          "DiagnosticReport",
          "DocumentReference",
          "Immunization",
          "Medication",
          "MedicationDispense",
          "MedicationRequest",
          "Patient",
          "RelatedPerson",
        ],
        READ,
      ],
    ],
  },
  {
    id: "front-desk",
    label: "Front desk (registration and scheduling)",
    grants: [
      [
        [
          "Appointment",
          "AppointmentResponse",
          "Coverage",
          "Encounter",
          "Patient",
          "RelatedPerson",
          "Schedule",
          "Slot",
        ],
        WRITE,
      ],
      [[...DIRECTORY, "HealthcareService"], READ],
    ],
  },
  {
    id: "intake",
    label: "Intake clerk",
    grants: [
      [["Coverage", "Patient", "RelatedPerson"], WRITE],
      [["Encounter"], { create: true, read: true }],
      [DIRECTORY, READ],
    ],
  },
  {
    id: "laboratory",
    label: "Laboratory",
    grants: [
      [
        ["DiagnosticReport", "MolecularSequence", "Observation", "Specimen"],
        WRITE,
      ],
      [
        [
          ...DIRECTORY,
          "Device",
          "Medication",
          "Patient",
          "QuestionnaireResponse",
          "ServiceRequest",
          "Substance",
        ],
        READ,
      ],
    ],
  },
  {
    id: "oncology",
    label: "Oncology",
    grants: [
      [
        [
          "CarePlan",
          "CareTeam",
          "Condition",
          "DiagnosticReport",
          "FamilyMemberHistory",
          "Goal",
          "MedicationAdministration",
          "MedicationRequest",
          "MolecularSequence",
          "Observation",
          "Procedure",
          "QuestionnaireResponse",
          "RiskAssessment",
          "ServiceRequest",
          "Specimen",
        ],
        WRITE,
      ],
      [
        [
          ...DIRECTORY,
          "Coverage",
          "Device",
          "DocumentReference",
          "Immunization",
          "Medication",
          "Patient",
          "RelatedPerson",
          "ResearchStudy",
          "ResearchSubject",
        ],
        READ,
      ],
    ],
  },
];

/**
 * The matrix a preset stands for on this server. A type the server does not
 * serve is left out, since a rule for it would never apply.
 */
export function presetMatrix(
  preset: RolePreset,
  resourceTypes: readonly string[],
): Matrix {
  const served = new Set(resourceTypes);
  const matrix: Matrix = {};
  for (const [types, permission] of preset.grants) {
    const granted =
      types === "*"
        ? resourceTypes.filter((type) => !ADMIN_TYPES.includes(type))
        : types;
    for (const resourceType of granted) {
      if (!served.has(resourceType)) continue;
      matrix[resourceType] = {
        ...(matrix[resourceType] ?? NONE),
        ...permission,
      };
    }
  }
  return matrix;
}
