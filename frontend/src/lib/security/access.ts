import { safeNext } from "./safe-next";

/** Keputusan akses Proxy: teruskan atau alihkan. */
export type AccessDecision = { kind: "next" } | { kind: "redirect"; to: string };

/** Nama cookie sesi admin (API SPEC-006). */
export const SESSION_COOKIE = "__Host-admin_session";
/** Jalur halaman masuk admin. */
export const LOGIN_PATH = "/admin/login";

function isAdminPath(pathname: string): boolean {
  return pathname === "/admin" || pathname.startsWith("/admin/");
}

/**
 * Keputusan akses murni untuk `/admin/*`. Hanya memeriksa keberadaan cookie sesi;
 * otorisasi sebenarnya tetap di API. Jalur di luar `/admin` tidak pernah dialihkan.
 */
export function decideAdminAccess(
  pathname: string,
  search: string,
  hasSessionCookie: boolean,
): AccessDecision {
  if (!isAdminPath(pathname)) return { kind: "next" };
  if (pathname === LOGIN_PATH || pathname === `${LOGIN_PATH}/`) return { kind: "next" };
  if (hasSessionCookie) return { kind: "next" };
  const next = safeNext(`${pathname}${search}`);
  return { kind: "redirect", to: `${LOGIN_PATH}?next=${encodeURIComponent(next)}` };
}
