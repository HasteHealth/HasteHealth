/**
 * The test data of a profile: resources with what the author expects of each,
 * validated by the server against the profile as it is edited.
 */
import type { Generated, Profile } from "./types";

/** A resource to validate, and whether it should conform. */
export interface ProfileExample {
  id: string;
  name: string;
  /** The resource as JSON text, which may not parse while it is typed. */
  resource: string;
  expect: "conforms" | "fails";
}

/** One thing the server found wrong with a resource. */
export interface ValidationIssue {
  severity: string;
  message: string;
  /** Where in the resource, as a JSON pointer. */
  location?: string;
  /** The id of the profile element the issue names. */
  element?: string;
}

export type ExampleOutcome =
  /** Validated: whether it conforms is as expected (`pass`) or not (`fail`). */
  | { status: "pass" | "fail"; conforms: boolean; issues: ValidationIssue[] }
  /** Not validated: the text is not JSON, or the server refused the request. */
  | { status: "error"; message: string };

interface OutcomeLike {
  issue?: {
    severity?: string;
    diagnostics?: string;
    details?: { text?: string };
    location?: string[];
    expression?: string[];
  }[];
}

/** Validates `resource` against the draft `profile`: the server's `$validate-resource`. */
export type ValidateResource = (request: {
  profile: Profile;
  resource: unknown;
}) => Promise<OutcomeLike>;

/** The element a diagnostic names, as the server writes it: `Element: 'Patient.name'`. */
function elementOf(message: string): string | undefined {
  return /[Ee]lement:? '([^']+)'/.exec(message)?.[1];
}

/** What an outcome says of a resource: its problems, and whether it conforms. */
export function readOutcome(outcome: OutcomeLike): {
  conforms: boolean;
  issues: ValidationIssue[];
} {
  const issues = (outcome.issue ?? [])
    .filter((issue) => issue.severity !== "information")
    .map((issue) => {
      const message = issue.diagnostics ?? issue.details?.text ?? "";
      return {
        severity: issue.severity ?? "error",
        message,
        location: issue.location?.[0] ?? issue.expression?.[0],
        element: elementOf(message),
      };
    });
  return {
    conforms: !issues.some(
      (issue) => issue.severity === "error" || issue.severity === "fatal",
    ),
    issues,
  };
}

/** Why a request failed, from the outcome the server answered with if it did. */
export function messageOf(error: unknown): string {
  const body = (
    error as { response?: { body?: OutcomeLike & { resourceType?: string } } }
  )?.response?.body;
  const said = body?.issue?.[0]?.diagnostics ?? body?.issue?.[0]?.details?.text;
  if (said) return said;
  return error instanceof Error ? error.message : String(error);
}

/**
 * The profile as it is sent to be validated against: with the snapshot generated
 * from its differential, and without what the server maintains.
 */
export function draftOf(profile: Profile, generated: Generated): Profile {
  const draft: Profile = {
    ...profile,
    snapshot: { element: generated.elements },
  };
  delete draft.meta;
  delete draft.text;
  return draft;
}

/** Validates every example against `profile`, each on its own. */
export async function runExamples(
  profile: Profile,
  examples: readonly ProfileExample[],
  validate: ValidateResource,
): Promise<Record<string, ExampleOutcome>> {
  const outcomes = await Promise.all(
    examples.map(async (example): Promise<[string, ExampleOutcome]> => {
      let resource: unknown;
      try {
        resource = JSON.parse(example.resource);
      } catch (error) {
        return [
          example.id,
          {
            status: "error",
            message: `Not valid JSON: ${error instanceof Error ? error.message : error}`,
          },
        ];
      }
      try {
        const { conforms, issues } = readOutcome(
          await validate({ profile, resource }),
        );
        const expected = conforms === (example.expect === "conforms");
        return [
          example.id,
          { status: expected ? "pass" : "fail", conforms, issues },
        ];
      } catch (error) {
        return [example.id, { status: "error", message: messageOf(error) }];
      }
    }),
  );
  return Object.fromEntries(outcomes);
}

/** A new example of `type`, to be filled in. */
export function newExample(type: string, taken: number): ProfileExample {
  return {
    // Only what tells the examples of one profile apart.
    id: crypto.getRandomValues(new Uint32Array(2)).join("-"),
    name: `Example ${taken + 1}`,
    resource: JSON.stringify({ resourceType: type }, null, 2),
    expect: "conforms",
  };
}
