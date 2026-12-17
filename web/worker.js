// Worker entry: /api/* goes to the same handler the Pages Function used; everything else is served as static assets
// with canonical host enforcement, /s/:slug SPA rewrite for shared workspaces, and security headers.
import { hostAllowed, onRequest } from "./functions/api/[[path]].js";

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
    const url = new URL(request.url);
    if (!hostAllowed(url, env)) {
      return new Response("Forbidden host", {
        status: 403,
        headers: { "content-type": "text/plain; charset=utf-8", "x-content-type-options": "nosniff" },
      });
    }
    const { pathname } = url;
    if (pathname === "/api" || pathname.startsWith("/api/")) return onRequest({ request, env });

    const assetReq = pathname.startsWith("/s/")
      ? new Request(new URL("/index.html", url), request)
      : request;
    const res = await env.ASSETS.fetch(assetReq);
    const headers = new Headers(res.headers);
    headers.set("X-Content-Type-Options", "nosniff");
    headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
    headers.set("X-Frame-Options", "DENY");
    headers.set("Cross-Origin-Resource-Policy", "same-origin");
    headers.set("Cross-Origin-Opener-Policy", "same-origin");
    headers.set("Strict-Transport-Security", "max-age=31536000; includeSubDomains");
    headers.set("Permissions-Policy", "camera=(), microphone=(), geolocation=(), payment=(), usb=()");
    headers.set("Content-Security-Policy", CSP);
    if (pathname === "/" || pathname === "/index.html" || pathname.startsWith("/s/")) {
      headers.set("Cache-Control", "no-cache");
    } else if (pathname.startsWith("/pkg/") || pathname.startsWith("/content/")) {
      headers.set("Cache-Control", "public, max-age=300, must-revalidate");
    }
    return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
  },
};
