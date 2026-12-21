/**
 * The policy itself: its name and combining, its attributes, and its rules as a
 * tree. Every expression is edited with what it may read at that place in the
 * policy, and the answer of the check being looked at is drawn onto the rules.
 */
import {
  ArrowDownIcon,
  ArrowUpIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import classNames from "classnames";
import React, { createContext, useContext } from "react";

import createHTTPClient from "@haste-health/client/http";
import type {
  AccessPolicyV3,
  AccessPolicyV3Attribute,
  AccessPolicyV3Rule,
  AccessPolicyV3RuleData,
} from "@haste-health/fhir-types/r4/types";
import { FHIR_VERSION } from "@haste-health/fhir-types/versions";

import { FHIRPathEditor } from "../fhirpath/FHIRPathEditor";
import { XFHIRQueryEditor } from "../fhirpath/XFHIRQueryEditor";
import type { CheckResult } from "./checks";
import {
  COMBINING,
  Combining,
  RulePath,
  STARTERS,
  addRule,
  moveRule,
  newAttribute,
  newConstraintRule,
  newDecisionRule,
  pathString,
  removeRule,
  ruleTitle,
  setOrRemove,
  updateRule,
} from "./model";
import { AccessPolicyV3Site, accessPolicyV3OperationQuery } from "./scopes";
import {
  AddButton,
  Choice,
  DecisionBadge,
  Field,
  IconButton,
  Note,
  Section,
  Segmented,
  TextInput,
} from "./ui";
import { useAccessPolicyV3Scope } from "./useAccessPolicyV3Scope";

type HTTPClient = ReturnType<typeof createHTTPClient>;

/** Why the server refuses the draft, and the rule or attribute it names. */
export interface Refusal {
  message: string;
  rule?: RulePath;
  attribute?: number;
}

/** What every part of the policy pane reads. */
export interface PolicyPaneContext {
  policy: AccessPolicyV3;
  onChange: (policy: AccessPolicyV3) => void;
  readOnly: boolean;
  /** For completing searches from the server; without it only FHIRPath completes. */
  client?: HTTPClient;
  fhirVersion: FHIR_VERSION;
  resourceTypes: readonly string[];
  /** The answer of the check being looked at. */
  shown?: CheckResult;
  refusal?: Refusal;
}

const Context = createContext<PolicyPaneContext | undefined>(undefined);

function usePane(): PolicyPaneContext {
  const context = useContext(Context);
  if (!context) throw new Error("Rendered outside the AccessPolicyV3 editor");
  return context;
}

const RESOURCE_TYPES_LIST = "hh-access-policy-resource-types";

/** A resource type, typed with the server's types suggested. */
function ResourceTypeInput({
  value,
  onChange,
  ariaLabel,
  placeholder = "Resource type",
}: Readonly<{
  value: string | undefined;
  onChange: (value: string) => void;
  ariaLabel: string;
  placeholder?: string;
}>) {
  const { readOnly } = usePane();
  return (
    <TextInput
      aria-label={ariaLabel}
      list={RESOURCE_TYPES_LIST}
      value={value ?? ""}
      placeholder={placeholder}
      disabled={readOnly}
      onChange={(event) => onChange(event.target.value)}
      className="w-44"
    />
  );
}

/** A FHIRPath expression of the policy, with what `site` may read. */
function ExpressionField({
  label,
  hint,
  site,
  value,
  placeholder,
  onChange,
}: Readonly<{
  label: string;
  hint?: string;
  site: AccessPolicyV3Site;
  value: string | undefined;
  placeholder?: string;
  onChange: (value: string) => void;
}>) {
  const { policy, readOnly, fhirVersion } = usePane();
  const scope = useAccessPolicyV3Scope(policy, site, fhirVersion);
  return (
    <Field label={label} hint={hint}>
      <FHIRPathEditor
        value={value ?? ""}
        scope={scope}
        fhirVersion={fhirVersion}
        readOnly={readOnly}
        placeholder={placeholder}
        ariaLabel={label}
        onChange={onChange}
      />
    </Field>
  );
}

/** An x-fhir-query of the policy, with what `site` may read in its `{{ }}`. */
function QueryField({
  label,
  site,
  shape,
  resourceType,
  value,
  placeholder,
  onChange,
}: Readonly<{
  label: string;
  site: AccessPolicyV3Site;
  shape: "Parameters" | "Read" | "Query";
  resourceType?: string;
  value: string | undefined;
  placeholder?: string;
  onChange: (value: string) => void;
}>) {
  const { policy, readOnly, fhirVersion, client } = usePane();
  const scope = useAccessPolicyV3Scope(policy, site, fhirVersion);
  return (
    <XFHIRQueryEditor
      value={value ?? ""}
      shape={shape}
      resourceType={resourceType}
      scope={scope}
      client={client}
      fhirVersion={fhirVersion}
      readOnly={readOnly}
      placeholder={placeholder}
      ariaLabel={label}
      onChange={onChange}
    />
  );
}

const OPERATIONS = [
  { value: "search-type", label: "Search a type" },
  { value: "search-system", label: "Search every type" },
  { value: "read", label: "Read one resource" },
] as const;

const SCOPES = [
  { value: "principal", label: "About the caller" },
  { value: "request", label: "About the request" },
] as const;

function AttributeCard({ index }: Readonly<{ index: number }>) {
  const { policy, onChange, readOnly, shown, refusal } = usePane();
  const attribute = policy.attribute?.[index];
  if (!attribute) return null;
  const operation = attribute.operation;
  const type = (operation?.type as string | undefined) ?? "search-type";
  const query = accessPolicyV3OperationQuery(attribute);
  const state = shown?.attributes.find(
    (found) => found.where === `attribute[${index}]`,
  );
  const refused = refusal?.attribute === index ? refusal.message : undefined;

  const update = (
    change: (attribute: AccessPolicyV3Attribute) => AccessPolicyV3Attribute,
  ) =>
    onChange({
      ...policy,
      attribute: (policy.attribute ?? []).map((a, at) =>
        at === index ? change(a) : a,
      ),
    });
  const updateOperation = (change: object) =>
    update((a) => ({
      ...a,
      operation: { ...a.operation, ...change } as never,
    }));

  return (
    <div
      className={classNames("rounded-md border bg-surface p-3", {
        "border-line": !refused,
        "border-error": refused,
      })}
    >
      <div className="flex flex-wrap items-end gap-2">
        <Field label="Name" hint="read as %name" className="w-44">
          <TextInput
            mono
            className="w-full"
            aria-label="Attribute name"
            value={(attribute.attributeId as string) ?? ""}
            disabled={readOnly}
            onChange={(event) =>
              update((a) => ({
                ...a,
                attributeId: event.target.value as never,
              }))
            }
          />
        </Field>
        <Field label="Looked up">
          <Choice
            ariaLabel="Attribute scope"
            value={attribute.scope as string as "principal" | "request"}
            options={SCOPES}
            disabled={readOnly}
            onChange={(scope) =>
              update((a) => ({ ...a, scope: scope as never }))
            }
          />
        </Field>
        <Field label="By">
          <Choice
            ariaLabel="Attribute operation"
            value={type as (typeof OPERATIONS)[number]["value"]}
            options={OPERATIONS}
            disabled={readOnly}
            onChange={(next) => updateOperation({ type: next })}
          />
        </Field>
        {type !== "search-system" && (
          <Field label={type === "read" ? "Of type" : "Of"}>
            <ResourceTypeInput
              ariaLabel="Attribute resource type"
              value={operation?.resourceType as string | undefined}
              onChange={(resourceType) =>
                update((a) => ({
                  ...a,
                  operation: setOrRemove(
                    { ...a.operation } as Record<string, unknown>,
                    "resourceType",
                    resourceType,
                  ) as never,
                }))
              }
            />
          </Field>
        )}
        <div className="ml-auto flex items-center gap-2">
          {state && (
            <span
              className={classNames("text-xs", {
                "text-ink-muted": state.state !== "no-value",
                "text-warning": state.state === "no-value",
              })}
              title={state.message}
            >
              {state.message.replace(/^%\S+ /, "")}
            </span>
          )}
          {!readOnly && (
            <IconButton
              label="Remove attribute"
              onClick={() =>
                onChange({
                  ...policy,
                  attribute: (() => {
                    const rest = (policy.attribute ?? []).filter(
                      (_, at) => at !== index,
                    );
                    return rest.length > 0 ? rest : undefined;
                  })(),
                })
              }
            >
              <TrashIcon className="h-4 w-4" />
            </IconButton>
          )}
        </div>
      </div>
      <div className="mt-2">
        <Field
          label={type === "read" ? "Which resource" : "Matching"}
          hint={
            type === "read"
              ? "Type/id or an id, with {{ FHIRPath }}"
              : "search parameters, with {{ FHIRPath }} in values"
          }
        >
          <QueryField
            label="Attribute parameters"
            site={{ kind: "operation", attribute: index }}
            shape={query.shape}
            resourceType={query.resourceType}
            value={operation?.parameters as string | undefined}
            placeholder={
              type === "read"
                ? "Practitioner/{{%principal.user}}"
                : "participant={{%principal.practitioner}}&status=active"
            }
            onChange={(parameters) => updateOperation({ parameters })}
          />
        </Field>
      </div>
      {refused && <p className="mt-2 text-xs text-error">{refused}</p>}
    </div>
  );
}

function ConstraintData({
  path,
  rule,
}: Readonly<{ path: RulePath; rule: AccessPolicyV3Rule }>) {
  const { policy, onChange, readOnly } = usePane();
  const data = rule.data ?? [];
  const setData = (next: AccessPolicyV3RuleData[]) =>
    onChange(updateRule(policy, path, (r) => ({ ...r, data: next })));

  return (
    <Field
      label="Limits what is found to"
      hint="per type; search parameters, with {{ FHIRPath }} over %principal"
    >
      <div className="flex flex-col gap-2">
        {data.map((entry, index) => (
          // The rows have no identity of their own to key on.
          // eslint-disable-next-line react/no-array-index-key
          <div key={index} className="flex flex-wrap items-start gap-2">
            <ResourceTypeInput
              ariaLabel="Constrained resource type"
              value={entry.resourceType as string}
              onChange={(resourceType) =>
                setData(
                  data.map((d, at) =>
                    at === index
                      ? { ...d, resourceType: resourceType as never }
                      : d,
                  ),
                )
              }
            />
            <div className="min-w-0 flex-1 basis-64">
              <QueryField
                label="Constraint search"
                site={{ kind: "data" }}
                shape="Parameters"
                resourceType={entry.resourceType as string}
                value={entry.search as string}
                placeholder="patient={{%principal.careTeams.subject.reference}}"
                onChange={(search) =>
                  setData(
                    data.map((d, at) =>
                      at === index ? { ...d, search: search as never } : d,
                    ),
                  )
                }
              />
            </div>
            {!readOnly && data.length > 1 && (
              <IconButton
                label="Remove this type"
                onClick={() => setData(data.filter((_, at) => at !== index))}
              >
                <TrashIcon className="h-4 w-4" />
              </IconButton>
            )}
          </div>
        ))}
        {!readOnly && (
          <div>
            <AddButton
              onClick={() =>
                setData([...data, { resourceType: "", search: "" } as never])
              }
            >
              Add a type
            </AddButton>
          </div>
        )}
      </div>
    </Field>
  );
}

const KINDS = [
  { value: "decision", label: "Decides" },
  { value: "constraint", label: "Constrains" },
] as const;

function RuleCard({
  path,
  siblings,
}: Readonly<{ path: RulePath; siblings: number }>) {
  const { policy, onChange, readOnly, shown, refusal } = usePane();
  let rule: AccessPolicyV3Rule | undefined;
  let rules = policy.rule;
  for (const index of path) {
    rule = rules?.[index];
    rules = rule?.rule;
  }
  if (!rule) return null;

  const where = pathString(path);
  const index = path[path.length - 1];
  const constraint = (rule.kind as string) === "constraint";
  const deny = (rule.type as string) === "deny";
  const nested = rule.rule ?? [];
  const outcome = shown?.rules[where];
  const refused =
    refusal?.rule && pathString(refusal.rule) === where
      ? refusal.message
      : undefined;
  const unenforced =
    (rule.obligation?.length ?? 0) > 0 || (rule.field?.length ?? 0) > 0;

  const update = (change: (rule: AccessPolicyV3Rule) => AccessPolicyV3Rule) =>
    onChange(updateRule(policy, path, change));
  const setExpression = (key: "target" | "condition", expression: string) =>
    update((r) =>
      setOrRemove(
        r,
        key,
        expression.trim() === "" ? undefined : ({ expression } as never),
      ),
    );
  const setKind = (kind: "decision" | "constraint") =>
    update((r) => {
      const next = { ...r, kind: kind as never };
      if (kind === "constraint") {
        delete next.condition;
        delete next.rule;
        delete next.combining;
        next.data = r.data?.length ? r.data : newConstraintRule().data;
      } else {
        delete next.data;
      }
      return next;
    });

  return (
    <div
      className={classNames("rounded-md border bg-surface", {
        "border-line": !refused,
        "border-error": refused,
      })}
    >
      <div className="flex flex-col gap-2 border-b border-line px-3 py-2">
        <div className="flex items-center gap-2">
          <TextInput
            aria-label="Rule name"
            value={(rule.name as string) ?? ""}
            placeholder={ruleTitle(rule)}
            disabled={readOnly}
            onChange={(event) =>
              update((r) => setOrRemove(r, "name", event.target.value as never))
            }
            className="min-w-0 flex-1 font-medium"
          />
          {shown && (
            <DecisionBadge
              decision={outcome?.decision ?? "not-evaluated"}
              title={
                outcome
                  ? outcome.reason
                  : "A rule before it settled the result, so this one was not evaluated"
              }
            />
          )}
          {!readOnly && (
            <div className="flex shrink-0 items-center">
              <IconButton
                label="Move rule up"
                disabled={index === 0}
                onClick={() => onChange(moveRule(policy, path, -1))}
              >
                <ArrowUpIcon className="h-4 w-4" />
              </IconButton>
              <IconButton
                label="Move rule down"
                disabled={index === siblings - 1}
                onClick={() => onChange(moveRule(policy, path, 1))}
              >
                <ArrowDownIcon className="h-4 w-4" />
              </IconButton>
              <IconButton
                label="Remove rule"
                onClick={() => onChange(removeRule(policy, path))}
              >
                <TrashIcon className="h-4 w-4" />
              </IconButton>
            </div>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Segmented
            ariaLabel="What the rule does"
            value={constraint ? "constraint" : "decision"}
            options={KINDS}
            disabled={readOnly}
            onChange={setKind}
          />
          {constraint || nested.length === 0 ? (
            <Segmented
              ariaLabel={
                constraint ? "Show or hide what matches" : "Permit or deny"
              }
              value={deny ? "deny" : "permit"}
              options={
                constraint
                  ? [
                      { value: "permit", label: "Only these", tone: "permit" },
                      { value: "deny", label: "Never these", tone: "deny" },
                    ]
                  : [
                      { value: "permit", label: "Permit", tone: "permit" },
                      { value: "deny", label: "Deny", tone: "deny" },
                    ]
              }
              disabled={readOnly}
              onChange={(type) =>
                update((r) => ({ ...r, type: type as never }))
              }
            />
          ) : (
            <span className="text-xs text-ink-muted">
              decided by its nested rules
            </span>
          )}
          {constraint && (
            <span className="text-xs text-ink-muted">
              {deny
                ? "what matches is never found"
                : "only what matches is found"}
            </span>
          )}
        </div>
      </div>

      <div className="flex flex-col gap-3 px-3 py-3">
        {shown && outcome?.reason && (
          <p className="text-xs text-ink-muted">
            For this check: {outcome.reason}.
          </p>
        )}
        <ExpressionField
          label="Applies when"
          hint={
            rule.target
              ? "FHIRPath over %request and %principal"
              : "left empty, the rule applies to every request"
          }
          site={{ kind: "target" }}
          value={rule.target?.expression as string | undefined}
          placeholder="Every request"
          onChange={(expression) => setExpression("target", expression)}
        />

        {constraint ? (
          <ConstraintData path={path} rule={rule} />
        ) : (
          <>
            <ExpressionField
              label="And only if"
              hint="optional; may also read request attributes such as %target"
              site={{ kind: "condition" }}
              value={rule.condition?.expression as string | undefined}
              placeholder="No condition"
              onChange={(expression) => setExpression("condition", expression)}
            />
            <div className="flex flex-col gap-2">
              {nested.length > 0 && (
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-xs font-medium text-ink-body">
                    Decided by its nested rules, combined
                  </span>
                  <CombiningChoice
                    value={rule.combining as string | undefined}
                    onChange={(combining) =>
                      update((r) => ({ ...r, combining: combining as never }))
                    }
                  />
                </div>
              )}
              {nested.length > 0 && (
                <div className="flex flex-col gap-2 border-l-2 border-line pl-3">
                  {nested.map((_, at) => (
                    // A rule's path is its identity here.
                    // eslint-disable-next-line react/no-array-index-key
                    <RuleCard
                      key={at}
                      path={[...path, at]}
                      siblings={nested.length}
                    />
                  ))}
                </div>
              )}
              {!readOnly && (
                <div>
                  <AddButton
                    onClick={() =>
                      onChange(
                        addRule(
                          nested.length === 0 && !rule.combining
                            ? updateRule(policy, path, (r) => ({
                                ...r,
                                combining: "deny-overrides" as never,
                              }))
                            : policy,
                          path,
                          newDecisionRule(),
                        ),
                      )
                    }
                  >
                    Add a nested rule
                  </AddButton>
                </div>
              )}
            </div>
          </>
        )}

        {unenforced && (
          <Note tone="warning">
            This rule carries obligations or field handling, which the server
            does not enforce yet: a request it permits with an obligation is
            refused. They are edited in the JSON view.
          </Note>
        )}
        {refused && <p className="text-xs text-error">{refused}</p>}
      </div>
    </div>
  );
}

function CombiningChoice({
  value,
  onChange,
}: Readonly<{
  value: string | undefined;
  onChange: (value: Combining) => void;
}>) {
  const { readOnly } = usePane();
  return (
    <Choice
      ariaLabel="How rule decisions combine"
      value={(value ?? "deny-overrides") as Combining}
      options={COMBINING.map((c) => ({ value: c.code, label: c.label }))}
      disabled={readOnly}
      onChange={onChange}
    />
  );
}

/** The policy pane. `context` carries the policy and everything drawn onto it. */
export function PolicyPane({
  context,
}: Readonly<{ context: PolicyPaneContext }>) {
  const { policy, onChange, readOnly, resourceTypes, refusal } = context;
  const rules = policy.rule ?? [];
  const attributes = policy.attribute ?? [];
  const combining = COMBINING.find(
    (c) => c.code === ((policy.combining as string) ?? "deny-overrides"),
  );
  // A refusal that names neither a rule nor an attribute is about the policy.
  const general =
    refusal && !refusal.rule && refusal.attribute === undefined
      ? refusal.message
      : undefined;

  return (
    <Context.Provider value={context}>
      <datalist id={RESOURCE_TYPES_LIST}>
        {resourceTypes.map((type) => (
          <option key={type} value={type} />
        ))}
      </datalist>
      <div className="flex flex-col gap-6">
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field label="Name">
            <TextInput
              className="w-full"
              aria-label="Policy name"
              value={(policy.name as string) ?? ""}
              disabled={readOnly}
              onChange={(event) =>
                onChange(
                  setOrRemove(policy, "name", event.target.value as never),
                )
              }
            />
          </Field>
          <Field label="Description">
            <TextInput
              className="w-full"
              aria-label="Policy description"
              value={(policy.description as string) ?? ""}
              disabled={readOnly}
              onChange={(event) =>
                onChange(
                  setOrRemove(
                    policy,
                    "description",
                    event.target.value as never,
                  ),
                )
              }
            />
          </Field>
        </div>

        {general && <Note tone="error">{general}</Note>}

        <Section
          title="Rules"
          description={
            <>
              A rule that decides permits or denies the requests it applies to;
              one that constrains narrows what searches return. Combined:{" "}
              {combining?.description ?? ""}
            </>
          }
          actions={
            <CombiningChoice
              value={policy.combining as string | undefined}
              onChange={(next) =>
                onChange({ ...policy, combining: next as never })
              }
            />
          }
        >
          {rules.length === 0 && (
            <Note>
              With no rules the policy grants nothing. Add a rule, or start from
              a common shape below.
            </Note>
          )}
          <div className="flex flex-col gap-3">
            {rules.map((_, index) => (
              // A rule's path is its identity here.
              // eslint-disable-next-line react/no-array-index-key
              <RuleCard key={index} path={[index]} siblings={rules.length} />
            ))}
          </div>
          {!readOnly && (
            <div className="flex flex-wrap items-center gap-2">
              <AddButton
                onClick={() => onChange(addRule(policy, [], newDecisionRule()))}
              >
                Add a rule
              </AddButton>
              <AddButton
                onClick={() =>
                  onChange(addRule(policy, [], newConstraintRule()))
                }
              >
                Add a constraint
              </AddButton>
              <span className="text-xs text-ink-muted">or start from:</span>
              {STARTERS.map((starter) => (
                <AddButton
                  key={starter.id}
                  title={starter.description}
                  onClick={() => onChange(starter.apply(policy))}
                >
                  {starter.label}
                </AddButton>
              ))}
            </div>
          )}
        </Section>

        <Section
          title="Attributes"
          description="What the policy looks up for its rules to read: about the caller once (their care teams, say), or about each request."
          actions={
            !readOnly && (
              <AddButton
                onClick={() =>
                  onChange({
                    ...policy,
                    attribute: [...attributes, newAttribute(policy)],
                  })
                }
              >
                Add an attribute
              </AddButton>
            )
          }
        >
          {attributes.length === 0 ? (
            <p className="text-xs text-ink-muted">
              None. Rules can still read %request, %principal.user and
              %principal.practitioner, and in a condition %target.
            </p>
          ) : (
            <div className="flex flex-col gap-3">
              {attributes.map((_, index) => (
                // An attribute's position is its identity while its name is edited.
                // eslint-disable-next-line react/no-array-index-key
                <AttributeCard key={index} index={index} />
              ))}
            </div>
          )}
        </Section>
      </div>
    </Context.Provider>
  );
}
