// @vitest-environment node
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

import { ESLint } from "eslint";
import tseslint from "typescript-eslint";
import { describe, expect, it } from "vitest";

/** ESLint dengan konfigurasi proyek, tanpa aturan bertipe (berkas uji fiktif tidak ada di proyek TS). */
const eslint = new ESLint({
  cwd: process.cwd(),
  overrideConfig: [
    { ...tseslint.configs.disableTypeChecked, files: ["**/*.{ts,tsx}"] },
    // Aturan yang butuh berkas nyata di disk (resolusi impor) dimatikan; yang diuji adalah aturan sintaks.
    { rules: { "import/no-cycle": "off", "import/no-unresolved": "off" } },
  ],
  warnIgnored: false,
});

async function rules(code: string, file: string): Promise<string[]> {
  const [result] = await eslint.lintText(code, { filePath: resolve(process.cwd(), file) });
  return (result?.messages ?? [])
    .filter((m) => m.ruleId && !m.ruleId.startsWith("@typescript-eslint"))
    .map((m) => m.ruleId ?? "");
}

describe("aturan ESLint (TC-095)", () => {
  it("forbids_a_feature_importing_another_feature", async () => {
    expect(
      await rules(
        'import { X } from "@/features/admin-shell";\nexport const a = X;',
        "src/features/admin-auth/a.ts",
      ),
    ).toContain("no-restricted-imports");
    expect(
      await rules(
        'import { X } from "../admin-shell/nav";\nexport const a = X;',
        "src/features/admin-auth/a.ts",
      ),
    ).toContain("no-restricted-imports");
    expect(
      await rules(
        'import { X } from "@/lib/cn";\nexport const a = X;',
        "src/features/admin-auth/a.ts",
      ),
    ).not.toContain("no-restricted-imports");
  });

  it("forbids_fetch_outside_lib_api_but_allows_it_inside", async () => {
    const code = 'export const go = () => fetch("/api/v1/x");';
    expect(await rules(code, "src/features/admin-auth/a.ts")).toContain("no-restricted-globals");
    expect(await rules(code, "src/lib/api/x.ts")).not.toContain("no-restricted-globals");
    expect(
      await rules(
        'export const go = () => globalThis.fetch("/x");',
        "src/features/admin-auth/a.ts",
      ),
    ).toContain("no-restricted-properties");
  });

  it("forbids_database_clients", async () => {
    for (const pkg of ["pg", "postgres", "@prisma/client", "drizzle-orm"]) {
      expect(await rules(`import x from "${pkg}";\nexport default x;`, "src/lib/db.ts")).toContain(
        "no-restricted-imports",
      );
    }
  });

  it("forbids_browser_storage_and_document_cookie", async () => {
    expect(
      await rules('export const a = () => localStorage.getItem("k");', "src/lib/session/x.ts"),
    ).toContain("no-restricted-globals");
    expect(
      await rules("export const a = () => sessionStorage.length;", "src/features/admin-auth/x.ts"),
    ).toContain("no-restricted-globals");
    expect(
      await rules("export const a = () => window.localStorage;", "src/features/admin-auth/x.ts"),
    ).toContain("no-restricted-properties");
    expect(
      await rules("export const a = () => document.cookie;", "src/features/admin-auth/x.ts"),
    ).toContain("no-restricted-syntax");
  });

  it("allows_the_admin_me_path_only_inside_lib_session", async () => {
    const code = 'export const p = "/admin/me";';
    expect(await rules(code, "src/features/admin-auth/x.ts")).toContain("no-restricted-syntax");
    expect(await rules(code, "src/lib/session/x.ts")).not.toContain("no-restricted-syntax");
    expect(
      await rules('export const p = "/admin/me/password";', "src/lib/api/admin.ts"),
    ).not.toContain("no-restricted-syntax");
  });

  it("forbids_wildcard_lucide_imports_but_allows_named", async () => {
    expect(
      await rules(
        'import * as I from "lucide-react";\nexport default I;',
        "src/components/ui/x.tsx",
      ),
    ).toContain("no-restricted-syntax");
    expect(
      await rules(
        'import { Check } from "lucide-react";\nexport default Check;',
        "src/components/ui/x.tsx",
      ),
    ).not.toContain("no-restricted-syntax");
  });

  it("forbids_pages_calling_the_api_client_directly", async () => {
    expect(
      await rules(
        'import { adminLogin } from "@/lib/api/admin";\nexport default adminLogin;',
        "src/app/admin/x/page.tsx",
      ),
    ).toContain("no-restricted-imports");
  });
});

describe("tools/check-no-raw-colors.mjs", () => {
  const script = resolve(process.cwd(), "../tools/check-no-raw-colors.mjs");
  function run(files: Record<string, string>): { code: number; out: string } {
    const dir = mkdtempSync(join(tmpdir(), "colors-"));
    for (const [name, content] of Object.entries(files)) {
      const full = join(dir, name);
      mkdirSync(join(full, ".."), { recursive: true });
      writeFileSync(full, content);
    }
    try {
      const out = execFileSync("node", [script, dir], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
      });
      return { code: 0, out };
    } catch (error) {
      const e = error as { status: number; stderr: string };
      return { code: e.status, out: e.stderr };
    }
  }

  it("passes_clean_code_and_exempts_theme_and_tests", () => {
    expect(
      run({ "a.tsx": 'export const a = <a href="#isi" className="bg-primary" />;' }).code,
    ).toBe(0);
    expect(
      run({ "lib/theme/c.ts": 'export const d = "#2563EB";', "x.test.ts": 'const c = "#fff";' })
        .code,
    ).toBe(0);
  });

  it("fails_on_hex_and_color_functions", () => {
    const hex = run({ "a.tsx": 'export const c = "#2563eb";' });
    expect(hex.code).toBe(1);
    expect(hex.out).toContain("a.tsx:1");
    expect(run({ "b.ts": "export const c = `rgb(0 0 0)`;" }).code).toBe(1);
    expect(run({ "c.ts": 'export const c = "hsl(10 10% 10%)";' }).code).toBe(1);
  });
});
