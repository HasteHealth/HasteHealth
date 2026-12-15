// A ClientApplication's secret: stored as a hash, never shown, and good only
// for the client it was set on. An IdentityProvider's secret is never shown
// either, and no search parameter finds it. Each test writes or deletes a client the ways
// a FHIR API caller can, then checks which secrets still authenticate it: at
// the token endpoint, and through Basic auth, which caches the token it mints.
// A client deleted, and one written again with the same id, never takes the
// old secret, however it is deleted and whatever the new write sends back.
//
// Run against a running server (test_e2e_base.yml), as the admin client the
// workflow creates. Every client the suite writes has an id of its own, and
// is deleted afterwards.
//   node --test .github/scripts/client_secrets.test.mjs
//
// env: ADMIN_CLIENT_ID (testing), ADMIN_CLIENT_SECRET (testing),
//      TENANT (my-health), PROJECT (system), HASTE_API_URI (http://localhost:3000)
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { after, before, describe, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

const {
  ADMIN_CLIENT_ID = "testing",
  ADMIN_CLIENT_SECRET = "testing",
  TENANT = "my-health",
  PROJECT = "system",
  HASTE_API_URI = "http://localhost:3000",
} = process.env;

const fhirBase = `${HASTE_API_URI}/w/${TENANT}/${PROJECT}/api/v1/fhir/r4`;
const DATA_ABSENT_REASON = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";
const SECRET_SET_AT = "https://haste.health/fhir/StructureDefinition/secret-set-at";

let tokenEndpoint;
let adminToken;
// What the suite wrote, to delete afterwards: [resourceType, id].
const written = [];

before(async () => {
  const response = await fetch(`${fhirBase}/.well-known/smart-configuration`);
  assert.equal(response.status, 200);
  tokenEndpoint = (await response.json()).token_endpoint;

  const { status, body } = await requestToken(ADMIN_CLIENT_ID, ADMIN_CLIENT_SECRET);
  assert.equal(status, 200, JSON.stringify(body));
  adminToken = body.access_token;
});

after(async () => {
  for (const [resourceType, id] of written.toReversed()) {
    await fhir("DELETE", `${resourceType}/${id}`);
  }
});

describe("A client's secret", () => {
  test("is stored as a hash and shown only as set, and when", async () => {
    const id = newId("shown");
    const { body: stored } = await put(id, client(id, "first-secret"));

    const reads = [
      stored,
      (await fhir("GET", `ClientApplication/${id}`)).body,
      (await fhir("GET", `ClientApplication/${id}/_history/${stored.meta.versionId}`)).body,
      ...(await fhir("GET", `ClientApplication/${id}/_history`)).body.entry.map((e) => e.resource),
    ];
    for (const read of reads) {
      assert.equal(read.secret, undefined, JSON.stringify(read));
      assert.ok(isMasked(read._secret), JSON.stringify(read._secret));
      assert.ok(setAt(read._secret), JSON.stringify(read._secret));
    }
    assert.ok(!JSON.stringify(reads).includes("first-secret"));

    await accepted(id, "first-secret");
    await refused(id, "second-secret");
    await refused(id, "");
  });

  test("is kept when the client is written back as it was read", async () => {
    const id = newId("kept");
    await put(id, client(id, "kept-secret"));
    const { body: read } = await fhir("GET", `ClientApplication/${id}`);

    const { body: rewritten } = await put(id, { ...read, name: "Renamed" });

    assert.equal(setAt(rewritten._secret), setAt(read._secret));
    await accepted(id, "kept-secret");
  });

  test("is replaced by a new one, and the old one stops working", async () => {
    const id = newId("replaced");
    await put(id, client(id, "old-secret"));
    await accepted(id, "old-secret"); // and a Basic-auth token is cached for it

    await put(id, client(id, "new-secret"));

    await refused(id, "old-secret");
    await accepted(id, "new-secret");
  });

  test("is removed by a write without one", async () => {
    const id = newId("removed");
    await put(id, client(id, "removed-secret"));
    await accepted(id, "removed-secret");

    const { body } = await put(id, client(id));

    assert.equal(body._secret, undefined);
    await refused(id, "removed-secret");
  });

  test("is set, kept and removed by a patch, which cannot read it", async () => {
    const id = newId("patched");
    await put(id, client(id, "patched-secret"));

    // A patch that leaves the secret alone keeps it.
    await patch(id, [{ op: "replace", path: "/name", value: "Patched" }]);
    await accepted(id, "patched-secret");

    // What the caller was shown is all a patch can test or copy.
    const test = await fhir(
      "PATCH",
      `ClientApplication/${id}`,
      [{ op: "test", path: "/secret", value: "patched-secret" }],
      { "Content-Type": "application/json-patch+json" },
    );
    assert.ok(test.status >= 400, `a test of the secret answered ${test.status}`);

    await patch(id, [{ op: "add", path: "/secret", value: "patched-again" }]);
    await refused(id, "patched-secret");
    await accepted(id, "patched-again");

    await patch(id, [{ op: "remove", path: "/_secret" }]);
    await refused(id, "patched-again");
  });

  test("is kept by a conditional update only when it names the client", async () => {
    const id = newId("conditional");
    const { body: stored } = await put(id, client(id, "conditional-secret"));
    await indexed(stored);
    const { id: _, meta: __, ...withoutId } = stored;

    const { status } = await fhir("PUT", `ClientApplication?_id=${id}`, withoutId);

    assert.equal(status, 400);
    await accepted(id, "conditional-secret");
  });
});

// Each way a client is deleted, as the delete it sends.
const deletes = {
  "an instance delete": (id) => fhir("DELETE", `ClientApplication/${id}`),
  "a conditional delete": (id) => fhir("DELETE", `ClientApplication?_id=${id}`),
  "a system delete": (id) => fhir("DELETE", `?_id=${id}`),
  "a transaction": (id) => fhir("POST", "", bundle("transaction", id)),
  "a batch": (id) => fhir("POST", "", bundle("batch", id)),
};

describe("A deleted client's secret", () => {
  for (const [how, remove] of Object.entries(deletes)) {
    test(`stops working after ${how}, and a client written again with its id never takes it`, async () => {
      const id = newId("deleted");
      const { body: stored } = await put(id, client(id, "deleted-secret"));
      await accepted(id, "deleted-secret"); // a Basic-auth token is cached for it
      await indexed(stored);

      const { status, body } = await remove(id);
      assert.ok(status < 300, `${how} answered ${status}: ${JSON.stringify(body)}`);
      const { status: read } = await fhir("GET", `ClientApplication/${id}`);
      assert.ok(read >= 400, `the deleted client reads as ${read}`);
      await refused(id, "deleted-secret");

      // Written again as it was read, its masked secret sent back: there is
      // no live client to keep a secret from, so it has none.
      const { body: again } = await put(id, asRead(stored));
      assert.equal(again._secret, undefined, JSON.stringify(again));
      await refused(id, "deleted-secret");

      // Patching it does not bring the secret back either.
      await patch(id, [{ op: "replace", path: "/name", value: "Again" }]);
      await refused(id, "deleted-secret");

      // A new secret is the only one that works.
      await put(id, client(id, "new-secret"));
      await refused(id, "deleted-secret");
      await accepted(id, "new-secret");
    });
  }

  test("does not come back with a patch of the deleted client", async () => {
    const id = newId("patch-deleted");
    await put(id, client(id, "deleted-secret"));
    await fhir("DELETE", `ClientApplication/${id}`);

    const { status } = await fhir(
      "PATCH",
      `ClientApplication/${id}`,
      [{ op: "replace", path: "/name", value: "Back" }],
      { "Content-Type": "application/json-patch+json" },
    );

    assert.ok(status >= 400, `a patch of a deleted client answered ${status}`);
    await refused(id, "deleted-secret");
  });

  test("does not come back when a transaction writes the client again as it was read", async () => {
    const id = newId("transaction-again");
    const { body: stored } = await put(id, client(id, "deleted-secret"));
    await accepted(id, "deleted-secret");

    // The client is deleted, then a transaction writes it back as it was read.
    await fhir("DELETE", `ClientApplication/${id}`);
    const { status, body } = await fhir("POST", "", {
      resourceType: "Bundle",
      type: "transaction",
      entry: [
        { resource: asRead(stored), request: { method: "PUT", url: `ClientApplication/${id}` } },
      ],
    });

    assert.equal(status, 200, JSON.stringify(body));
    await refused(id, "deleted-secret");
  });
});

describe("An identity provider's secret", () => {
  test("is shown masked, and no search parameter finds it", async () => {
    // Two parameters of the project's own: one on the secret, and one on the
    // client id beside it, which shows when the provider is indexed.
    const parameter = (name, expression) => ({
      resourceType: "SearchParameter",
      id: newId(name, "SearchParameter"),
      url: `https://example.org/SearchParameter/${name}`,
      name,
      status: "active",
      description: "Client secrets test parameter",
      code: name,
      base: ["IdentityProvider"],
      type: "token",
      expression,
    });
    const bySecret = parameter(`idp-secret-${randomBytes(4).toString("hex")}`, "IdentityProvider.oidc.client.secret");
    const byClient = parameter(`idp-client-${randomBytes(4).toString("hex")}`, "IdentityProvider.oidc.client.clientId");
    for (const searchParameter of [bySecret, byClient]) {
      const { status, body } = await fhir("PUT", `SearchParameter/${searchParameter.id}`, searchParameter);
      assert.ok([200, 201].includes(status), JSON.stringify(body));
    }
    await until(async () => (await fhir("GET", `IdentityProvider?${byClient.code}=none`)).status === 200);

    const id = newId("idp", "IdentityProvider");
    const clientId = `client-${id}`;
    const secret = `secret-${id}`;
    const { status, body: stored } = await fhir("PUT", `IdentityProvider/${id}`, {
      resourceType: "IdentityProvider",
      id,
      name: "Client secrets test provider",
      status: "active",
      accessType: "oidc",
      oidc: {
        authorization_endpoint: "https://idp.example/authorize",
        token_endpoint: "https://idp.example/token",
        client: { clientId, secret },
      },
    });
    assert.ok([200, 201].includes(status), JSON.stringify(stored));

    const { body: read } = await fhir("GET", `IdentityProvider/${id}`);
    for (const shown of [stored, read]) {
      assert.equal(shown.oidc.client.secret, undefined, JSON.stringify(shown));
      assert.ok(isMasked(shown.oidc.client._secret), JSON.stringify(shown));
    }

    const found = async (code, value) =>
      ((await fhir("GET", `IdentityProvider?${code}=${value}`)).body.entry ?? []).map(
        (entry) => entry.resource.id,
      );
    await until(async () => (await found(byClient.code, clientId)).includes(id));
    assert.deepEqual(await found(bySecret.code, secret), []);
  });
});

// Waits up to a minute for `condition`.
async function until(condition) {
  for (const deadline = Date.now() + 60_000; Date.now() < deadline; await sleep(200)) {
    if (await condition()) return;
  }
  throw new Error("timed out");
}

function newId(name, resourceType = "ClientApplication") {
  const id = `client-secrets-${name}-${randomBytes(4).toString("hex")}`;
  written.push([resourceType, id]);
  return id;
}

// `resource` as a caller sends back what it read: its masked secret and
// `secret-set-at` included, without the meta the server sets.
function asRead({ meta: _, ...resource }) {
  return resource;
}

function client(id, secret) {
  return {
    resourceType: "ClientApplication",
    id,
    name: "Client secrets test client",
    grantType: ["client_credentials", "basic_auth"],
    responseTypes: "token",
    scope: "system/*.rs",
    ...(secret === undefined ? {} : { secret }),
  };
}

function bundle(type, id) {
  return {
    resourceType: "Bundle",
    type,
    entry: [{ request: { method: "DELETE", url: `ClientApplication/${id}` } }],
  };
}

function isMasked(element) {
  return element?.extension?.some(
    (extension) => extension.url === DATA_ABSENT_REASON && extension.valueCode === "masked",
  );
}

function setAt(element) {
  return element?.extension?.find((extension) => extension.url === SECRET_SET_AT)?.valueInstant;
}

async function put(id, resource) {
  const response = await fhir("PUT", `ClientApplication/${id}`, resource);
  assert.ok([200, 201].includes(response.status), JSON.stringify(response.body));
  return response;
}

async function patch(id, operations) {
  const response = await fhir("PATCH", `ClientApplication/${id}`, operations, {
    "Content-Type": "application/json-patch+json",
  });
  assert.equal(response.status, 200, JSON.stringify(response.body));
  return response;
}

// Waits until a search finds `resource` as it was written: a conditional or
// system delete finds what it deletes by search.
async function indexed({ resourceType, id, meta }) {
  for (const deadline = Date.now() + 60_000; Date.now() < deadline; await sleep(200)) {
    const { body } = await fhir("GET", `${resourceType}?_id=${id}`);
    if (body.entry?.some((entry) => entry.resource.meta.versionId === meta.versionId)) return;
  }
  throw new Error(`${resourceType}/${id} was not indexed within a minute`);
}

// `secret` authenticates client `id`: at the token endpoint, sent in the body
// and in a Basic header, and as Basic auth on the FHIR API.
async function accepted(id, secret) {
  for (const how of ["post", "basic"]) {
    const { status, body } = await requestToken(id, secret, how);
    assert.equal(status, 200, `${how}: ${JSON.stringify(body)}`);
    assert.ok(body.access_token);
  }
  const status = await basicAuthStatus(id, secret);
  assert.notEqual(status, 401, "Basic auth refused");
}

// `secret` authenticates client `id` nowhere.
async function refused(id, secret) {
  for (const how of ["post", "basic"]) {
    const { status, body } = await requestToken(id, secret, how);
    assert.notEqual(status, 200, `${how}: ${JSON.stringify(body)}`);
    assert.equal(body?.error, "invalid_client", `${how}: ${JSON.stringify(body)}`);
  }
  assert.equal(await basicAuthStatus(id, secret), 401, "Basic auth accepted");
}

async function requestToken(id, secret, how = "post") {
  const form = new URLSearchParams({ grant_type: "client_credentials" });
  const headers = { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/json" };
  if (how === "basic") {
    headers.Authorization = basic(id, secret);
  } else {
    form.set("client_id", id);
    form.set("client_secret", secret);
  }
  const response = await fetch(tokenEndpoint, { method: "POST", headers, body: form });
  return { status: response.status, body: await json(response) };
}

async function basicAuthStatus(id, secret) {
  const response = await fetch(`${fhirBase}/Patient?_count=1`, {
    headers: { Authorization: basic(id, secret), Accept: "application/fhir+json" },
  });
  await response.arrayBuffer();
  return response.status;
}

function basic(id, secret) {
  return `Basic ${Buffer.from(`${encodeURIComponent(id)}:${encodeURIComponent(secret)}`).toString("base64")}`;
}

async function fhir(method, path, body, headers = {}) {
  const url = !path || path.startsWith("?") ? `${fhirBase}${path ?? ""}` : `${fhirBase}/${path}`;
  const response = await fetch(url, {
    method,
    headers: {
      Authorization: `Bearer ${adminToken}`,
      Accept: "application/fhir+json",
      ...(body === undefined ? {} : { "Content-Type": "application/fhir+json" }),
      ...headers,
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: response.status, body: await json(response) };
}

async function json(response) {
  const text = await response.text();
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}
