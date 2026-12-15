import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { callbackError } from "./utilities.ts";

describe("callbackError", () => {
  const fromUrl = {
    error: "access_denied",
    error_description: "The user declined.",
    error_uri: "https://example.org/why",
    state: "s1",
  };
  const fixed = {
    error: "authentication_failed",
    error_description: "Authentication failed",
  };

  test("shows the URL's text when its state is the stored one", () => {
    assert.deepEqual(callbackError(fromUrl, "s1"), fromUrl);
    assert.equal(
      callbackError({ error: "server_error", state: "s1" }, "s1")
        .error_description,
      "Authentication failed",
    );
  });

  test("shows a fixed message for any other URL", () => {
    assert.deepEqual(callbackError(fromUrl, "s2"), fixed);
    assert.deepEqual(callbackError(fromUrl, null), fixed);
    assert.deepEqual(callbackError({ ...fromUrl, state: "" }, ""), fixed);
    assert.deepEqual(callbackError({ error: "x" }, null), fixed);
  });
});
