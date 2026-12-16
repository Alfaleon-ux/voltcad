// VoltCAD's server: Google sign-in, workspaces (tenants) and their projects, in D1 (see migrations/).
// Every query on tenant data is bound to `s.workspace`, which `session` reads from the database together with
// the membership, so being removed from a workspace takes effect at the next request.

const DAY = 86_400_000;
// D1 refuses values over 2 MB. shortcut: one project is at most 1.9 MB, move project data to R2 when drawings outgrow this.
const MAX_PROJECT = 1_900_000;
const MAX_WORKSPACE = 20_000_000;
const MAX_WORKSPACES = 5;
const MAX_INVITES = 50;
const MAX_PROJECTS = 100;
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const CTRL = /[\u0000-\u001f\u007f]/g;

const API_SECURITY_HEADERS = {
  "cache-control": "no-store",
  "x-content-type-options": "nosniff",
  "x-frame-options": "DENY",
  "content-security-policy": "default-src 'none'; frame-ancestors 'none'",
  "referrer-policy": "no-referrer",
  "cross-origin-resource-policy": "same-origin",
  "strict-transport-security": "max-age=31536000; includeSubDomains",
};

class Fail extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

const json = (value, status = 200, headers = {}) =>
  new Response(JSON.stringify(value), {
    status,
    headers: { "content-type": "application/json", ...API_SECURITY_HEADERS, ...headers },
  });

const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const random = () => base64url(crypto.getRandomValues(new Uint8Array(32)));
const sha256 = async (text) => base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))));

const cookie = (name, value, seconds) => `__Host-${name}=${value}; Path=/; Max-Age=${seconds}; HttpOnly; Secure; SameSite=Lax`;
const readCookie = (request, name) =>
  (request.headers.get("cookie") ?? "").split("; ").find((c) => c.startsWith(`__Host-${name}=`))?.slice(name.length + 8);

const clean = (text, what) => {
  const t = typeof text === "string" ? text.replace(CTRL, "").trim() : "";
  if (!t || t.length > 100) throw new Fail(400, `${what} must have 1 to 100 characters`);
  return t;
};

const requireUuid = (id, what = "id") => {
  if (!UUID.test(id)) throw new Fail(400, `bad ${what}`);
  return id;
};

function safeEq(a, b) {
  if (typeof a !== "string" || typeof b !== "string") return false;
  const enc = new TextEncoder();
  const ab = enc.encode(a);
  const bb = enc.encode(b);
  if (ab.length !== bb.length) return false;
  let diff = 0;
  for (let i = 0; i < ab.length; i++) diff |= ab[i] ^ bb[i];
  return diff === 0;
}

function decodeJwtPayload(token) {
  if (typeof token !== "string") throw new Fail(400, "the sign-in could not be verified");
  const parts = token.split(".");
  if (parts.length !== 3 || !parts[1]) throw new Fail(400, "the sign-in could not be verified");
  const b64 = parts[1].replaceAll("-", "+").replaceAll("_", "/");
  const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
  try {
    const bytes = Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
    const parsed = JSON.parse(new TextDecoder().decode(bytes));
    if (!parsed || typeof parsed !== "object") throw new Error("bad payload");
    return parsed;
  } catch {
    throw new Fail(400, "the sign-in could not be verified");
  }
}

async function readTextLimited(request, maxBytes) {
  if (!request.body) {
    const text = await request.text();
    if (new TextEncoder().encode(text).length > maxBytes) {
      throw new Fail(413, "the drawing is too large for the workspace; download it to keep it as a file");
    }
    return text;
  }
  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel().catch(() => {});
        throw new Fail(413, "the drawing is too large for the workspace; download it to keep it as a file");
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    merged.set(c, offset);
    offset += c.byteLength;
  }
  return new TextDecoder().decode(merged);
}

export function hostAllowed(url, env) {
  const raw = env?.ALLOWED_HOSTS;
  if (typeof raw !== "string" || !raw.trim()) return true;
  const allowed = raw.split(",").map((h) => h.trim().toLowerCase()).filter(Boolean);
  return allowed.includes(url.hostname.toLowerCase());
}

async function session(request, db) {
  const token = readCookie(request, "session");
  const s = token && await db
    .prepare(`SELECT s.token_hash AS hash, u.id AS user, u.email, u.name, w.id AS workspace, w.name AS workspaceName, m.role
              FROM sessions s JOIN users u ON u.id = s.user_id JOIN members m ON m.user_id = u.id AND m.workspace_id = s.workspace_id
              JOIN workspaces w ON w.id = m.workspace_id WHERE s.token_hash = ? AND s.expires > ?`)
    .bind(await sha256(token), Date.now())
    .first();
  if (!s) throw new Fail(401, "sign in first");
  return s;
}

// ---------------------------------------------------------------- sign-in (OpenID Connect, code flow with PKCE)

async function login({ request, env }) {
  if (!env.GOOGLE_CLIENT_ID) throw new Fail(503, "Google sign-in is not configured on this server yet");
  const [state, nonce, verifier] = [random(), random(), random()];
  const url = new URL("https://accounts.google.com/o/oauth2/v2/auth");
  url.search = new URLSearchParams({
    client_id: env.GOOGLE_CLIENT_ID,
    redirect_uri: new URL("/api/callback", request.url).href,
    response_type: "code",
    scope: "openid email profile",
    state,
    nonce,
    code_challenge: await sha256(verifier),
    code_challenge_method: "S256",
    prompt: "select_account",
  });
  return new Response(null, {
    status: 302,
    headers: { ...API_SECURITY_HEADERS, location: url.href, "set-cookie": cookie("oauth", `${state}.${nonce}.${verifier}`, 600) },
  });
}

async function callback({ request, env }) {
  if (!env.GOOGLE_CLIENT_ID || !env.GOOGLE_CLIENT_SECRET) throw new Fail(503, "Google sign-in is not configured on this server yet");
  const query = new URL(request.url).searchParams;
  if (query.get("error")) {
    return new Response(null, {
      status: 302,
      headers: { ...API_SECURITY_HEADERS, location: "/?auth_error=cancelled", "set-cookie": cookie("oauth", "", 0) },
    });
  }
  const [state, nonce, verifier] = (readCookie(request, "oauth") ?? "").split(".");
  if (!state || !nonce || !verifier || !safeEq(state, query.get("state") ?? "")) {
    return json({ error: "this sign-in has expired; go back and try again" }, 400, { "set-cookie": cookie("oauth", "", 0) });
  }
  const reply = await fetch("https://oauth2.googleapis.com/token", {
    method: "POST",
    body: new URLSearchParams({
      grant_type: "authorization_code",
      code: query.get("code") ?? "",
      client_id: env.GOOGLE_CLIENT_ID,
      client_secret: env.GOOGLE_CLIENT_SECRET,
      redirect_uri: new URL("/api/callback", request.url).href,
      code_verifier: verifier,
    }),
  });
  if (!reply.ok) throw new Fail(502, "Google refused the sign-in; try again");
  // The token comes straight from Google over TLS, so its signature needs no check (OpenID Connect Core 3.1.3.7).
  const bodyJson = await reply.json().catch(() => null);
  const id = decodeJwtPayload(bodyJson?.id_token);
  const issuer = ["https://accounts.google.com", "accounts.google.com"].includes(id.iss);
  if (
    !issuer ||
    id.aud !== env.GOOGLE_CLIENT_ID ||
    !safeEq(id.nonce ?? "", nonce) ||
    typeof id.exp !== "number" ||
    id.exp * 1000 < Date.now() ||
    typeof id.sub !== "string" ||
    !id.sub ||
    typeof id.email !== "string" ||
    !id.email
  ) {
    throw new Fail(400, "the sign-in could not be verified");
  }
  if (!id.email_verified) throw new Fail(403, "this Google account has no verified email address");

  const db = env.DB;
  const name = (typeof id.name === "string" && id.name ? id.name : id.email).replace(CTRL, "").trim().slice(0, 100) || id.email.slice(0, 100);
  const user = await db
    .prepare("INSERT INTO users (id, google_sub, email, name) VALUES (?, ?, ?, ?) ON CONFLICT (google_sub) DO UPDATE SET email = excluded.email, name = excluded.name RETURNING id")
    .bind(crypto.randomUUID(), id.sub, id.email.toLowerCase(), name)
    .first("id");
  const workspace = (await firstWorkspace(db, user)) ?? (await createWorkspace(db, user, `${name}'s workspace`.slice(0, 100)));
  const token = random();
  await db.batch([
    db.prepare("DELETE FROM sessions WHERE expires < ?").bind(Date.now()),
    db.prepare("INSERT INTO sessions VALUES (?, ?, ?, ?)").bind(await sha256(token), user, workspace, Date.now() + 30 * DAY),
  ]);
  const headers = new Headers({ ...API_SECURITY_HEADERS, location: "/" });
  headers.append("set-cookie", cookie("session", token, 30 * 86_400));
  headers.append("set-cookie", cookie("oauth", "", 0));
  return new Response(null, { status: 302, headers });
}

// ---------------------------------------------------------------- workspaces

const firstWorkspace = (db, user) => db.prepare("SELECT workspace_id FROM members WHERE user_id = ? ORDER BY rowid LIMIT 1").bind(user).first("workspace_id");

async function createWorkspace(db, user, name) {
  const id = crypto.randomUUID();
  await db.batch([
    db.prepare("INSERT INTO workspaces VALUES (?, ?)").bind(id, name),
    db.prepare("INSERT INTO members VALUES (?, ?, 'owner')").bind(id, user),
  ]);
  return id;
}

const enter = (db, s, workspace) => db.prepare("UPDATE sessions SET workspace_id = ? WHERE token_hash = ?").bind(workspace, s.hash).run();

const ownerOnly = (s) => {
  if (s.role !== "owner") throw new Fail(403, "only an owner of the workspace can do this");
};

// ---------------------------------------------------------------- routes after sign-in: "METHOD /first-part" (id = the next part)

const ID_ROUTES = new Set([
  "POST /switch",
  "POST /join",
  "DELETE /members",
  "DELETE /invites",
  "GET /projects",
  "PUT /projects",
  "DELETE /projects",
]);

const routes = {
  async "GET /me"({ db, s }) {
    const [workspaces, invites] = await db.batch([
      db.prepare("SELECT w.id, w.name FROM members m JOIN workspaces w ON w.id = m.workspace_id WHERE m.user_id = ? ORDER BY w.name").bind(s.user),
      db.prepare("SELECT w.id, w.name FROM invites i JOIN workspaces w ON w.id = i.workspace_id WHERE i.email = ? ORDER BY w.name").bind(s.email),
    ]);
    return { user: { id: s.user, email: s.email, name: s.name }, workspace: { id: s.workspace, name: s.workspaceName, role: s.role }, workspaces: workspaces.results, invites: invites.results };
  },

  async "POST /logout"({ db, s }) {
    await db.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(s.hash).run();
    return json({}, 200, { "set-cookie": cookie("session", "", 0) });
  },

  async "POST /workspaces"({ db, s, body }) {
    const name = clean((await body()).name, "The name");
    const n = await db.prepare("SELECT COUNT(*) AS n FROM members WHERE user_id = ? AND role = 'owner'").bind(s.user).first("n");
    if (n >= MAX_WORKSPACES) throw new Fail(403, `you can own at most ${MAX_WORKSPACES} workspaces`);
    await enter(db, s, await createWorkspace(db, s.user, name));
    return {};
  },

  async "POST /switch"({ db, s, id }) {
    requireUuid(id, "workspace id");
    if (!(await db.prepare("SELECT 1 FROM members WHERE workspace_id = ? AND user_id = ?").bind(id, s.user).first())) throw new Fail(404, "no such workspace");
    await enter(db, s, id);
    return {};
  },

  /** Accept an invitation: it is addressed to an email, and Google has verified that this one is the person's. */
  async "POST /join"({ db, s, id }) {
    requireUuid(id, "workspace id");
    const [, used] = await db.batch([
      db.prepare("INSERT INTO members SELECT workspace_id, ?, 'member' FROM invites WHERE workspace_id = ? AND email = ? ON CONFLICT DO NOTHING").bind(s.user, id, s.email),
      db.prepare("DELETE FROM invites WHERE workspace_id = ? AND email = ?").bind(id, s.email),
    ]);
    if (!used.meta.changes) throw new Fail(404, "this invitation is no longer valid");
    await enter(db, s, id);
    return {};
  },

  async "GET /members"({ db, s }) {
    const [members, invites] = await db.batch([
      db.prepare("SELECT u.id, u.name, u.email, m.role FROM members m JOIN users u ON u.id = m.user_id WHERE m.workspace_id = ? ORDER BY u.name").bind(s.workspace),
      db.prepare("SELECT email FROM invites WHERE workspace_id = ? ORDER BY email").bind(s.workspace),
    ]);
    return { members: members.results, invites: invites.results.map((i) => i.email) };
  },

  async "DELETE /members"({ db, s, id }) {
    requireUuid(id, "member id");
    if (id !== s.user) ownerOnly(s);
    // In one statement, so that two owners leaving at once can't leave the workspace without one.
    const gone = await db
      .prepare(`DELETE FROM members WHERE workspace_id = ?1 AND user_id = ?2
                AND (role != 'owner' OR (SELECT COUNT(*) FROM members WHERE workspace_id = ?1 AND role = 'owner') > 1)`)
      .bind(s.workspace, id)
      .run();
    if (!gone.meta.changes) throw new Fail(409, "a workspace keeps at least one owner");
    if (id === s.user) {
      await enter(db, s, (await firstWorkspace(db, id)) ?? (await createWorkspace(db, id, `${s.name}'s workspace`.slice(0, 100))));
    } else {
      await db.prepare("DELETE FROM sessions WHERE user_id = ? AND workspace_id = ?").bind(id, s.workspace).run();
    }
    return {};
  },

  async "POST /invites"({ db, s, body }) {
    ownerOnly(s);
    const email = clean((await body()).email, "The email address").toLowerCase();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) throw new Fail(400, "that is not an email address");
    const invCount = await db.prepare("SELECT COUNT(*) AS n FROM invites WHERE workspace_id = ?").bind(s.workspace).first("n");
    if (invCount >= MAX_INVITES) throw new Fail(403, `a workspace can have at most ${MAX_INVITES} pending invitations`);
    await db.prepare("INSERT INTO invites VALUES (?, ?) ON CONFLICT DO NOTHING").bind(s.workspace, email).run();
    return {};
  },

  async "DELETE /invites"({ db, s, id }) {
    ownerOnly(s);
    if (!id) throw new Fail(400, "missing email address");
    await db.prepare("DELETE FROM invites WHERE workspace_id = ? AND email = ?").bind(s.workspace, id.toLowerCase()).run();
    return {};
  },

  async "GET /projects"({ db, s, id }) {
    if (id) {
      requireUuid(id, "project id");
      const p = await db.prepare("SELECT name, rev, data FROM projects WHERE id = ? AND workspace_id = ?").bind(id, s.workspace).first();
      if (!p) throw new Fail(404, "this project is not in your workspace (any more)");
      return p;
    }
    return (await db.prepare("SELECT p.id, p.name, p.updated, u.name AS by FROM projects p JOIN users u ON u.id = p.updated_by WHERE p.workspace_id = ? ORDER BY p.updated DESC").bind(s.workspace).all()).results;
  },

  /** Save. `x-voltcad-rev` is the revision the change is based on (0: a new project); an outdated one is refused. */
  async "PUT /projects"({ request, db, s, id }) {
    requireUuid(id, "project id");
    const revRaw = request.headers.get("x-voltcad-rev") ?? "";
    if (!/^\d+$/.test(revRaw)) throw new Fail(400, "missing or invalid revision");
    const rev = Number(revRaw);
    const tooLarge = new Fail(413, "the drawing is too large for the workspace; download it to keep it as a file");
    const contentLen = request.headers.get("content-length");
    if (contentLen !== null && Number(contentLen) > MAX_PROJECT) throw tooLarge;
    const data = await readTextLimited(request, MAX_PROJECT);
    const size = new TextEncoder().encode(data).length;
    if (size > MAX_PROJECT) throw tooLarge;
    const used = await db.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM projects WHERE workspace_id = ? AND id != ?").bind(s.workspace, id).first("n");
    if (used + size > MAX_WORKSPACE) throw new Fail(413, "the workspace is full; delete projects you no longer need");
    if (rev === 0) {
      const count = await db.prepare("SELECT COUNT(*) AS n FROM projects WHERE workspace_id = ?").bind(s.workspace).first("n");
      if (count >= MAX_PROJECTS) throw new Fail(403, `a workspace can hold at most ${MAX_PROJECTS} projects`);
    }
    const name = decodeURIComponent(request.headers.get("x-voltcad-name") ?? "").replace(CTRL, "").trim().slice(0, 100) || "Untitled";
    const saved = rev === 0
      ? await db.prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?, 1, ?, ?) ON CONFLICT DO NOTHING RETURNING rev").bind(id, s.workspace, name, data, size, Date.now(), s.user).first()
      : await db.prepare("UPDATE projects SET name = ?, data = ?, size = ?, rev = rev + 1, updated = ?, updated_by = ? WHERE id = ? AND workspace_id = ? AND rev = ? RETURNING rev").bind(name, data, size, Date.now(), s.user, id, s.workspace, rev).first();
    if (!saved) throw new Fail(409, "someone else changed or deleted this project; use Save As to keep your version");
    return saved;
  },

  async "DELETE /projects"({ db, s, id }) {
    requireUuid(id, "project id");
    await db.prepare("DELETE FROM projects WHERE id = ? AND workspace_id = ?").bind(id, s.workspace).run();
    return {};
  },
};

export async function onRequest(context) {
  const { request, env } = context;
  const url = new URL(request.url);
  try {
    if (!hostAllowed(url, env)) throw new Fail(403, "forbidden host");
    if (!["GET", "POST", "PUT", "DELETE"].includes(request.method)) throw new Fail(405, "method not allowed");
    const parts = url.pathname.split("/").map(decodeURIComponent);
    if (parts.length < 3 || parts.length > 4 || !parts[2]) throw new Fail(404, "not found");
    const [, , first, id = ""] = parts;
    const route = `${request.method} /${first}`;
    if (id && !ID_ROUTES.has(route) && !["GET /login", "GET /callback"].includes(route)) {
      throw new Fail(404, "not found");
    }
    if (route === "GET /login" && !id) return await login(context);
    if (route === "GET /callback" && !id) return await callback(context);
    // Other sites can't act for a signed-in person (besides SameSite).
    if (request.method !== "GET") {
      if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
      const fetchSite = request.headers.get("sec-fetch-site");
      if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
    }
    if (!Object.hasOwn(routes, route)) throw new Fail(404, "not found");
    const s = await session(request, env.DB);
    // The page says whom and which workspace it shows: after switching in another tab, this one may not go on.
    if (!["GET /me", "POST /logout"].includes(route) && request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
      throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
    }
    const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
    const out = await routes[route]({ request, db: env.DB, s, id, body });
    return out instanceof Response ? out : json(out);
  } catch (e) {
    if (e instanceof Fail) return json({ error: e.message }, e.status);
    if (e instanceof URIError) return json({ error: "bad request" }, 400);
    console.error(e);
    return json({ error: "something went wrong on the server" }, 500);
  }
}
