// node --test web/test.mjs: sign-in, encrypted profiles, collaboration workspaces, public share, pagination & security.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { onRequest } from "./functions/api/[[path]].js";
import { decryptProfile, encryptProfile } from "./functions/api/_crypto.js";

const ORIGIN = "https://voltcad.test";
const TEST_KEY = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const b64 = (v) => Buffer.from(JSON.stringify(v)).toString("base64url");

/** D1 on Node's own SQLite: applies all migrations in order. */
function openDb() {
  const sql = new DatabaseSync(":memory:");
  sql.exec(readFileSync(new URL("migrations/0001_start.sql", import.meta.url), "utf8"));
  sql.exec(readFileSync(new URL("migrations/0002_collaboration_and_profile.sql", import.meta.url), "utf8"));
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
  return { sql, prepare, batch: async (list) => list.map((s) => s.batched()) };
}

function server(extraEnv = {}) {
  const db = openDb();
  const env = {
    DB: db,
    GOOGLE_CLIENT_ID: "client",
    GOOGLE_CLIENT_SECRET: "secret",
    PROFILE_ENCRYPTION_KEY: TEST_KEY,
    ...extraEnv,
  };
  const call = (method, path, { cookie = "", body, headers = {} } = {}) =>
    onRequest({
      env,
      request: new Request(`${ORIGIN}/api${path}`, {
        method,
        body: typeof body === "object" ? JSON.stringify(body) : body,
        headers: { cookie, origin: ORIGIN, ...headers },
      }),
    });

  /** Sign in as `email`; `claims` changes what Google answers. Returns the callback's response. */
  async function callback(email, claims = {}, state) {
    const start = await call("GET", "/login");
    const google = new URL(start.headers.get("location")).searchParams;
    const real = globalThis.fetch;
    globalThis.fetch = async () =>
      Response.json({
        id_token: `h.${b64({
          iss: "https://accounts.google.com",
          aud: "client",
          sub: email,
          email,
          email_verified: true,
          name: email.split("@")[0],
          nonce: google.get("nonce"),
          exp: Date.now() / 1000 + 60,
          ...claims,
        })}.s`,
      });
    try {
      return await call("GET", `/callback?code=x&state=${state ?? google.get("state")}`, {
        cookie: start.headers.get("set-cookie").split(";")[0],
      });
    } finally {
      globalThis.fetch = real;
    }
  }

  async function person(email, displayName = null) {
    const cookie = (await callback(email)).headers.getSetCookie()[0].split(";")[0];
    const scope = async () => {
      const me = await (await call("GET", "/me", { cookie })).json();
      return `${me.user?.id}:${me.workspace?.id}`;
    };
    const as = async (method, path, body, headers = {}) => {
      const r = await call(method, path, {
        cookie,
        body,
        headers: { "x-voltcad-scope": await scope(), ...headers },
      });
      const v = await r.json();
      return { ...(Array.isArray(v) ? { list: v } : v), status: r.status };
    };
    as.cookie = cookie;
    as.save = (id, data, rev) =>
      as("PUT", `/projects/${id}`, data, {
        "x-voltcad-rev": String(rev),
        "x-voltcad-name": encodeURIComponent("Pompa Ω"),
      });
    if (displayName) {
      await as("PUT", "/profile", {
        displayName,
        fullName: `${displayName} Lengkap`,
        role: "Electrical Engineer",
        organization: "PT Volt",
        locale: "id",
      });
    }
    return as;
  }
  return { db, env, call, callback, person };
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

test("encrypted user profile onboarding hides email and persists across re-login", async () => {
  const { db, env, person, callback } = server();
  const a = await person("secret-person@example.com");
  const meInitial = await a("GET", "/me");
  assert.equal(meInitial.user.profileCompleted, false);
  assert.equal(meInitial.user.email, undefined, "raw email is never returned in /me");

  // Email-shaped display name is rejected
  const bad = await a("PUT", "/profile", { displayName: "secret-person@example.com", fullName: "A" });
  assert.equal(bad.status, 400);

  const saved = await a("PUT", "/profile", {
    displayName: "Andi Teknisi",
    fullName: "Andi Pratama",
    role: "Technician",
    organization: "PLN Nusantara",
    locale: "id",
    showPublicProfile: true,
  });
  assert.equal(saved.status, 200);
  assert.equal(saved.displayName, "Andi Teknisi");
  assert.equal(saved.encryption, "AES-256-GCM");

  const meAfter = await a("GET", "/me");
  assert.equal(meAfter.user.profileCompleted, true);
  assert.equal(meAfter.user.displayName, "Andi Teknisi");

  // Verify raw SQLite row has no plaintext email, fullName, or organization
  const row = db.sql.prepare("SELECT email, name, display_name, profile_enc, email_hash FROM users WHERE id = ?").get(meAfter.user.id);
  assert.equal(row.email, "");
  assert.equal(row.display_name, "Andi Teknisi");
  assert.ok(row.profile_enc.startsWith("v1:"));
  assert.ok(!row.profile_enc.includes("secret-person"));
  assert.ok(!row.profile_enc.includes("Pratama"));
  assert.ok(!row.profile_enc.includes("PLN Nusantara"));
  assert.ok(row.email_hash && row.email_hash.length > 20);

  // AAD binding prevents decrypting under a different user ID
  await assert.rejects(() => decryptProfile(row.profile_enc, "different-user-id", env));
  const decrypted = await decryptProfile(row.profile_enc, meAfter.user.id, env);
  assert.equal(decrypted.fullName, "Andi Pratama");
  assert.equal(decrypted.email, "secret-person@example.com");

  // Re-logging in via Google must preserve user-chosen displayName and profile_completed
  await callback("secret-person@example.com", { name: "Google Overwrite Attempt" });
  const meRelogin = await a("GET", "/me");
  assert.equal(meRelogin.user.displayName, "Andi Teknisi");
  assert.equal(meRelogin.user.profileCompleted, true);
});

test("AES-256-GCM helper encrypts with unique IV and rejects tampered ciphertext", async () => {
  const env = { PROFILE_ENCRYPTION_KEY: TEST_KEY };
  const c1 = await encryptProfile({ fullName: "Test" }, "user-1", env);
  const c2 = await encryptProfile({ fullName: "Test" }, "user-1", env);
  assert.notEqual(c1, c2, "random IV produces distinct ciphertexts");
  const parts = c1.split(":");
  const tampered = `${parts[0]}:${parts[1]}:${parts[2].slice(0, -2)}AA`;
  await assert.rejects(() => decryptProfile(tampered, "user-1", env));
});

test("multi-tenant creation is removed and collaboration RBAC + public share work", async () => {
  const { call, person } = server();
  const [a, b] = [await person("a@x.id", "Andi"), await person("b@x.id", "Budi")];

  // Multi-tenant POST /workspaces is removed
  assert.equal((await a("POST", "/workspaces", { name: "Extra" })).status, 404);

  const wsA = (await a("GET", "/me")).workspace.id;
  // Owner invites Budi as viewer first
  assert.equal((await a("POST", "/collaborators/invite", { email: "nope" })).status, 400);
  const inv = await a("POST", "/collaborators/invite", { email: "B@x.id", role: "viewer" });
  assert.equal(inv.status, 200);
  assert.equal((await b("GET", "/me")).invites[0].id, wsA);
  assert.equal((await b("POST", `/join/${wsA}`)).status, 200);

  const meB = await b("GET", "/me");
  assert.deepEqual([meB.workspace.id, meB.workspace.role], [wsA, "viewer"]);

  // Owner creates a project; viewer can read it, but cannot modify or delete it
  const pid = crypto.randomUUID();
  assert.equal((await a.save(pid, '{"v":1}', 0)).rev, 1);
  assert.equal((await b("GET", `/projects/${pid}`)).canEdit, false);
  assert.equal((await b.save(pid, '{"v":2}', 1)).status, 403);
  assert.equal((await b("DELETE", `/projects/${pid}`)).status, 403);

  // Owner upgrades Budi to editor
  assert.equal((await a("PATCH", `/collaborators/${meB.user.id}`, { role: "editor" })).status, 200);
  assert.equal((await b.save(pid, '{"v":2}', 1)).rev, 2);
  assert.equal((await a.save(pid, '{"v":3}', 1)).status, 409, "stale revision rejected");

  // Per-user workspace settings can be saved by any collaborator; owner settings require owner
  assert.equal((await b("PUT", "/workspace/settings", { name: "Hijack" })).status, 403);
  const bPrefs = await b("PUT", "/workspace/settings", { userPrefs: { gridMm: 2.5, unitsMm: false } });
  assert.equal(bPrefs.status, 200);
  assert.equal(bPrefs.userPrefs.gridMm, 2.5);
  assert.equal(bPrefs.userPrefs.unitsMm, false);

  // Owner updates workspace settings & enables public share link
  const wsSet = await a("PUT", "/workspace/settings", {
    name: "Lab Motor 3 Fasa",
    description: "Panel kontrol industri",
    visibility: "public_view",
    allowPublicFork: true,
    userPrefs: { gridMm: 10.0 },
  });
  assert.equal(wsSet.status, 200);
  assert.ok(wsSet.workspace.shareSlug);
  const slug = wsSet.workspace.shareSlug;

  // Unauthenticated visitor can view shared workspace & project, and signed-in user can fork it
  const pubRes = await call("GET", `/public/${slug}`);
  assert.equal(pubRes.status, 200);
  const pubJson = await pubRes.json();
  assert.equal(pubJson.workspace.name, "Lab Motor 3 Fasa");
  assert.equal(pubJson.workspace.ownerDisplayName, "Andi");
  assert.equal(pubJson.projects.items[0].by, "Budi");

  const pubProj = await (await call("GET", `/public/${slug}/projects/${pid}`)).json();
  assert.equal(pubProj.data, '{"v":2}');

  // Budi forks into his personal workspace
  const forked = await b("POST", `/public/${slug}/fork/${pid}`, { name: "My Fork" });
  assert.equal(forked.status, 200);
  assert.equal(forked.name, "My Fork");
  assert.equal(forked.workspaceId, (await b("GET", "/me")).personalWorkspaceId);

  // Owner revokes public share link -> public access returns 404
  assert.equal((await a("DELETE", "/workspace/share-link")).status, 200);
  assert.equal((await call("GET", `/public/${slug}`)).status, 404);

  // Removing Budi revokes his access
  await a("DELETE", `/collaborators/${meB.user.id}`);
  assert.equal((await b("GET", `/projects/${pid}`)).status, 401);
});

test("project pagination and search filter", async () => {
  const { person } = server();
  const a = await person("pager@x.id", "Pager");
  for (let i = 0; i < 5; i++) {
    const id = crypto.randomUUID();
    await a("PUT", `/projects/${id}`, "{}", {
      "x-voltcad-rev": "0",
      "x-voltcad-name": encodeURIComponent(i % 2 === 0 ? `Motor ${i}` : `Panel ${i}`),
    });
  }
  const page1 = await a("GET", "/projects?limit=2&offset=0");
  assert.equal(page1.items.length, 2);
  assert.equal(page1.total, 5);
  assert.equal(page1.hasMore, true);
  assert.equal(page1.nextOffset, 2);

  const page3 = await a("GET", "/projects?limit=2&offset=4");
  assert.equal(page3.items.length, 1);
  assert.equal(page3.hasMore, false);

  const filtered = await a("GET", "/projects?q=motor");
  assert.equal(filtered.total, 3);
  assert.equal(filtered.items.length, 3);
});

test("limits, other origins and signing out", async () => {
  const { call, person } = server();
  const a = await person("a@x.id", "Alpha");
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
    env: { DB: openDb(), PROFILE_ENCRYPTION_KEY: TEST_KEY },
    request: new Request(`${ORIGIN}/api/login`, { method: "GET" }),
  });
  assert.equal(res.status, 503);
  const body = await res.json();
  assert.match(body.error, /not configured/i);
});

test("security hardening: rev validation, host allowlist, headers, methods, UUIDs, OAuth error & invite cap", async () => {
  const { call, person } = server();
  const a = await person("a@x.id", "SecUser");
  const pid = crypto.randomUUID();

  // 1. Missing or non-numeric x-voltcad-rev must return 400 (never treated as 0)
  assert.equal((await a("PUT", `/projects/${pid}`, "{}")).status, 400);
  assert.equal((await a("PUT", `/projects/${pid}`, "{}", { "x-voltcad-rev": "abc" })).status, 400);
  assert.equal((await a("PUT", `/projects/${pid}`, "{}", { "x-voltcad-rev": "-1" })).status, 400);

  // 2. Unauthorized host when ALLOWED_HOSTS is configured returns 403
  const hostDenied = await onRequest({
    env: { DB: openDb(), ALLOWED_HOSTS: "voltcad.airaalfariors.workers.dev", PROFILE_ENCRYPTION_KEY: TEST_KEY },
    request: new Request("https://clone.evil.test/api/me", { method: "GET" }),
  });
  assert.equal(hostDenied.status, 403);

  // 3. Sec-Fetch-Site: cross-site on POST returns 403
  assert.equal((await a("POST", "/collaborators/invite", { email: "x@y.z" }, { "sec-fetch-site": "cross-site" })).status, 403);

  // 4. Unsupported HTTP method returns 405
  assert.equal((await a("OPTIONS", "/me")).status, 405);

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
    env: { DB: openDb(), GOOGLE_CLIENT_ID: "client", GOOGLE_CLIENT_SECRET: "secret", PROFILE_ENCRYPTION_KEY: TEST_KEY },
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
