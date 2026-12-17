// Strong cryptographic helpers for VoltCAD D1 storage (Web Crypto API: AES-256-GCM + HKDF + HMAC-SHA-256).
// Every encrypted blob binds Additional Authenticated Data (AAD) to the owning entity ID so ciphertext cannot be swapped across users.

const enc = new TextEncoder();
const dec = new TextDecoder();

export const toB64Url = (bytes) =>
  btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");

export const fromB64Url = (text) => {
  if (typeof text !== "string" || !text) throw new Error("invalid base64url");
  const b64 = text.replaceAll("-", "+").replaceAll("_", "/");
  const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
  return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
};

function decodeKeyMaterial(raw) {
  if (typeof raw !== "string" || !raw.trim()) return null;
  const trimmed = raw.trim();
  if (/^[0-9a-fA-F]{64}$/.test(trimmed)) {
    const out = new Uint8Array(32);
    for (let i = 0; i < 32; i++) out[i] = parseInt(trimmed.slice(i * 2, i * 2 + 2), 16);
    return out;
  }
  try {
    const bytes = fromB64Url(trimmed);
    if (bytes.length === 32) return bytes;
  } catch {
    // fall through
  }
  return null;
}

async function masterBytes(env) {
  const bytes = decodeKeyMaterial(env?.PROFILE_ENCRYPTION_KEY);
  if (bytes) return bytes;
  // In explicit local dev mode without a secret, derive a non-production dev key; otherwise refuse in production.
  if (env?.DEV_MODE === "1" || (!env?.ALLOWED_HOSTS && env?.ALLOW_EPHEMERAL_DEV_KEY === "1")) {
    const digest = await crypto.subtle.digest("SHA-256", enc.encode("voltcad-local-dev-only-key"));
    return new Uint8Array(digest);
  }
  const err = new Error("Profile encryption key is not configured on this server");
  err.status = 503;
  throw err;
}

async function deriveSubkey(master, info, algorithm, usages) {
  const baseKey = await crypto.subtle.importKey("raw", master, "HKDF", false, ["deriveKey"]);
  return crypto.subtle.deriveKey(
    { name: "HKDF", hash: "SHA-256", salt: enc.encode("voltcad-crypto-v1"), info: enc.encode(info) },
    baseKey,
    algorithm,
    false,
    usages,
  );
}

async function aesKey(env) {
  const master = await masterBytes(env);
  return deriveSubkey(master, "voltcad-aes256-gcm-v1", { name: "AES-GCM", length: 256 }, ["encrypt", "decrypt"]);
}

async function hmacKey(env) {
  const explicit = decodeKeyMaterial(env?.EMAIL_HMAC_KEY);
  if (explicit) {
    return crypto.subtle.importKey("raw", explicit, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  }
  const master = await masterBytes(env);
  return deriveSubkey(master, "voltcad-email-hmac-v1", { name: "HMAC", hash: "SHA-256", length: 256 }, ["sign"]);
}

export async function hashEmail(email, env) {
  const norm = typeof email === "string" ? email.trim().toLowerCase() : "";
  if (!norm) throw new Error("empty email");
  const key = await hmacKey(env);
  const sig = await crypto.subtle.sign("HMAC", key, enc.encode(norm));
  return toB64Url(new Uint8Array(sig));
}

export async function encryptField(plaintext, aad, env) {
  const key = await aesKey(env);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const ct = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv, additionalData: enc.encode(aad) },
    key,
    enc.encode(String(plaintext ?? "")),
  );
  return `v1:${toB64Url(iv)}:${toB64Url(new Uint8Array(ct))}`;
}

export async function decryptField(token, aad, env) {
  if (typeof token !== "string" || !token) return null;
  const parts = token.split(":");
  if (parts.length !== 3 || parts[0] !== "v1") throw new Error("unsupported ciphertext version");
  const iv = fromB64Url(parts[1]);
  const ct = fromB64Url(parts[2]);
  const key = await aesKey(env);
  const pt = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv, additionalData: enc.encode(aad) },
    key,
    ct,
  );
  return dec.decode(pt);
}

export async function encryptProfile(profileObj, userId, env) {
  return encryptField(JSON.stringify(profileObj), `voltcad:profile:v1:${userId}`, env);
}

export async function decryptProfile(token, userId, env) {
  if (!token) return null;
  const jsonText = await decryptField(token, `voltcad:profile:v1:${userId}`, env);
  return jsonText ? JSON.parse(jsonText) : null;
}

export function maskEmail(email) {
  if (typeof email !== "string" || !email.includes("@")) return "***";
  const [local, domain] = email.split("@");
  const head = local.slice(0, Math.min(2, local.length));
  return `${head}***@${domain}`;
}
