import { FHIR_VERSION, fhirVersion } from "@haste-health/fhir-types/versions";
import { parseJwt } from "@haste-health/jwt/token";
import { CUSTOM_CLAIMS, ProjectId, TenantId } from "@haste-health/jwt/types";

import type {
  AccessTokenResponse,
  HasteHealthContextState,
} from "./HasteHealthContext";
import { conditionalAddTenant } from "./utilities";

export type OIDC_WELL_KNOWN = {
  issuer: string;
  userinfo_endpoint: string;
  token_endpoint: string;
  authorization_endpoint: string;
  jwks_uri: string;
  response_types_supported: string[];
  token_endpoint_auth_methods_supported?: string[];
  subject_types_supported?: string[];
};

type SUCCESS_ACTION = {
  type: "ON_SUCCESS";
  well_known_uri: string;
  well_known: OIDC_WELL_KNOWN;
  domain: string;
  tenant?: TenantId;
  project?: ProjectId;
  clientId: string;
  payload: AccessTokenResponse;
  reAuthenticate: (context: HasteHealthContextState) => void;
};

type REFRESH_ACTION = {
  type: "ON_REFRESH";
  payload: AccessTokenResponse;
};

type ERROR_ACTION = {
  type: "ON_ERROR";
  error: string;
  error_description: string;
  error_uri?: string;
  state?: string;
};

type LOADING_ACTION = {
  type: "SET_LOADING";
  loading: boolean;
};

type ACTION = SUCCESS_ACTION | ERROR_ACTION | LOADING_ACTION | REFRESH_ACTION;

/** The FHIR version of the project an access token was issued for. */
function projectFHIRVersion(
  payload: AccessTokenResponse,
): FHIR_VERSION | undefined {
  try {
    return fhirVersion(
      parseJwt(payload.access_token)[CUSTOM_CLAIMS.FHIR_VERSION],
    );
  } catch {
    // Not a token this build can read.
    return undefined;
  }
}

export function HasteHealthReducer(
  state: HasteHealthContextState,
  action: ACTION,
): HasteHealthContextState {
  switch (action.type) {
    case "SET_LOADING": {
      return { ...state, loading: action.loading };
    }
    case "ON_ERROR": {
      return {
        ...state,
        error: {
          code: action.error,
          description: action.error_description,
          uri: action.error_uri,
          state: action.state,
        },
      };
    }
    case "ON_REFRESH": {
      const user = parseJwt(action.payload.id_token);
      return {
        ...state,
        user,
        fhirVersion: projectFHIRVersion(action.payload),
        payload: action.payload,
      };
    }

    case "ON_SUCCESS": {
      const user = parseJwt(action.payload.id_token);
      const rootURL = new URL(
        `/w/${action.tenant ? action.tenant : user[CUSTOM_CLAIMS.TENANT]}/${
          action.project
        }/api/v1/fhir`,
        action.domain,
      ).toString();

      return {
        ...state,
        rootURL,
        tenant: action.tenant,
        project: action.project,
        fhirVersion: projectFHIRVersion(action.payload),
        isAuthenticated: true,
        well_known_uri: action.well_known_uri,
        well_known: action.well_known,
        payload: action.payload,
        user,
        logout: (redirect: string) => {
          const url = new URL(
            conditionalAddTenant(
              `/${action.project}/api/v1/oidc/interactions/logout?client_id=${action.clientId}&redirect_uri=${redirect}`,
              action.tenant,
            ),
            action.domain,
          );

          window.location.replace(url);
        },
        reAuthenticate: action.reAuthenticate,
      };
    }
    default: {
      // @ts-ignore
      throw new Error(`Unhandled action type: ${action.type}`);
    }
  }
}
