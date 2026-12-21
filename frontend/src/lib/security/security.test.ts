import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import { decideAdminAccess } from "./access";
import { buildCsp, newNonce } from "./csp";
import { safeNext } from "./safe-next";

const ORIGIN = "https://toko.example";

describe("safeNext (P3)", () => {
  it("keeps_valid_admin_paths_unchanged", () => {
    for (const ok of [
      "/admin",
      "/admin/orders",
      "/admin/orders?x=1",
      "/admin/a/b?x=1&y=2#top",
      "/admin?tab=1",
    ]) {
      expect(safeNext(ok)).toBe(ok);
    }
  });

  it("rejects_known_attack_strings", () => {
    const bad = [
      "//evil.com",
      "/\\evil.com",
      "https://evil.com/admin",
      "javascript:alert(1)",
      "/admin/../x",
      "/administrator",
      "/admin//evil.com",
      "/admin\\evil",
      "/admin/\u0000x",
      "/admin/\nx",
      "admin/x",
      "",
      "/",
      "/x/admin",
      `/admin/${"a".repeat(5000)}`,
    ];
    for (const input of bad) expect(safeNext(input)).toBe("/admin");
  });

  it("handles_non_string_input", () => {
    expect(safeNext(null)).toBe("/admin");
    expect(safeNext(undefined)).toBe("/admin");
  });

  it("always_returns_a_same_origin_admin_path_for_any_input", async () => {
    const attackish = fc.oneof(
      fc.string(),
      fc.string({ unit: "binary" }),
      fc
        .constantFrom(
          "//",
          "\\",
          "https://",
          "javascript:",
          "/admin/",
          "..",
          "%2e%2e",
          "%2f",
          "\t",
          "\u0000",
        )
        .chain((p) => fc.string().map((s) => `${p}${s}`)),
      fc.string().map((s) => `/admin/${s}`),
    );
    await fc.assert(
      fc.property(attackish, (input) => {
        const out = safeNext(input);
        expect(
          out === "/admin" ||
            out.startsWith("/admin/") ||
            out.startsWith("/admin?") ||
            out.startsWith("/admin#"),
        ).toBe(true);
        expect(out.startsWith("//")).toBe(false);
        expect(out).not.toContain("\\");
        expect(new URL(out, ORIGIN).origin).toBe(ORIGIN);
        const path = new URL(out, ORIGIN).pathname;
        expect(path === "/admin" || path.startsWith("/admin/")).toBe(true);
      }),
      { numRuns: 1000 },
    );
  });
});

describe("decideAdminAccess (P8)", () => {
  it("passes_login_with_or_without_cookie", () => {
    expect(decideAdminAccess("/admin/login", "", false)).toEqual({ kind: "next" });
    expect(decideAdminAccess("/admin/login", "?next=/admin", true)).toEqual({ kind: "next" });
  });

  it("passes_everything_with_a_cookie", async () => {
    await fc.assert(
      fc.property(fc.string(), (suffix) => {
        expect(decideAdminAccess(`/admin/${suffix}`, "", true)).toEqual({ kind: "next" });
      }),
    );
  });

  it("redirects_admin_paths_without_cookie_to_login_with_safe_next", () => {
    expect(decideAdminAccess("/admin", "", false)).toEqual({
      kind: "redirect",
      to: "/admin/login?next=%2Fadmin",
    });
    expect(decideAdminAccess("/admin/pesanan", "?s=1", false)).toEqual({
      kind: "redirect",
      to: `/admin/login?next=${encodeURIComponent("/admin/pesanan?s=1")}`,
    });
  });

  it("never_redirects_paths_outside_admin", async () => {
    await fc.assert(
      fc.property(fc.string(), fc.boolean(), (path, cookie) => {
        fc.pre(!(path === "/admin" || path.startsWith("/admin/")));
        expect(decideAdminAccess(path, "", cookie)).toEqual({ kind: "next" });
      }),
    );
    expect(decideAdminAccess("/administrator", "", false)).toEqual({ kind: "next" });
  });

  it("redirect_target_is_always_the_login_page_for_any_admin_path", async () => {
    await fc.assert(
      fc.property(fc.string(), fc.string(), (suffix, search) => {
        const decision = decideAdminAccess(`/admin/${suffix}`, search, false);
        if (decision.kind === "redirect")
          expect(decision.to.startsWith("/admin/login?next=")).toBe(true);
      }),
    );
  });
});

describe("CSP (P11)", () => {
  it("differs_between_nonces_only_in_the_nonce", async () => {
    await fc.assert(
      fc.property(
        fc.stringMatching(/^[A-Za-z0-9+/]{22}==$/),
        fc.stringMatching(/^[A-Za-z0-9+/]{22}==$/),
        (a, b) => {
          fc.pre(a !== b);
          const ca = buildCsp(a, { dev: false });
          const cb = buildCsp(b, { dev: false });
          expect(ca).not.toBe(cb);
          expect(ca.replaceAll(a, "N")).toBe(cb.replaceAll(b, "N"));
        },
      ),
    );
  });

  it("has_a_strict_script_src_in_production_and_the_fixed_directives", () => {
    const csp = buildCsp("abc", { dev: false });
    const script = csp.split("; ").find((d) => d.startsWith("script-src")) ?? "";
    expect(script).toContain("'nonce-abc'");
    expect(script).not.toContain("'unsafe-inline'");
    expect(script).not.toContain("'unsafe-eval'");
    for (const d of ["frame-ancestors 'none'", "object-src 'none'", "base-uri 'self'"])
      expect(csp).toContain(d);
    expect(buildCsp("abc", { dev: true })).toContain("'unsafe-eval'");
  });

  it("generates_unique_128_bit_nonces", () => {
    const seen = new Set<string>();
    for (let i = 0; i < 10_000; i += 1) {
      const nonce = newNonce();
      expect(atob(nonce).length).toBeGreaterThanOrEqual(16);
      seen.add(nonce);
    }
    expect(seen.size).toBe(10_000);
  });
});
