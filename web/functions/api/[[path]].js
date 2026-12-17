// VoltCAD's server: Google sign-in, encrypted user profiles, collaboration workspaces,
// public sharing, per-user workspace settings, and paginated projects in Cloudflare D1.
import {
  decryptField,
  decryptProfile,
  encryptField,
  encryptProfile,
  hashEmail,
  maskEmail,
} from "./_crypto.js";

const DAY = 86_400_000;
// D1 refuses values over 2 MB. shortcut: one project is at most 1.9 MB, move project data to R2 when drawings outgrow this.
const MAX_PROJECT = 1_900_000;
const MAX_WORKSPACE = 20_000_000;
const MAX_INVITES = 50;
const MAX_PROJECTS = 100;
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const SLUG_RE = /^[A-Za-z0-9_-]{8,40}$/;
const CTRL = /[\u0000-\u001f\u007f]/g;
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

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

const base64url = (bytes) =>
  btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const random = (len = 32) => base64url(crypto.getRandomValues(new Uint8Array(len)));
const sha256 = async (text) =>
  base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))));

const cookie = (name, value, seconds) =>
  `__Host-${name}=${value}; Path=/; Max-Age=${seconds}; HttpOnly; Secure; SameSite=Lax`;
const readCookie = (request, name) =>
  (request.headers.get("cookie") ?? "")
    .split("; ")
    .find((c) => c.startsWith(`__Host-${name}=`))
    ?.slice(name.length + 8);

const clean = (text, what, max = 100) => {
  const t = typeof text === "string" ? text.replace(CTRL, "").trim() : "";
  if (!t || t.length > max) throw new Fail(400, `${what} must have 1 to ${max} characters`);
  return t;
};

const cleanOptional = (text, max = 200) =>
  typeof text === "string" ? text.replace(CTRL, "").trim().slice(0, max) : "";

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

function parseJsonObject(raw, fallback = {}) {
  if (typeof raw !== "string" || !raw) return { ...fallback };
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : { ...fallback };
  } catch {
    return { ...fallback };
  }
}

function sanitizeWorkspaceSettings(raw) {
  const obj = raw && typeof raw === "object" ? raw : {};
  const defaultInviteRole = obj.defaultInviteRole === "viewer" ? "viewer" : "editor";
  return { defaultInviteRole };
}

function sanitizeUserWorkspacePrefs(raw) {
  const obj = raw && typeof raw === "object" ? raw : {};
  const gridOptions = [1.25, 2.5, 5.0, 10.0];
  const gridMm = gridOptions.includes(Number(obj.gridMm)) ? Number(obj.gridMm) : 5.0;
  const unitsMm = obj.unitsMm === undefined ? true : Boolean(obj.unitsMm);
  const phaseScheme = [0, 1, 2].includes(Number(obj.phaseScheme)) ? Number(obj.phaseScheme) : 0;
  const autoSync = obj.autoSync === undefined ? true : Boolean(obj.autoSync);
  const compactToolbar = Boolean(obj.compactToolbar);
  return { gridMm, unitsMm, phaseScheme, autoSync, compactToolbar };
}

function displayLabel(row, fallback = "VoltCAD User") {
  const d = typeof row?.display_name === "string" ? row.display_name.trim() : "";
  if (d) return d;
  const n = typeof row?.name === "string" ? row.name.trim() : "";
  if (n && !EMAIL_RE.test(n)) return n;
  return fallback;
}

async function session(request, db) {
  const token = readCookie(request, "session");
  const s =
    token &&
    (await db
      .prepare(
        `SELECT s.token_hash AS hash,
                u.id AS user,
                u.display_name,
                u.name AS legacy_name,
                u.email_hash AS emailHash,
                u.profile_enc AS profileEnc,
                u.profile_completed AS profileCompleted,
                u.profile_version AS profileVersion,
                w.id AS workspace,
                w.name AS workspaceName,
                w.description AS workspaceDescription,
                w.owner_id AS workspaceOwnerId,
                w.visibility AS workspaceVisibility,
                w.share_slug AS workspaceShareSlug,
                w.allow_public_fork AS workspaceAllowFork,
                w.settings_json AS workspaceSettingsJson,
                m.role,
                p.prefs_json AS userPrefsJson
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         JOIN members m ON m.user_id = u.id AND m.workspace_id = s.workspace_id
         JOIN workspaces w ON w.id = m.workspace_id
         LEFT JOIN user_workspace_prefs p ON p.user_id = u.id AND p.workspace_id = w.id
         WHERE s.token_hash = ? AND s.expires > ?`,
      )
      .bind(await sha256(token), Date.now())
      .first());
  if (!s) throw new Fail(401, "sign in first");
  return {
    ...s,
    displayName: displayLabel({ display_name: s.display_name, name: s.legacy_name }),
    profileCompleted: Boolean(s.profileCompleted),
    workspaceAllowFork: Boolean(s.workspaceAllowFork),
    workspaceSettings: sanitizeWorkspaceSettings(parseJsonObject(s.workspaceSettingsJson)),
    userWorkspacePrefs: sanitizeUserWorkspacePrefs(parseJsonObject(s.userPrefsJson)),
  };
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
    headers: {
      ...API_SECURITY_HEADERS,
      location: url.href,
      "set-cookie": cookie("oauth", `${state}.${nonce}.${verifier}`, 600),
    },
  });
}

async function callback({ request, env }) {
  if (!env.GOOGLE_CLIENT_ID || !env.GOOGLE_CLIENT_SECRET) {
    throw new Fail(503, "Google sign-in is not configured on this server yet");
  }
  const query = new URL(request.url).searchParams;
  if (query.get("error")) {
    return new Response(null, {
      status: 302,
      headers: {
        ...API_SECURITY_HEADERS,
        location: "/?auth_error=cancelled",
        "set-cookie": cookie("oauth", "", 0),
      },
    });
  }
  const [state, nonce, verifier] = (readCookie(request, "oauth") ?? "").split(".");
  if (!state || !nonce || !verifier || !safeEq(state, query.get("state") ?? "")) {
    return json({ error: "this sign-in has expired; go back and try again" }, 400, {
      "set-cookie": cookie("oauth", "", 0),
    });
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
  const normalizedEmail = id.email.trim().toLowerCase().slice(0, 160);
  const googleName =
    (typeof id.name === "string" && id.name ? id.name : "").replace(CTRL, "").trim().slice(0, 100) || "";
  const emailHash = await hashEmail(normalizedEmail, env);
  const now = Date.now();

  const existing = await db
    .prepare("SELECT id, display_name, profile_enc, profile_completed FROM users WHERE google_sub = ?")
    .bind(id.sub)
    .first();

  let userId;
  if (!existing) {
    userId = crypto.randomUUID();
    const encrypted = await encryptProfile(
      {
        fullName: googleName,
        email: normalizedEmail,
        role: "",
        organization: "",
        locale: "id",
        showPublicProfile: false,
      },
      userId,
      env,
    );
    await db
      .prepare(
        `INSERT INTO users (id, google_sub, email, name, display_name, email_hash, profile_enc, profile_completed, profile_version, updated_at)
         VALUES (?, ?, '', '', '', ?, ?, 0, 1, ?)`,
      )
      .bind(userId, id.sub, emailHash, encrypted, now)
      .run();
  } else {
    userId = existing.id;
    let currentProfile = {};
    if (existing.profile_enc) {
      try {
        currentProfile = (await decryptProfile(existing.profile_enc, userId, env)) ?? {};
      } catch {
        currentProfile = {};
      }
    }
    const nextProfile = {
      fullName: currentProfile.fullName || googleName || "",
      email: normalizedEmail,
      role: currentProfile.role || "",
      organization: currentProfile.organization || "",
      locale: currentProfile.locale || "id",
      showPublicProfile: Boolean(currentProfile.showPublicProfile),
    };
    const encrypted = await encryptProfile(nextProfile, userId, env);
    // Preserve user-chosen display_name and profile_completed; never overwrite with Google email.
    await db
      .prepare(
        `UPDATE users
         SET email = '',
             name = COALESCE(NULLIF(display_name, ''), ''),
             email_hash = ?,
             profile_enc = ?,
             updated_at = ?
         WHERE id = ?`,
      )
      .bind(emailHash, encrypted, now, userId)
      .run();
  }

  const workspace =
    (await personalWorkspace(db, userId)) ??
    (await firstWorkspace(db, userId)) ??
    (await createPersonalWorkspace(db, userId, "Personal Workspace", now));

  const token = random();
  await db.batch([
    db.prepare("DELETE FROM sessions WHERE expires < ?").bind(now),
    db.prepare("INSERT INTO sessions VALUES (?, ?, ?, ?)").bind(await sha256(token), userId, workspace, now + 30 * DAY),
  ]);
  const headers = new Headers({ ...API_SECURITY_HEADERS, location: "/" });
  headers.append("set-cookie", cookie("session", token, 30 * 86_400));
  headers.append("set-cookie", cookie("oauth", "", 0));
  return new Response(null, { status: 302, headers });
}

// ---------------------------------------------------------------- workspaces & RBAC

const personalWorkspace = (db, user) =>
  db.prepare("SELECT id FROM workspaces WHERE owner_id = ? ORDER BY rowid LIMIT 1").bind(user).first("id");

const firstWorkspace = (db, user) =>
  db.prepare("SELECT workspace_id FROM members WHERE user_id = ? ORDER BY rowid LIMIT 1").bind(user).first("workspace_id");

async function createPersonalWorkspace(db, user, name, now = Date.now()) {
  const id = crypto.randomUUID();
  await db.batch([
    db
      .prepare(
        `INSERT INTO workspaces (id, name, owner_id, description, visibility, share_slug, allow_public_fork, settings_json)
         VALUES (?, ?, ?, '', 'private', NULL, 1, '{}')`,
      )
      .bind(id, name, user),
    db
      .prepare("INSERT INTO members (workspace_id, user_id, role, invited_by, joined_at) VALUES (?, ?, 'owner', NULL, ?)")
      .bind(id, user, now),
  ]);
  return id;
}

const enter = (db, s, workspace) =>
  db.prepare("UPDATE sessions SET workspace_id = ? WHERE token_hash = ?").bind(workspace, s.hash).run();

const ownerOnly = (s) => {
  if (s.role !== "owner") throw new Fail(403, "only the workspace owner can do this");
};

const editorOrOwnerOnly = (s) => {
  if (s.role === "viewer") throw new Fail(403, "viewers cannot modify projects in this workspace");
};

// ---------------------------------------------------------------- public share routes

async function handlePublicRoute({ request, db, s, parts, url, body }) {
  const slug = parts[3] ?? "";
  if (!SLUG_RE.test(slug)) throw new Fail(404, "shared workspace not found");
  const ws = await db
    .prepare(
      `SELECT w.id, w.name, w.description, w.visibility, w.allow_public_fork, w.owner_id,
              u.display_name AS owner_display_name, u.name AS owner_legacy_name
       FROM workspaces w
       LEFT JOIN users u ON u.id = w.owner_id
       WHERE w.share_slug = ? AND w.visibility IN ('public_view', 'public_edit')`,
    )
    .bind(slug)
    .first();
  if (!ws) throw new Fail(404, "shared workspace not found or is private");

  const ownerName = displayLabel({ display_name: ws.owner_display_name, name: ws.owner_legacy_name }, "VoltCAD User");

  // GET /api/public/:slug
  if (parts.length === 4 && request.method === "GET") {
    const limit = Math.min(Math.max(Number(url.searchParams.get("limit") || 20) || 20, 1), 50);
    const offset = Math.max(Number(url.searchParams.get("offset") || 0) || 0, 0);
    const totalRow = await db
      .prepare("SELECT COUNT(*) AS n FROM projects WHERE workspace_id = ?")
      .bind(ws.id)
      .first("n");
    const total = Number(totalRow || 0);
    const rows = await db
      .prepare(
        `SELECT p.id, p.name, p.updated,
                CASE WHEN u.display_name != '' THEN u.display_name ELSE 'VoltCAD User' END AS by
         FROM projects p JOIN users u ON u.id = p.updated_by
         WHERE p.workspace_id = ?
         ORDER BY p.updated DESC
         LIMIT ? OFFSET ?`,
      )
      .bind(ws.id, limit, offset)
      .all();
    return {
      workspace: {
        id: ws.id,
        name: ws.name,
        description: ws.description || "",
        ownerDisplayName: ownerName,
        visibility: ws.visibility,
        allowPublicFork: Boolean(ws.allow_public_fork),
      },
      projects: {
        items: rows.results,
        total,
        limit,
        offset,
        hasMore: offset + rows.results.length < total,
        nextOffset: offset + rows.results.length,
      },
    };
  }

  // /api/public/:slug/projects/:projectId
  if (parts.length === 6 && parts[4] === "projects") {
    const pid = requireUuid(parts[5], "project id");
    if (request.method === "GET") {
      const p = await db
        .prepare("SELECT id, name, rev, data FROM projects WHERE id = ? AND workspace_id = ?")
        .bind(pid, ws.id)
        .first();
      if (!p) throw new Fail(404, "project not found in this shared workspace");
      return { ...p, canEdit: ws.visibility === "public_edit" && Boolean(s) };
    }
    if (request.method === "PUT") {
      if (!s) throw new Fail(401, "sign in first to edit a public workspace");
      if (ws.visibility !== "public_edit") throw new Fail(403, "this shared workspace is view-only");
      return saveProjectIntoWorkspace({ request, db, workspaceId: ws.id, userId: s.user, id: pid });
    }
  }

  // POST /api/public/:slug/fork/:projectId
  if (parts.length === 6 && parts[4] === "fork" && request.method === "POST") {
    if (!s) throw new Fail(401, "sign in first to copy this project");
    if (!ws.allow_public_fork) throw new Fail(403, "the workspace owner disabled copying");
    const pid = requireUuid(parts[5], "project id");
    const src = await db
      .prepare("SELECT name, data, size FROM projects WHERE id = ? AND workspace_id = ?")
      .bind(pid, ws.id)
      .first();
    if (!src) throw new Fail(404, "project not found in this shared workspace");
    const targetWs = (await personalWorkspace(db, s.user)) ?? s.workspace;
    const used = await db
      .prepare("SELECT COALESCE(SUM(size), 0) AS n FROM projects WHERE workspace_id = ?")
      .bind(targetWs)
      .first("n");
    if (used + src.size > MAX_WORKSPACE) {
      throw new Fail(413, "your workspace is full; delete projects you no longer need");
    }
    const count = await db
      .prepare("SELECT COUNT(*) AS n FROM projects WHERE workspace_id = ?")
      .bind(targetWs)
      .first("n");
    if (count >= MAX_PROJECTS) {
      throw new Fail(403, `a workspace can hold at most ${MAX_PROJECTS} projects`);
    }
    const newId = crypto.randomUUID();
    const copyName = cleanOptional((await body()).name, 100) || `${src.name} (Copy)`.slice(0, 100);
    await db
      .prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?, 1, ?, ?)")
      .bind(newId, targetWs, copyName, src.data, src.size, Date.now(), s.user)
      .run();
    return { id: newId, name: copyName, workspaceId: targetWs };
  }

  throw new Fail(404, "not found");
}

// ---------------------------------------------------------------- project save helper

async function saveProjectIntoWorkspace({ request, db, workspaceId, userId, id }) {
  const revRaw = request.headers.get("x-voltcad-rev") ?? "";
  if (!/^\d+$/.test(revRaw)) throw new Fail(400, "missing or invalid revision");
  const rev = Number(revRaw);
  const tooLarge = new Fail(413, "the drawing is too large for the workspace; download it to keep it as a file");
  const contentLen = request.headers.get("content-length");
  if (contentLen !== null && Number(contentLen) > MAX_PROJECT) throw tooLarge;
  const data = await readTextLimited(request, MAX_PROJECT);
  const size = new TextEncoder().encode(data).length;
  if (size > MAX_PROJECT) throw tooLarge;
  const used = await db
    .prepare("SELECT COALESCE(SUM(size), 0) AS n FROM projects WHERE workspace_id = ? AND id != ?")
    .bind(workspaceId, id)
    .first("n");
  if (used + size > MAX_WORKSPACE) {
    throw new Fail(413, "the workspace is full; delete projects you no longer need");
  }
  if (rev === 0) {
    const count = await db
      .prepare("SELECT COUNT(*) AS n FROM projects WHERE workspace_id = ?")
      .bind(workspaceId)
      .first("n");
    if (count >= MAX_PROJECTS) throw new Fail(403, `a workspace can hold at most ${MAX_PROJECTS} projects`);
  }
  const name =
    decodeURIComponent(request.headers.get("x-voltcad-name") ?? "")
      .replace(CTRL, "")
      .trim()
      .slice(0, 100) || "Untitled";
  const saved =
    rev === 0
      ? await db
          .prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?, 1, ?, ?) ON CONFLICT DO NOTHING RETURNING rev")
          .bind(id, workspaceId, name, data, size, Date.now(), userId)
          .first()
      : await db
          .prepare(
            "UPDATE projects SET name = ?, data = ?, size = ?, rev = rev + 1, updated = ?, updated_by = ? WHERE id = ? AND workspace_id = ? AND rev = ? RETURNING rev",
          )
          .bind(name, data, size, Date.now(), userId, id, workspaceId, rev)
          .first();
  if (!saved) throw new Fail(409, "someone else changed or deleted this project; use Save As to keep your version");
  return saved;
}

// ---------------------------------------------------------------- authenticated routes

const ID_ROUTES = new Set([
  "POST /switch",
  "POST /join",
  "PATCH /collaborators",
  "DELETE /collaborators",
  "DELETE /members",
  "DELETE /invites",
  "GET /projects",
  "PUT /projects",
  "DELETE /projects",
]);

async function listCollaborators({ db, s, env }) {
  const [members, invites] = await db.batch([
    db
      .prepare(
        `SELECT u.id,
                CASE WHEN u.display_name != '' THEN u.display_name ELSE 'VoltCAD User' END AS displayName,
                m.role,
                m.joined_at AS joinedAt
         FROM members m
         JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = ?
         ORDER BY CASE m.role WHEN 'owner' THEN 0 WHEN 'editor' THEN 1 ELSE 2 END, displayName`,
      )
      .bind(s.workspace),
    s.role === "owner"
      ? db
          .prepare("SELECT id, email_enc, role, created_at FROM invites WHERE workspace_id = ? ORDER BY created_at DESC")
          .bind(s.workspace)
      : db.prepare("SELECT NULL AS id WHERE 0"),
  ]);

  const inviteList = [];
  if (s.role === "owner") {
    for (const inv of invites.results) {
      let label = "Invited user";
      if (inv.email_enc) {
        try {
          const decEmail = await decryptField(inv.email_enc, `voltcad:invite:v1:${s.workspace}`, env);
          if (decEmail) label = maskEmail(decEmail);
        } catch {
          label = "Encrypted invite";
        }
      }
      inviteList.push({ id: inv.id, label, role: inv.role, createdAt: inv.created_at });
    }
  }
  return {
    members: members.results.map((m) => ({
      id: m.id,
      displayName: m.displayName,
      name: m.displayName,
      role: m.role,
      joinedAt: m.joinedAt,
    })),
    invites: inviteList,
  };
}

async function createInvite({ db, s, body, env }) {
  ownerOnly(s);
  const payload = await body();
  const email = clean(payload.email, "The email address", 160).toLowerCase();
  if (!EMAIL_RE.test(email)) throw new Fail(400, "that is not an email address");
  const role = payload.role === "viewer" ? "viewer" : "editor";
  const emailHash = await hashEmail(email, env);

  const alreadyMember = await db
    .prepare(
      "SELECT 1 FROM members m JOIN users u ON u.id = m.user_id WHERE m.workspace_id = ? AND u.email_hash = ?",
    )
    .bind(s.workspace, emailHash)
    .first();
  if (alreadyMember) throw new Fail(409, "this user is already a collaborator in this workspace");

  const invCount = await db
    .prepare("SELECT COUNT(*) AS n FROM invites WHERE workspace_id = ?")
    .bind(s.workspace)
    .first("n");
  if (invCount >= MAX_INVITES) {
    throw new Fail(403, `a workspace can have at most ${MAX_INVITES} pending invitations`);
  }

  const emailEnc = await encryptField(email, `voltcad:invite:v1:${s.workspace}`, env);
  const invId = crypto.randomUUID();
  await db
    .prepare(
      `INSERT INTO invites (id, workspace_id, email_hash, email_enc, role, invited_by, created_at)
       VALUES (?, ?, ?, ?, ?, ?, ?)
       ON CONFLICT(workspace_id, email_hash) DO UPDATE SET role = excluded.role, email_enc = excluded.email_enc`,
    )
    .bind(invId, s.workspace, emailHash, emailEnc, role, s.user, Date.now())
    .run();
  return { id: invId, role };
}

async function removeCollaborator({ db, s, id }) {
  requireUuid(id, "collaborator id");
  if (id !== s.user) ownerOnly(s);
  const gone = await db
    .prepare(
      `DELETE FROM members
       WHERE workspace_id = ?1 AND user_id = ?2
         AND (role != 'owner' OR (SELECT COUNT(*) FROM members WHERE workspace_id = ?1 AND role = 'owner') > 1)`,
    )
    .bind(s.workspace, id)
    .run();
  if (!gone.meta.changes) throw new Fail(409, "a workspace keeps at least one owner");
  if (id === s.user) {
    const nextWs = (await personalWorkspace(db, id)) ?? (await firstWorkspace(db, id)) ?? (await createPersonalWorkspace(db, id, "Personal Workspace"));
    await enter(db, s, nextWs);
  } else {
    await db.prepare("DELETE FROM sessions WHERE user_id = ? AND workspace_id = ?").bind(id, s.workspace).run();
  }
  return {};
}

const routes = {
  async "GET /me"({ db, s, env }) {
    let locale = "id";
    if (s.profileEnc) {
      try {
        const p = await decryptProfile(s.profileEnc, s.user, env);
        if (p?.locale === "en" || p?.locale === "id") locale = p.locale;
      } catch {
        // default locale
      }
    }
    const personalId = await personalWorkspace(db, s.user);
    const [workspaces, invites] = await db.batch([
      db
        .prepare(
          `SELECT w.id, w.name, w.visibility, w.owner_id AS ownerId, m.role
           FROM members m
           JOIN workspaces w ON w.id = m.workspace_id
           WHERE m.user_id = ?
           ORDER BY CASE WHEN w.owner_id = ? THEN 0 ELSE 1 END, w.name`,
        )
        .bind(s.user, s.user),
      s.emailHash
        ? db
            .prepare(
              `SELECT i.id AS inviteId, w.id AS workspaceId, w.name, i.role,
                      CASE WHEN u.display_name != '' THEN u.display_name ELSE 'Workspace Owner' END AS inviterName
               FROM invites i
               JOIN workspaces w ON w.id = i.workspace_id
               LEFT JOIN users u ON u.id = i.invited_by
               WHERE i.email_hash = ?
               ORDER BY i.created_at DESC`,
            )
            .bind(s.emailHash)
        : db.prepare("SELECT NULL AS inviteId WHERE 0"),
    ]);

    return {
      user: {
        id: s.user,
        displayName: s.displayName,
        profileCompleted: s.profileCompleted,
        locale,
      },
      workspace: {
        id: s.workspace,
        name: s.workspaceName,
        description: s.workspaceDescription || "",
        role: s.role,
        isPersonal: s.workspaceOwnerId === s.user || s.workspace === personalId,
        visibility: s.workspaceVisibility || "private",
        shareSlug: s.workspaceShareSlug || null,
        allowPublicFork: s.workspaceAllowFork,
        settings: s.workspaceSettings,
        userPrefs: s.userWorkspacePrefs,
      },
      personalWorkspaceId: personalId,
      workspaces: workspaces.results.map((w) => ({
        id: w.id,
        name: w.name,
        role: w.role,
        visibility: w.visibility || "private",
        isPersonal: w.ownerId === s.user || w.id === personalId,
      })),
      invites: invites.results.map((inv) => ({
        id: inv.workspaceId,
        inviteId: inv.inviteId,
        name: inv.name,
        role: inv.role,
        inviterName: inv.inviterName,
      })),
    };
  },

  async "GET /profile"({ s, env }) {
    let profile = {
      fullName: "",
      email: "",
      role: "",
      organization: "",
      locale: "id",
      showPublicProfile: false,
    };
    if (s.profileEnc) {
      const dec = await decryptProfile(s.profileEnc, s.user, env);
      if (dec) profile = { ...profile, ...dec };
    }
    return {
      displayName: s.displayName === "VoltCAD User" && !s.profileCompleted ? "" : s.displayName,
      fullName: profile.fullName || "",
      email: profile.email || "",
      role: profile.role || "",
      organization: profile.organization || "",
      locale: profile.locale === "en" ? "en" : "id",
      showPublicProfile: Boolean(profile.showPublicProfile),
      profileCompleted: s.profileCompleted,
      encryption: "AES-256-GCM",
    };
  },

  async "PUT /profile"({ db, s, body, env }) {
    const input = await body();
    const displayName = clean(input.displayName, "Display name", 50);
    if (displayName.length < 2) throw new Fail(400, "Display name must have at least 2 characters");
    if (EMAIL_RE.test(displayName)) {
      throw new Fail(400, "Display name cannot be an email address; choose a public name or handle");
    }
    const fullName = clean(input.fullName, "Full name", 100);
    const role = cleanOptional(input.role, 60);
    const organization = cleanOptional(input.organization, 100);
    const locale = input.locale === "en" ? "en" : "id";
    const showPublicProfile = Boolean(input.showPublicProfile);

    let verifiedEmail = "";
    if (s.profileEnc) {
      try {
        const existing = await decryptProfile(s.profileEnc, s.user, env);
        if (existing?.email) verifiedEmail = existing.email;
      } catch {
        verifiedEmail = "";
      }
    }
    const encrypted = await encryptProfile(
      {
        fullName,
        email: verifiedEmail,
        role,
        organization,
        locale,
        showPublicProfile,
      },
      s.user,
      env,
    );
    const now = Date.now();
    await db
      .prepare(
        `UPDATE users
         SET display_name = ?,
             name = ?,
             email = '',
             profile_enc = ?,
             profile_completed = 1,
             updated_at = ?
         WHERE id = ?`,
      )
      .bind(displayName, displayName, encrypted, now, s.user)
      .run();

    return {
      displayName,
      fullName,
      role,
      organization,
      locale,
      showPublicProfile,
      profileCompleted: true,
      encryption: "AES-256-GCM",
    };
  },

  async "POST /logout"({ db, s }) {
    await db.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(s.hash).run();
    return json({}, 200, { "set-cookie": cookie("session", "", 0) });
  },

  async "POST /logout-all"({ db, s }) {
    await db.prepare("DELETE FROM sessions WHERE user_id = ?").bind(s.user).run();
    return json({}, 200, { "set-cookie": cookie("session", "", 0) });
  },

  async "POST /switch"({ db, s, id }) {
    requireUuid(id, "workspace id");
    if (!(await db.prepare("SELECT 1 FROM members WHERE workspace_id = ? AND user_id = ?").bind(id, s.user).first())) {
      throw new Fail(404, "no such workspace");
    }
    await enter(db, s, id);
    return {};
  },

  async "GET /workspace/settings"({ s }) {
    return {
      workspace: {
        id: s.workspace,
        name: s.workspaceName,
        description: s.workspaceDescription || "",
        role: s.role,
        visibility: s.workspaceVisibility || "private",
        shareSlug: s.workspaceShareSlug || null,
        allowPublicFork: s.workspaceAllowFork,
        settings: s.workspaceSettings,
      },
      userPrefs: s.userWorkspacePrefs,
    };
  },

  async "PUT /workspace/settings"({ db, s, body }) {
    const input = await body();
    const wantsOwnerUpdate =
      input.name !== undefined ||
      input.description !== undefined ||
      input.visibility !== undefined ||
      input.allowPublicFork !== undefined ||
      input.settings !== undefined;

    if (wantsOwnerUpdate) {
      ownerOnly(s);
      const name = input.name !== undefined ? clean(input.name, "Workspace name", 100) : s.workspaceName;
      const description =
        input.description !== undefined ? cleanOptional(input.description, 240) : s.workspaceDescription || "";
      const visibility =
        input.visibility !== undefined
          ? ["private", "public_view", "public_edit"].includes(input.visibility)
            ? input.visibility
            : (() => {
                throw new Fail(400, "invalid workspace visibility");
              })()
          : s.workspaceVisibility || "private";
      const allowPublicFork =
        input.allowPublicFork !== undefined ? (input.allowPublicFork ? 1 : 0) : s.workspaceAllowFork ? 1 : 0;
      const nextSettings =
        input.settings !== undefined
          ? sanitizeWorkspaceSettings({ ...s.workspaceSettings, ...input.settings })
          : s.workspaceSettings;

      let shareSlug = s.workspaceShareSlug || null;
      if (visibility !== "private" && !shareSlug) {
        shareSlug = random(12);
      } else if (visibility === "private") {
        shareSlug = null;
      }

      await db
        .prepare(
          `UPDATE workspaces
           SET name = ?, description = ?, visibility = ?, share_slug = ?, allow_public_fork = ?, settings_json = ?
           WHERE id = ?`,
        )
        .bind(name, description, visibility, shareSlug, allowPublicFork, JSON.stringify(nextSettings), s.workspace)
        .run();
    }

    let savedUserPrefs = s.userWorkspacePrefs;
    if (input.userPrefs !== undefined) {
      savedUserPrefs = sanitizeUserWorkspacePrefs({ ...s.userWorkspacePrefs, ...input.userPrefs });
      await db
        .prepare(
          `INSERT INTO user_workspace_prefs (user_id, workspace_id, prefs_json, updated_at)
           VALUES (?, ?, ?, ?)
           ON CONFLICT(user_id, workspace_id) DO UPDATE SET prefs_json = excluded.prefs_json, updated_at = excluded.updated_at`,
        )
        .bind(s.user, s.workspace, JSON.stringify(savedUserPrefs), Date.now())
        .run();
    }

    const updated = await db
      .prepare("SELECT id, name, description, visibility, share_slug, allow_public_fork, settings_json FROM workspaces WHERE id = ?")
      .bind(s.workspace)
      .first();

    return {
      workspace: {
        id: updated.id,
        name: updated.name,
        description: updated.description || "",
        role: s.role,
        visibility: updated.visibility,
        shareSlug: updated.share_slug || null,
        allowPublicFork: Boolean(updated.allow_public_fork),
        settings: sanitizeWorkspaceSettings(parseJsonObject(updated.settings_json)),
      },
      userPrefs: savedUserPrefs,
    };
  },

  async "POST /workspace/share-link"({ db, s }) {
    ownerOnly(s);
    const slug = random(12);
    const vis = s.workspaceVisibility === "public_edit" ? "public_edit" : "public_view";
    await db
      .prepare("UPDATE workspaces SET share_slug = ?, visibility = ? WHERE id = ?")
      .bind(slug, vis, s.workspace)
      .run();
    return { shareSlug: slug, visibility: vis, shareUrl: `/s/${slug}` };
  },

  async "DELETE /workspace/share-link"({ db, s }) {
    ownerOnly(s);
    await db
      .prepare("UPDATE workspaces SET share_slug = NULL, visibility = 'private' WHERE id = ?")
      .bind(s.workspace)
      .run();
    return { shareSlug: null, visibility: "private" };
  },

  /** Accept an invitation: matched via HMAC email_hash against the verified Google account. */
  async "POST /join"({ db, s, id }) {
    requireUuid(id, "workspace id");
    if (!s.emailHash) throw new Fail(400, "your account has no email hash");
    const inv = await db
      .prepare("SELECT id, role, invited_by FROM invites WHERE workspace_id = ? AND email_hash = ?")
      .bind(id, s.emailHash)
      .first();
    if (!inv) throw new Fail(404, "this invitation is no longer valid");
    await db.batch([
      db
        .prepare(
          `INSERT INTO members (workspace_id, user_id, role, invited_by, joined_at)
           VALUES (?, ?, ?, ?, ?)
           ON CONFLICT(workspace_id, user_id) DO NOTHING`,
        )
        .bind(id, s.user, inv.role === "viewer" ? "viewer" : "editor", inv.invited_by ?? null, Date.now()),
      db.prepare("DELETE FROM invites WHERE id = ?").bind(inv.id),
    ]);
    await enter(db, s, id);
    return {};
  },

  async "GET /collaborators"({ db, s, env }) {
    return listCollaborators({ db, s, env });
  },

  async "GET /members"({ db, s, env }) {
    return listCollaborators({ db, s, env });
  },

  async "POST /collaborators/invite"({ db, s, body, env }) {
    return createInvite({ db, s, body, env });
  },

  async "POST /invites"({ db, s, body, env }) {
    return createInvite({ db, s, body, env });
  },

  async "PATCH /collaborators"({ db, s, id, body }) {
    ownerOnly(s);
    requireUuid(id, "collaborator id");
    if (id === s.user) throw new Fail(409, "owner cannot change their own owner role");
    const role = (await body()).role;
    if (role !== "editor" && role !== "viewer") throw new Fail(400, "role must be editor or viewer");
    const res = await db
      .prepare("UPDATE members SET role = ? WHERE workspace_id = ? AND user_id = ? AND role != 'owner'")
      .bind(role, s.workspace, id)
      .run();
    if (!res.meta.changes) throw new Fail(404, "collaborator not found");
    return { id, role };
  },

  async "DELETE /collaborators"({ db, s, id }) {
    return removeCollaborator({ db, s, id });
  },

  async "DELETE /members"({ db, s, id }) {
    return removeCollaborator({ db, s, id });
  },

  async "DELETE /invites"({ db, s, id, env }) {
    ownerOnly(s);
    if (!id) throw new Fail(400, "missing invite id");
    if (UUID.test(id)) {
      await db.prepare("DELETE FROM invites WHERE workspace_id = ? AND id = ?").bind(s.workspace, id).run();
    } else {
      const h = await hashEmail(id.toLowerCase(), env);
      await db.prepare("DELETE FROM invites WHERE workspace_id = ? AND email_hash = ?").bind(s.workspace, h).run();
    }
    return {};
  },

  async "GET /projects"({ db, s, id, url }) {
    if (id) {
      requireUuid(id, "project id");
      const p = await db
        .prepare("SELECT name, rev, data FROM projects WHERE id = ? AND workspace_id = ?")
        .bind(id, s.workspace)
        .first();
      if (!p) throw new Fail(404, "this project is not in your workspace (any more)");
      return { ...p, canEdit: s.role !== "viewer" };
    }
    const hasPagination =
      url.searchParams.has("limit") || url.searchParams.has("offset") || url.searchParams.has("q");
    const limit = Math.min(Math.max(Number(url.searchParams.get("limit") || 20) || 20, 1), 50);
    const offset = Math.max(Number(url.searchParams.get("offset") || 0) || 0, 0);
    const q = cleanOptional(url.searchParams.get("q") || "", 100).toLowerCase();

    const where = q ? "p.workspace_id = ? AND LOWER(p.name) LIKE ?" : "p.workspace_id = ?";
    const countStmt = q
      ? db.prepare(`SELECT COUNT(*) AS n FROM projects p WHERE ${where}`).bind(s.workspace, `%${q}%`)
      : db.prepare(`SELECT COUNT(*) AS n FROM projects p WHERE ${where}`).bind(s.workspace);
    const listStmt = q
      ? db
          .prepare(
            `SELECT p.id, p.name, p.updated,
                    CASE WHEN u.display_name != '' THEN u.display_name ELSE 'VoltCAD User' END AS by
             FROM projects p JOIN users u ON u.id = p.updated_by
             WHERE ${where}
             ORDER BY p.updated DESC
             LIMIT ? OFFSET ?`,
          )
          .bind(s.workspace, `%${q}%`, limit, offset)
      : db
          .prepare(
            `SELECT p.id, p.name, p.updated,
                    CASE WHEN u.display_name != '' THEN u.display_name ELSE 'VoltCAD User' END AS by
             FROM projects p JOIN users u ON u.id = p.updated_by
             WHERE ${where}
             ORDER BY p.updated DESC
             LIMIT ? OFFSET ?`,
          )
          .bind(s.workspace, limit, offset);

    const [totalRow, listRes] = await db.batch([countStmt, listStmt]);
    const total = Number(totalRow.results[0]?.n || 0);
    const items = listRes.results;
    if (!hasPagination && url.searchParams.get("format") === "legacy") {
      return items;
    }
    return {
      items,
      total,
      limit,
      offset,
      hasMore: offset + items.length < total,
      nextOffset: offset + items.length,
    };
  },

  /** Save. `x-voltcad-rev` is the revision the change is based on (0: a new project); an outdated one is refused. */
  async "PUT /projects"({ request, db, s, id }) {
    editorOrOwnerOnly(s);
    requireUuid(id, "project id");
    return saveProjectIntoWorkspace({ request, db, workspaceId: s.workspace, userId: s.user, id });
  },

  async "DELETE /projects"({ db, s, id }) {
    editorOrOwnerOnly(s);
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
    if (!["GET", "POST", "PUT", "PATCH", "DELETE"].includes(request.method)) {
      throw new Fail(405, "method not allowed");
    }
    const parts = url.pathname.split("/").map(decodeURIComponent);

    // Public shared workspace routes (GET is unauthenticated; POST fork & PUT public_edit require auth + origin check).
    if (parts[1] === "api" && parts[2] === "public" && parts.length >= 4 && parts.length <= 6) {
      if (request.method !== "GET") {
        if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
        const fetchSite = request.headers.get("sec-fetch-site");
        if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
      }
      let s = null;
      try {
        s = await session(request, env.DB);
      } catch {
        s = null;
      }
      const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
      const out = await handlePublicRoute({ request, db: env.DB, s, parts, url, body });
      return json(out);
    }

    // Two-segment fixed sub-routes under /api:
    if (parts.length === 4 && parts[2] === "workspace" && parts[3] === "settings") {
      if (request.method !== "GET") {
        if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
        const fetchSite = request.headers.get("sec-fetch-site");
        if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
      }
      const route = `${request.method} /workspace/settings`;
      if (!Object.hasOwn(routes, route)) throw new Fail(404, "not found");
      const s = await session(request, env.DB);
      if (request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
        throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
      }
      const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
      return json(await routes[route]({ request, db: env.DB, s, body, env, url }));
    }

    if (parts.length === 4 && parts[2] === "workspace" && parts[3] === "share-link") {
      if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
      const fetchSite = request.headers.get("sec-fetch-site");
      if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
      const route = `${request.method} /workspace/share-link`;
      if (!Object.hasOwn(routes, route)) throw new Fail(404, "not found");
      const s = await session(request, env.DB);
      if (request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
        throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
      }
      return json(await routes[route]({ db: env.DB, s }));
    }

    if (parts.length === 4 && parts[2] === "collaborators" && parts[3] === "invite") {
      if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
      const fetchSite = request.headers.get("sec-fetch-site");
      if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
      if (request.method !== "POST") throw new Fail(404, "not found");
      const s = await session(request, env.DB);
      if (request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
        throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
      }
      const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
      return json(await routes["POST /collaborators/invite"]({ db: env.DB, s, body, env }));
    }

    if (parts.length === 5 && parts[2] === "collaborators" && parts[3] === "invite" && request.method === "DELETE") {
      if (request.headers.get("origin") !== url.origin) throw new Fail(403, "wrong origin");
      const fetchSite = request.headers.get("sec-fetch-site");
      if (fetchSite && fetchSite !== "same-origin") throw new Fail(403, "wrong origin");
      const s = await session(request, env.DB);
      if (request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`) {
        throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
      }
      return json(await routes["DELETE /invites"]({ db: env.DB, s, id: parts[4], env }));
    }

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
    if (
      !["GET /me", "GET /profile", "PUT /profile", "POST /logout", "POST /logout-all"].includes(route) &&
      request.headers.get("x-voltcad-scope") !== `${s.user}:${s.workspace}`
    ) {
      throw new Fail(409, "you switched workspace or account in another tab; download your work if needed, then reload this page");
    }
    const body = () => request.json().catch(() => ({})).then((b) => b ?? {});
    const out = await routes[route]({ request, db: env.DB, s, id, body, env, url });
    return out instanceof Response ? out : json(out);
  } catch (e) {
    if (e instanceof Fail) return json({ error: e.message }, e.status);
    if (typeof e?.status === "number") return json({ error: e.message }, e.status);
    if (e instanceof URIError) return json({ error: "bad request" }, 400);
    console.error(e);
    return json({ error: "something went wrong on the server" }, 500);
  }
}
