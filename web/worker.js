// Worker entry: /api/* goes to the same handler the Pages Function used; everything else is served as static assets
// with security headers and cache rules suitable for the WASM app.
import { onRequest } from "./functions/api/[[path]].js";

const CSP = [
  "default-src 'self'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "connect-src 'self' https://raw.githubusercontent.com https://api.anthropic.com",
  "frame-ancestors 'none'",
  "base-uri 'self'",
  "form-action 'self'",
].join("; ");

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    if (pathname === "/api" || pathname.startsWith("/api/")) return onRequest({ request, env });
    const res = await env.ASSETS.fetch(request);
    const headers = new Headers(res.headers);
    headers.set("X-Content-Type-Options", "nosniff");
    headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
    headers.set("X-Frame-Options", "DENY");
    headers.set("Content-Security-Policy", CSP);
    if (pathname === "/" || pathname === "/index.html") {
      headers.set("Cache-Control", "no-cache");
    } else if (pathname.startsWith("/pkg/") || pathname.startsWith("/content/")) {
      headers.set("Cache-Control", "public, max-age=300, must-revalidate");
    }
    return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
  },
};
