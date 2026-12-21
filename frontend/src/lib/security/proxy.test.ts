// @vitest-environment node
import { NextRequest } from "next/server";
import { describe, expect, it } from "vitest";

import { config, proxy } from "@/proxy";

const url = (path: string) => `https://toko.example${path}`;

describe("proxy.ts", () => {
  it("redirects_admin_without_cookie_to_login", () => {
    const response = proxy(new NextRequest(url("/admin/pesanan?x=1")));
    expect(response.status).toBe(307);
    expect(response.headers.get("location")).toBe(
      url(`/admin/login?next=${encodeURIComponent("/admin/pesanan?x=1")}`),
    );
  });

  it("passes_login_and_sets_csp_with_a_fresh_nonce_per_request", () => {
    const a = proxy(new NextRequest(url("/admin/login")));
    const b = proxy(new NextRequest(url("/admin/login")));
    const cspA = a.headers.get("Content-Security-Policy") ?? "";
    const cspB = b.headers.get("Content-Security-Policy") ?? "";
    expect(cspA).toContain("frame-ancestors 'none'");
    expect(cspA).not.toBe(cspB);
    expect(a.status).toBe(200);
  });

  it("passes_admin_with_a_session_cookie_even_on_login", () => {
    const headers = { cookie: "__Host-admin_session=abc" };
    expect(proxy(new NextRequest(url("/admin"), { headers })).status).toBe(200);
    expect(proxy(new NextRequest(url("/admin/login"), { headers })).status).toBe(200);
  });

  it("only_matches_admin_paths", () => {
    expect(config.matcher).toEqual(["/admin/:path*"]);
  });
});
