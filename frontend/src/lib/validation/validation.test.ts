import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import {
  changePasswordSchema,
  loginSchema,
  passwordLength,
  passwordSchema,
  totpSchema,
} from "./index";

type Case = { name: string; text: string; length: number; ok: boolean };
const fixture = JSON.parse(
  readFileSync(resolve(process.cwd(), "../tools/fixtures/password-length.json"), "utf8"),
) as { cases: Case[] };

describe("passwordSchema (P10)", () => {
  it("matches_the_shared_backend_fixture", () => {
    expect(fixture.cases.length).toBeGreaterThan(8);
    for (const c of fixture.cases) {
      expect(passwordLength(c.text), c.name).toBe(c.length);
      expect(passwordSchema.safeParse(c.text).success, c.name).toBe(c.ok);
    }
  });

  it("accepts_iff_nfkc_code_point_length_is_in_12_to_128", async () => {
    await fc.assert(
      fc.property(fc.string({ maxLength: 200 }), (text) => {
        const n = Array.from(text.normalize("NFKC")).length;
        expect(passwordSchema.safeParse(text).success).toBe(n >= 12 && n <= 128);
      }),
      { numRuns: 500 },
    );
  });

  it("covers_boundaries_11_12_128_129", () => {
    for (const [n, ok] of [
      [11, false],
      [12, true],
      [128, true],
      [129, false],
    ] as const) {
      expect(passwordSchema.safeParse("k".repeat(n)).success).toBe(ok);
    }
  });
});

describe("other schemas", () => {
  it("login_requires_valid_email_and_non_empty_password", () => {
    expect(loginSchema.safeParse({ email: "a@b.co", password: "x" }).success).toBe(true);
    expect(loginSchema.safeParse({ email: "", password: "x" }).success).toBe(false);
    expect(loginSchema.safeParse({ email: "bukan-email", password: "x" }).success).toBe(false);
    expect(loginSchema.safeParse({ email: "a@b.co", password: "" }).success).toBe(false);
  });

  it("totp_is_exactly_six_digits", () => {
    expect(totpSchema.safeParse("123456").success).toBe(true);
    for (const bad of ["12345", "1234567", "12345a", " 12345", ""])
      expect(totpSchema.safeParse(bad).success).toBe(false);
  });

  it("change_password_requires_matching_repeat", () => {
    const base = { currentPassword: "lama", newPassword: "kata sandi baru yang panjang" };
    expect(
      changePasswordSchema.safeParse({ ...base, repeatPassword: base.newPassword }).success,
    ).toBe(true);
    const bad = changePasswordSchema.safeParse({ ...base, repeatPassword: "beda" });
    expect(bad.success).toBe(false);
  });
});
