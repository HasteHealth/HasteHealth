/**
 * Views for an AccessPolicyV2: what it permits, whether the server agrees,
 * and what the policy is assigned to.
 */
import React from "react";

import { AccessPolicyV2, Resource } from "@haste-health/fhir-types/r4/types";

import AccessPolicyAssignments from "../../../ResourceEditor/AccessPolicyAssignments";
import { registerResourceViews } from "../../registry";
import { ChecksState, ChecksView } from "./ChecksView";
import { PermissionsView } from "./PermissionsView";

/** Key a run of the checks is stored under; see `viewState` on the registry. */
const CHECKS_KEY = "policy-checks";

registerResourceViews("AccessPolicyV2", {
  views: ({
    resource,
    saved,
    dirty,
    readOnly,
    onChange,
    viewState,
    onViewStateChange,
  }) => [
    {
      id: "permissions",
      title: "Permissions",
      content: (
        <PermissionsView
          policy={resource as AccessPolicyV2}
          readOnly={readOnly}
          onChange={onChange}
        />
      ),
    },
    // The server checks the stored policy, and assignments are separate
    // resources pointing at its id, so neither has anything to show until
    // the policy exists.
    ...(saved
      ? [
          {
            id: "checks",
            title: "Check",
            content: (
              <ChecksView
                policy={resource as AccessPolicyV2}
                dirty={dirty}
                state={viewState[CHECKS_KEY] as ChecksState | undefined}
                onStateChange={(update) =>
                  onViewStateChange(CHECKS_KEY, (current) =>
                    update(current as ChecksState | undefined),
                  )
                }
              />
            ),
          },
          {
            id: "assignments",
            title: "Assignments",
            content: (
              <AccessPolicyAssignments
                policy={resource as AccessPolicyV2}
                // The panel hands views a plain setter; this component wants a
                // React state dispatch, so resolve an updater against the
                // resource we already hold.
                onChange={(next) =>
                  onChange(
                    (typeof next === "function"
                      ? (next as (p: Resource | undefined) => Resource)(
                          resource,
                        )
                      : next) as Resource,
                  )
                }
              />
            ),
          },
        ]
      : []),
  ],
});
