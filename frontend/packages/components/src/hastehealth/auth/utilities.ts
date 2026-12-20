const CODE_REGEX = /[?&]code=[^&]+/;
const STATE_REGEX = /[?&]state=[^&]+/;
const ERROR_REGEX = /[?&]error=[^&]+/;

export const hasAuthQueryParams = (
  searchParams = window.location.search,
): boolean =>
  (CODE_REGEX.test(searchParams) && STATE_REGEX.test(searchParams)) ||
  ERROR_REGEX.test(searchParams);

/**
 * The error a sign-in callback shows. Its text comes from the URL only when
 * the URL answers the sign-in this browser started, which its `state` shows:
 * anyone can write a link that carries an error.
 * @param parameters The callback's query parameters.
 * @param storedState The state kept when the sign-in started, if any.
 * @returns The error to show.
 */
export function callbackError(
  parameters: Record<string, string>,
  storedState: string | null,
): {
  error: string;
  error_description: string;
  error_uri?: string;
  state?: string;
} {
  return storedState && parameters.state === storedState
    ? {
        error: parameters.error,
        error_description:
          parameters.error_description ?? "Authentication failed",
        error_uri: parameters.error_uri,
        state: parameters.state,
      }
    : {
        error: "authentication_failed",
        error_description: "Authentication failed",
      };
}

/**
 * https://tools.ietf.org/html/rfc4648#section-5
 * @param string String to encode for URI
 * @returns Encoded string.
 */
function base64URIEncode(string: string) {
  return btoa(string)
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/={1,2}$/, "");
}

export function conditionalAddTenant(path: string, tenant?: string) {
  if (tenant) {
    return `/w/${tenant}${path}`;
  }
  return path;
}

function dec2hex(dec: number) {
  return dec.toString(16).padStart(2, "0");
}

export function generateRandomString(len: number) {
  const arr = new Uint8Array((len || 40) / 2);
  window.crypto.getRandomValues(arr);
  return Array.from(arr, dec2hex).join("");
}

export async function sha256(value: string): Promise<string> {
  const encoder = new TextEncoder();
  const data = encoder.encode(value);
  const hash = await window.crypto.subtle.digest("SHA-256", data);

  return base64URIEncode(
    String.fromCharCode.apply(
      null,
      new Uint8Array(hash) as unknown as number[],
    ),
  );
}
