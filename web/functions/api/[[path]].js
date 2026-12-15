// VoltCAD's server: Google sign-in, workspaces (tenants) and their projects, in D1 (see migrations/).
// Every query on tenant data is bound to `s.workspace`, which `session` reads from the database together with
// the membership, so being removed from a workspace takes effect at the next request.

const DAY = 86_400_000;
// D1 refuses values over 2 MB. shortcut: one project is at most 1.9 MB, move project data to R2 when drawings outgrow this.
const MAX_PROJECT = 1_900_000;
const MAX_WORKSPACE = 20_000_000;
const MAX_WORKSPACES = 5;
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

class Fail extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

const json = (value, status = 200, headers = {}) =>
  new Response(JSON.stringify(value), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store", "x-content-type-options": "nosniff", ...headers },
  });

const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const random = () => base64url(crypto.getRandomValues(new Uint8Array(32)));
const sha256 = async (text) => base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))));

const cookie = (name, value, seconds) => `__Host-${name}=${value}; Path=/; Max-Age=${seconds}; HttpOnly; Secure; SameSite=Lax`;
const readCookie = (request, name) =>
  (request.headers.get("cookie") ?? "").split("; ").find((c) => c.startsWith(`__Host-${name}=`))?.slice(name.length + 8);

const clean = (text, what) => {
  const t = typeof text === "string" ? text.trim() : "";
  if (!t || t.length > 100) throw new Fail(400, `${what} must have 1 to 100 characters`);
  return t;
};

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
  return new Response(null, { status: 302, headers: { location: url.href, "cache-control": "no-store", "set-cookie": cookie("oauth", `${state}.${nonce}.${verifier}`, 600) } });
}

async function callback({ request, env }) {
  if (!env.GOOGLE_CLIENT_ID || !env.GOOGLE_CLIENT_SECRET) throw new Fail(503, "Google sign-in is not configured on this server yet");
  const query = new URL(request.url).searchParams;
  const [state, nonce, verifier] = (readCookie(request, "oauth") ?? "").split(".");
  if (query.get("error")) return new Response(null, { status: 302, headers: { location: "/" } });
  if (!state || state !== query.get("state")) throw new Fail(400, "this sign-in has expired; go back and try again");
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
  const part = (await reply.json()).id_token.split(".")[1].replaceAll("-", "+").replaceAll("_", "/");
  const id = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(part), (c) => c.charCodeAt(0))));
  const issuer = ["https://accounts.google.com", "accounts.google.com"].includes(id.iss);
  if (!issuer || id.aud !== env.GOOGLE_CLIENT_ID || id.nonce !== nonce || id.exp * 1000 < Date.now()) throw new Fail(400, "the sign-in could not be verified");
  if (!id.email_verified) throw new Fail(403, "this Google account has no verified email address");

  const db = env.DB;
  const name = (id.name || id.email).slice(0, 100);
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
  const headers = new Headers({ location: "/", "cache-control": "no-store" });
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
    if (!(await db.prepare("SELECT 1 FROM members WHERE workspace_id = ? AND user_id = ?").bind(id, s.user).first())) throw new Fail(404, "no such workspace");
    await enter(db, s, id);
    return {};
  },

  /** Accept an invitation: it is addressed to an email, and Google has verified that this one is the person's. */
  async "POST /join"({ db, s, id }) {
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
    if (id !== s.user) ownerOnly(s);
    // In one statement, so that two owners leaving at once can't leave the workspace without one.
    const gone = await db
      .prepare(`DELETE FROM members WHERE workspace_id = ?1 AND user_id = ?2
                AND (role != 'owner' OR (SELECT COUNT(*) FROM members WHERE workspace_id = ?1 AND role = 'owner') > 1)`)
      .bind(s.workspace, id)
      .run();
    if (!gone.meta.changes) throw new Fail(409, "a workspace keeps at least one owner");
    if (id === s.user) await enter(db, s, (await firstWorkspace(db, id)) ?? (await createWorkspace(db, id, `${s.name}'s workspace`.slice(0, 100))));
    return {};
  },

  async "POST /invites"({ db, s, body }) {
    ownerOnly(s);
    const email = clean((await body()).email, "The email address").toLowerCase();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) throw new Fail(400, "that is not an email address");
    await db.prepare("INSERT INTO invites VALUES (?, ?) ON CONFLICT DO NOTHING").bind(s.workspace, email).run();
    return {};
  },

  async "DELETE /invites"({ db, s, id }) {
    ownerOnly(s);
    await db.prepare("DELETE FROM invites WHERE workspace_id = ? AND email = ?").bind(s.workspace, id).run();
    return {};
  },

  async "GET /projects"({ db, s, id }) {
    if (id) {
      const p = await db.prepare("SELECT name, rev, data FROM projects WHERE id = ? AND workspace_id = ?").bind(id, s.workspace).first();
      if (!p) throw new Fail(404, "this project is not in your workspace (any more)");
      return p;
    }
    return (await db.prepare("SELECT p.id, p.name, p.updated, u.name AS by FROM projects p JOIN users u ON u.id = p.updated_by WHERE p.workspace_id = ? ORDER BY p.updated DESC").bind(s.workspace).all()).results;
  },

  /** Save. `x-voltcad-rev` is the revision the change is based on (0: a new project); an outdated one is refused. */
  async "PUT /projects"({ request, db, s, id }) {
    if (!UUID.test(id)) throw new Fail(400, "bad project id");
    const tooLarge = new Fail(413, "the drawing is too large for the workspace; download it to keep it as a file");
    if (Number(request.headers.get("content-length")) > MAX_PROJECT) throw tooLarge;
    const data = await request.text();
    const size = new TextEncoder().encode(data).length;
    if (size > MAX_PROJECT) throw tooLarge;
    const used = await db.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM projects WHERE workspace_id = ? AND id != ?").bind(s.workspace, id).first("n");
    if (used + size > MAX_WORKSPACE) throw new Fail(413, "the workspace is full; delete projects you no longer need");
    const rev = Number(request.headers.get("x-voltcad-rev"));
    const name = decodeURIComponent(request.headers.get("x-voltcad-name") ?? "").trim().slice(0, 100) || "Untitled";
    const saved = rev === 0
      ? await db.prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?, 1, ?, ?) ON CONFLICT DO NOTHING RETURNING rev").bind(id, s.workspace, name, data, size, Date.now(), s.user).first()
      : await db.prepare("UPDATE projects SET name = ?, data = ?, size = ?, rev = rev + 1, updated = ?, updated_by = ? WHERE id = ? AND workspace_id = ? AND rev = ? RETURNING rev").bind(name, data, size, Date.now(), s.user, id, s.workspace, rev).first();
    if (!saved) throw new Fail(409, "someone else changed or deleted this project; use Save As to keep your version");
    return saved;
  },

  async "DELETE /projects"({ db, s, id }) {
    await db.prepare("DELETE FROM projects WHERE id = ? AND workspace_id = ?").bind(id, s.workspace).run();
    return {};
  },
};

export async function onRequest(context) {
  const { request, env } = context;
  const url = new URL(request.url);
  try {
    const [, , first, id] = url.pathname.split("/").map(decodeURIComponent);
    const route = `${request.method} /${first}`;
    if (route === "GET /login") return await login(context);
    if (route === "GET /callback") return await callback(context);
    // Other sites can't act for a signed-in person (besides SameSite).
    if (request.method !== "GET" && request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
    if (!Object.hasOwn(routes, route)) throw new Fail(404, "not found");
    const s = await session(request, env.DB);
    // The page says whom and which workspace it shows: after switching in another tab, this one may not go on.
    if (!["GET /me", "POST /logout"].includes(route) && request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
      throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
    }
    const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
    const out = await routes[route]({ request, db: env.DB, s, id: id ?? "", body });
    return out instanceof Response ? out : json(out);
  } catch (e) {
    if (e instanceof Fail) return json({ error: e.message }, e.status);
    if (e instanceof URIError) return json({ error: "bad request" }, 400);
    console.error(e);
    return json({ error: "something went wrong on the server" }, 500);
  }
}
