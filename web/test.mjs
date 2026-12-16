// node --test web/test.mjs: sign-in, tenant isolation, invitations and save conflicts against a real SQLite.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { onRequest } from "./functions/api/[[path]].js";

const ORIGIN = "https://voltcad.test";
const b64 = (v) => Buffer.from(JSON.stringify(v)).toString("base64url");

/** D1 on Node's own SQLite: only what functions/api uses. */
function openDb() {
  const sql = new DatabaseSync(":memory:");
  sql.exec(readFileSync(new URL("migrations/0001_start.sql", import.meta.url), "utf8"));
  const prepare = (text, args = []) => {
    const all = () => ({ results: sql.prepare(text).all(...args).map((r) => ({ ...r })) });
    const run = () => ({ meta: { changes: Number(sql.prepare(text).run(...args).changes) } });
    return {
      bind: (...a) => prepare(text, a),
      first: async (column) => {
        const row = all().results[0];
        return row ? (column ? row[column] : row) : null;
      },
      all: async () => all(),
      run: async () => run(),
      batched: () => (/^\s*SELECT/.test(text) ? all() : run()),
    };
  };
  return { prepare, batch: async (list) => list.map((s) => s.batched()) };
}

function server() {
  const env = { DB: openDb(), GOOGLE_CLIENT_ID: "client", GOOGLE_CLIENT_SECRET: "secret" };
  const call = (method, path, { cookie = "", body, headers = {} } = {}) =>
    onRequest({ env, request: new Request(`${ORIGIN}/api${path}`, { method, body, headers: { cookie, origin: ORIGIN, ...headers } }) });

  /** Sign in as `email`; `claims` changes what Google answers. Returns the callback's response. */
  async function callback(email, claims = {}, state) {
    const start = await call("GET", "/login");
    const google = new URL(start.headers.get("location")).searchParams;
    const real = globalThis.fetch;
    globalThis.fetch = async () =>
      Response.json({ id_token: `h.${b64({ iss: "https://accounts.google.com", aud: "client", sub: email, email, email_verified: true, name: email.split("@")[0], nonce: google.get("nonce"), exp: Date.now() / 1000 + 60, ...claims })}.s` });
    try {
      return await call("GET", `/callback?code=x&state=${state ?? google.get("state")}`, { cookie: start.headers.get("set-cookie").split(";")[0] });
    } finally {
      globalThis.fetch = real;
    }
  }
  async function person(email) {
    const cookie = (await callback(email)).headers.getSetCookie()[0].split(";")[0];
    const scope = async () => {
      const me = await (await call("GET", "/me", { cookie })).json();
      return `${me.user?.id}:${me.workspace?.id}`;
    };
    const as = async (method, path, body, headers = {}) => {
      const r = await call(method, path, { cookie, body: typeof body === "object" ? JSON.stringify(body) : body, headers: { "x-voltcad-scope": await scope(), ...headers } });
      const v = await r.json();
      return { ...(Array.isArray(v) ? { list: v } : v), status: r.status };
    };
    as.save = (id, data, rev) => as("PUT", `/projects/${id}`, data, { "x-voltcad-rev": String(rev), "x-voltcad-name": encodeURIComponent("Pompa Ω") });
    return as;
  }
  return { call, callback, person };
}

test("sign-in checks the answer and the state", async () => {
  const { call, callback } = server();
  assert.equal((await call("GET", "/projects")).status, 401);
  assert.equal((await call("GET", "/projects", { cookie: "__Host-session=guess" })).status, 401);
  assert.equal((await callback("a@x.id", {}, "forged")).status, 400);
  assert.equal((await callback("a@x.id", { nonce: "other" })).status, 400);
  assert.equal((await callback("a@x.id", { aud: "other" })).status, 400);
  assert.equal((await callback("a@x.id", { exp: 1 })).status, 400);
  assert.equal((await callback("a@x.id", { email_verified: false })).status, 403);
  const ok = await callback("a@x.id");
  assert.equal(ok.status, 302);
  assert.match(ok.headers.getSetCookie()[0], /^__Host-session=.{43}; .*HttpOnly; Secure; SameSite=Lax$/);
});

test("a workspace never sees another one's projects", async () => {
  const { person } = server();
  const [a, b] = [await person("a@x.id"), await person("b@x.id")];
  const id = crypto.randomUUID();
  assert.equal((await a.save(id, "{}", 0)).rev, 1);
  assert.equal((await a("GET", "/projects")).list[0].name, "Pompa Ω");
  assert.equal((await b("GET", "/projects")).list.length, 0);
  assert.equal((await b("GET", `/projects/${id}`)).status, 404);
  assert.equal((await b.save(id, "stolen", 0)).status, 409);
  assert.equal((await b.save(id, "stolen", 1)).status, 409);
  await b("DELETE", `/projects/${id}`);
  assert.equal((await a("GET", `/projects/${id}`)).data, "{}");
  const other = (await a("GET", "/me")).workspace.id;
  assert.equal((await b("POST", `/switch/${other}`)).status, 404);
  assert.equal((await b("POST", `/join/${other}`)).status, 404);
});

test("invited people share projects until they are removed", async () => {
  const { person } = server();
  const [a, b] = [await person("a@x.id"), await person("b@x.id")];
  const ws = (await a("GET", "/me")).workspace.id;
  assert.equal((await a("POST", "/invites", { email: "nope" })).status, 400);
  await a("POST", "/invites", { email: "B@x.id" });
  assert.equal((await b("GET", "/me")).invites[0].id, ws);
  assert.equal((await b("POST", `/join/${ws}`)).status, 200);
  const me = await b("GET", "/me");
  assert.deepEqual([me.workspace.id, me.workspace.role], [ws, "member"]);
  const id = crypto.randomUUID();
  await a.save(id, "1", 0);
  assert.equal((await b.save(id, "2", 1)).rev, 2);
  assert.equal((await a.save(id, "3", 1)).status, 409, "a change based on an old revision is refused");
  assert.equal((await a("GET", `/projects/${id}`)).data, "2");
  // A member can't manage the workspace; its last owner can't leave.
  assert.equal((await b("POST", "/invites", { email: "c@x.id" })).status, 403);
  const owner = (await a("GET", "/me")).user.id;
  assert.equal((await b("DELETE", `/members/${owner}`)).status, 403);
  assert.equal((await a("DELETE", `/members/${owner}`)).status, 409);
  await a("DELETE", `/members/${me.user.id}`);
  assert.equal((await b("GET", `/projects/${id}`)).status, 401, "removed: the session no longer opens this workspace");
});

test("a tab that still shows the previous workspace can't save into the new one", async () => {
  const { person } = server();
  const a = await person("a@x.id");
  const me = await a("GET", "/me");
  const old = { "x-voltcad-scope": `${me.user.id}:${me.workspace.id}` };
  assert.equal((await a("POST", "/workspaces", { name: "Second" })).status, 200);
  assert.equal((await a("PUT", `/projects/${crypto.randomUUID()}`, "{}", old)).status, 409);
  assert.equal((await a("GET", "/projects")).list.length, 0);
});

test("limits, other origins and signing out", async () => {
  const { call, person } = server();
  const a = await person("a@x.id");
  assert.equal((await a.save(crypto.randomUUID(), "x".repeat(1_900_001), 0)).status, 413);
  for (let i = 0; i < 10; i++) assert.equal((await a.save(crypto.randomUUID(), "x".repeat(1_900_000), 0)).status, 200);
  assert.equal((await a.save(crypto.randomUUID(), "x".repeat(1_900_000), 0)).status, 413, "the workspace is full");
  assert.equal((await a.save("not-an-id", "{}", 0)).status, 400);
  assert.equal((await call("POST", "/logout", { headers: { origin: "https://evil.test" } })).status, 403);
  assert.equal((await a("GET", "/constructor")).status, 404);
  await a("POST", "/logout");
  assert.equal((await a("GET", "/me")).status, 401);
});

test("login returns 503 when Google OAuth secrets are not configured", async () => {
  const res = await onRequest({
    env: { DB: openDb() },
    request: new Request(`${ORIGIN}/api/login`, { method: "GET" }),
  });
  assert.equal(res.status, 503);
  const body = await res.json();
  assert.match(body.error, /not configured/i);
});

test("security hardening: rev validation, host allowlist, headers, methods, UUIDs, OAuth error & invite cap", async () => {
  const { call, person } = server();
  const a = await person("a@x.id");
  const pid = crypto.randomUUID();

  // 1. Missing or non-numeric x-voltcad-rev must return 400 (never treated as 0)
  assert.equal((await a("PUT", `/projects/${pid}`, "{}")).status, 400);
  assert.equal((await a("PUT", `/projects/${pid}`, "{}", { "x-voltcad-rev": "abc" })).status, 400);
  assert.equal((await a("PUT", `/projects/${pid}`, "{}", { "x-voltcad-rev": "-1" })).status, 400);

  // 2. Unauthorized host when ALLOWED_HOSTS is configured returns 403
  const hostDenied = await onRequest({
    env: { DB: openDb(), ALLOWED_HOSTS: "voltcad.airaalfariors.workers.dev" },
    request: new Request("https://clone.evil.test/api/me", { method: "GET" }),
  });
  assert.equal(hostDenied.status, 403);

  // 3. Sec-Fetch-Site: cross-site on POST returns 403
  assert.equal((await a("POST", "/workspaces", { name: "X" }, { "sec-fetch-site": "cross-site" })).status, 403);

  // 4. Unsupported HTTP method returns 405
  assert.equal((await a("PATCH", "/me")).status, 405);

  // 5. Extra path segments on non-ID routes return 404
  assert.equal((await a("GET", "/me/extra")).status, 404);
  assert.equal((await call("GET", "/projects/a/b")).status, 404);

  // 6. Non-UUID IDs on ID routes return 400
  assert.equal((await a("POST", "/switch/bad-id")).status, 400);
  assert.equal((await a("POST", "/join/bad-id")).status, 400);
  assert.equal((await a("DELETE", "/members/bad-id")).status, 400);
  assert.equal((await a("GET", "/projects/bad-id")).status, 400);
  assert.equal((await a("DELETE", "/projects/bad-id")).status, 400);

  // 7. API responses carry security headers
  const meRaw = await call("GET", "/me");
  assert.equal(meRaw.headers.get("x-frame-options"), "DENY");
  assert.equal(meRaw.headers.get("cross-origin-resource-policy"), "same-origin");
  assert.match(meRaw.headers.get("content-security-policy") ?? "", /frame-ancestors 'none'/);

  // 8. OAuth error callback clears __Host-oauth cookie and redirects to /?auth_error=cancelled
  const errCb = await onRequest({
    env: { DB: openDb(), GOOGLE_CLIENT_ID: "client", GOOGLE_CLIENT_SECRET: "secret" },
    request: new Request(`${ORIGIN}/api/callback?error=access_denied`, { method: "GET" }),
  });
  assert.equal(errCb.status, 302);
  assert.equal(errCb.headers.get("location"), "/?auth_error=cancelled");
  assert.match(errCb.headers.getSetCookie()[0] ?? "", /^__Host-oauth=;.*Max-Age=0/);

  // 9. Per-workspace invite cap (50) returns 403 on the 51st invite
  for (let i = 0; i < 50; i++) {
    assert.equal((await a("POST", "/invites", { email: `user${i}@example.com` })).status, 200);
  }
  assert.equal((await a("POST", "/invites", { email: "user50@example.com" })).status, 403);
});
