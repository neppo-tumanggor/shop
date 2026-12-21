import { NextResponse, type NextRequest } from "next/server";

import { SESSION_COOKIE, buildCsp, decideAdminAccess, newNonce } from "@/lib/security";

/**
 * Proxy Next.js 16 (pengganti `middleware.ts`) untuk `/admin/*`: mengalihkan pengunjung tanpa
 * cookie sesi ke halaman masuk dan memasang CSP dengan nonce per permintaan. Hanya memeriksa
 * keberadaan cookie; otorisasi sebenarnya tetap di API.
 */
export function proxy(request: NextRequest): NextResponse {
  const { pathname, search } = request.nextUrl;
  const decision = decideAdminAccess(pathname, search, request.cookies.has(SESSION_COOKIE));
  if (decision.kind === "redirect") {
    return NextResponse.redirect(new URL(decision.to, request.url));
  }
  const nonce = newNonce();
  const csp = buildCsp(nonce, { dev: process.env.NODE_ENV !== "production" });
  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  headers.set("Content-Security-Policy", csp);
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("Content-Security-Policy", csp);
  return response;
}

// Hanya `/admin/*`: toko tetap statis; `_next/*`, `/api/*`, dan `/internal/*` tidak melewati Proxy.
export const config = { matcher: ["/admin/:path*"] };
