import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Browser, type BrowserContext, type Page } from "@playwright/test";

import { nextTotp, provisionOwner } from "./helpers";

const WIDTHS = [360, 390, 768, 1024, 1366, 1920] as const;

async function expectNoHorizontalScroll(page: Page): Promise<void> {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
}

async function expectNoSeriousViolations(page: Page): Promise<void> {
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  const serious = results.violations.filter(
    (v) => v.impact === "serious" || v.impact === "critical",
  );
  expect(
    serious.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
  ).toEqual([]);
}

let storageState: Awaited<ReturnType<BrowserContext["storageState"]>>;

test.beforeAll(async ({ playwright, baseURL }) => {
  const request = await playwright.request.newContext({
    baseURL: baseURL ?? "http://localhost:3000",
  });
  const owner = await provisionOwner(request, "responsif");
  // Sesi dari `provisionOwner` dipakai lagi bila masih sah (batas masuk per IP dipakai bersama
  // semua spesifikasi); bila tidak, masuk penuh lewat API untuk mendapat cookie sesi.
  const me = await request.get("/api/v1/admin/me");
  if (!me.ok()) {
    const login = await request.post("/api/v1/admin/auth/login", {
      data: { email: owner.email, password: owner.password },
    });
    const { mfa_token: mfaToken } = (await login.json()) as { mfa_token: string };
    const signed = await request.post("/api/v1/admin/auth/totp", {
      data: { mfa_token: mfaToken, code: await nextTotp(owner.secret) },
    });
    expect(signed.status()).toBe(200);
  }
  storageState = await request.storageState();
  await request.dispose();
});

async function authed(browser: Browser, width: number) {
  const context = await browser.newContext({ storageState, viewport: { width, height: 800 } });
  return { context, page: await context.newPage() };
}

for (const width of WIDTHS) {
  test.describe(`lebar ${String(width)} px`, () => {
    test(`TC-109: halaman publik tanpa gulir horizontal dan lolos axe`, async ({ browser }) => {
      const context = await browser.newContext({ viewport: { width, height: 800 } });
      const page = await context.newPage();
      for (const path of ["/", "/admin/login", "/halaman-yang-tidak-ada"]) {
        await page.goto(path);
        await expect(page.locator("h1").first()).toBeVisible();
        await expectNoHorizontalScroll(page);
        await expectNoSeriousViolations(page);
      }
      // Navigasi toko: bilah bawah hanya di ponsel.
      await page.goto("/");
      const bottom = page.getByRole("navigation", { name: "Menu bawah" });
      if (width < 640) await expect(bottom).toBeVisible();
      else await expect(bottom).toBeHidden();
      await context.close();
    });

    test(`TC-109: panel admin responsif dengan navigasi sesuai lebar`, async ({ browser }) => {
      const { context, page } = await authed(browser, width);
      for (const path of ["/admin", "/admin/ganti-kata-sandi"]) {
        await page.goto(path);
        await expect(page.getByRole("banner")).toBeVisible();
        await expect(page.locator("h1").first()).toBeVisible();
        await expectNoHorizontalScroll(page);
        await expectNoSeriousViolations(page);
      }
      await page.goto("/admin");
      await expect(page.getByRole("heading", { name: /^Halo,/ })).toBeVisible();
      if (width < 768) {
        await page.getByRole("button", { name: "Buka menu" }).click();
        await expect(
          page
            .getByRole("dialog", { name: "Navigasi admin" })
            .getByRole("link", { name: "Ringkasan" }),
        ).toBeVisible();
        await expectNoSeriousViolations(page);
      } else if (width < 1024) {
        const sidebar = page.getByRole("navigation", { name: "Navigasi admin" });
        await expect(page.getByRole("button", { name: "Bentangkan menu" })).toBeVisible();
        expect((await sidebar.boundingBox())?.width ?? 0).toBeLessThan(100);
        await page.getByRole("button", { name: "Bentangkan menu" }).click();
        await expect
          .poll(async () => (await sidebar.boundingBox())?.width ?? 0)
          .toBeGreaterThan(200);
      } else {
        const sidebar = page.getByRole("navigation", { name: "Navigasi admin" });
        expect((await sidebar.boundingBox())?.width ?? 0).toBeGreaterThan(200);
        await expect(sidebar.getByText("Ringkasan")).toBeVisible();
        await expect(page.getByRole("button", { name: /menu$/ })).toHaveCount(0);
      }
      await context.close();
    });
  });
}

test("TC-109: tautan Lewati ke isi adalah tab pertama di panel admin", async ({ browser }) => {
  const { context, page } = await authed(browser, 1366);
  await page.goto("/admin");
  await expect(page.getByRole("heading", { name: /^Halo,/ })).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Lewati ke isi" })).toBeFocused();
  await context.close();
});
