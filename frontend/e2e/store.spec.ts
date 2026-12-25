import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

import { seedStore, type Seeded } from "./store-helpers";

const WIDTHS = [360, 390, 768, 1024, 1366, 1920] as const;
let seeded: Seeded;

test.beforeAll(async ({ playwright, baseURL }) => {
  const request = await playwright.request.newContext({
    baseURL: baseURL ?? "http://localhost:3000",
  });
  seeded = await seedStore(request);
});

async function noOverflowAndNoSeriousViolations(page: Page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(
    results.violations
      .filter((v) => v.impact === "serious" || v.impact === "critical")
      .map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
  ).toEqual([]);
}

test("TC-001/TC-002: dari beranda ke kategori, produk, dan pilihan varian", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.getByRole("link", { name: seeded.category.name }).first().click();
  await expect(page).toHaveURL(new RegExp(`/c/${seeded.category.slug}`));
  await expect(page.getByRole("heading", { level: 1, name: seeded.category.name })).toBeVisible();
  const first = seeded.products[0];
  if (!first) throw new Error("produk uji kosong");
  await page
    .getByRole("link", { name: new RegExp(first.name) })
    .first()
    .click();
  await expect(page.getByRole("heading", { level: 1, name: first.name })).toBeVisible();
  await expect(page.getByText(/100\.001/).first()).toBeVisible();
  const large = page.getByRole("radio", { name: /L/ });
  // Radio asli tersembunyi secara visual; label-nya yang diklik. Ulangi sampai halaman terhidrasi.
  await expect(async () => {
    await page.locator("label", { hasText: /^L/ }).click();
    await expect(large).toBeChecked({ timeout: 500 });
  }).toPass();
  await expect(page.getByText(/120\.001/).first()).toBeVisible();
  await expect(page.getByText("Sisa 3").first()).toBeVisible();
});

test("TC-177: tanpa JavaScript: menjelajah, filter, cari, dan detail", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto(`/c/${seeded.category.slug}`);
  await expect(
    page.getByRole("link", { name: new RegExp(seeded.products[0]?.name ?? "") }).first(),
  ).toBeVisible();
  // Filter harga lewat formulir GET.
  await page.getByLabel("Harga terendah").last().fill("102500");
  await page.getByRole("button", { name: "Terapkan" }).last().click();
  await expect(page).toHaveURL(/min=102500/);
  // Produk 2 (Rp 102.000) tersingkir; produk 1 tetap ada karena salah satu variannya Rp 120.001.
  await expect(
    page.getByRole("link", { name: new RegExp(`${seeded.products[1]?.name ?? ""}$`) }),
  ).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: new RegExp(seeded.products[0]?.name ?? "") }).first(),
  ).toBeVisible();
  // Pencarian lewat formulir GET.
  await page.goto("/");
  await page.getByRole("combobox").first().fill(`kemeja ${seeded.tag}`);
  await page.getByRole("combobox").first().press("Enter");
  await expect(page).toHaveURL(/\/cari\?q=/);
  await expect(page.getByRole("link", { name: /Kemeja/ }).first()).toBeVisible();
  // Detail: harga dan stok sudah ada di HTML.
  await page.goto(`/p/${seeded.products[0]?.slug ?? ""}`);
  await expect(page.getByText(/100\.001/).first()).toBeVisible();
  await expect(page.getByText(/Stok|Sisa/).first()).toBeVisible();
  await context.close();
});

for (const width of WIDTHS) {
  test(`TC-178: ${String(width)} px: halaman toko tanpa gulir horizontal dan lolos axe`, async ({
    browser,
  }) => {
    const context = await browser.newContext({ viewport: { width, height: 800 } });
    const page = await context.newPage();
    const paths = [
      "/",
      "/kategori",
      `/c/${seeded.category.slug}`,
      `/p/${seeded.products[0]?.slug ?? ""}`,
      `/cari?q=kemeja+${seeded.tag}`,
      "/p/tidak-ada",
    ];
    for (const path of paths) {
      await page.goto(path);
      await expect(page.locator("h1").first()).toBeVisible();
      await noOverflowAndNoSeriousViolations(page);
    }
    await context.close();
  });
}

test("TC-178: alur papan ketik: lewati ke isi, saran pencarian, dan pilihan varian", async ({
  page,
}) => {
  await page.goto(`/p/${seeded.products[0]?.slug ?? ""}`);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Lewati ke isi" })).toBeFocused();
  const box = page.getByRole("combobox").first();
  await box.fill(`kemeja ${seeded.tag}`);
  await expect(page.getByRole("option").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(box).toHaveAttribute("aria-expanded", "false");
  const radio = page.getByRole("radio", { name: /M/ });
  await radio.focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByText(/120\.001/).first()).toBeVisible();
});

test("TC-174: perubahan lewat API admin tampil di toko dalam 5 detik", async ({ page }) => {
  const product = seeded.products[1];
  if (!product) throw new Error("produk uji kosong");
  await page.goto(`/p/${product.slug}`);
  await expect(page.getByRole("heading", { level: 1, name: product.name })).toBeVisible();
  const renamed = `${product.name} Baru`;
  await seeded.admin.patch(`/admin/products/${product.id}`, { name: renamed });
  await expect
    .poll(
      async () => {
        await page.reload();
        return (await page.locator("h1").first().textContent()) ?? "";
      },
      { timeout: 5_000 + 1_500, intervals: [500] },
    )
    .toBe(renamed);
});

test("TC-175: slug acak berujung 404 tanpa galat dan rute internal menolak tanpa rahasia", async ({
  request,
}) => {
  for (let i = 0; i < 20; i++) {
    const response = await request.get(`/p/acak-${Math.random().toString(36).slice(2)}`);
    expect(response.status()).toBe(404);
  }
  const denied = await request.post("/internal/revalidate");
  expect(denied.status()).toBe(401);
});

test("TC-176: gambar lewat next/image dalam WebP; sumber lain ditolak", async ({
  page,
  request,
}) => {
  await page.goto(`/p/${seeded.products[0]?.slug ?? ""}`);
  const src = await page.locator("img[src*='/_next/image']").first().getAttribute("src");
  expect(src).toBeTruthy();
  const optimized = await request.get(src ?? "", { headers: { accept: "image/webp,*/*" } });
  expect(optimized.status()).toBe(200);
  expect(optimized.headers()["content-type"]).toContain("image/webp");
  const external = await request.get(
    "/_next/image?url=https%3A%2F%2Fexample.com%2Fa.png&w=640&q=75",
  );
  expect(external.status()).toBe(400);
  const html = await page.content();
  expect(html).not.toContain("127.0.0.1:8080");
});

test("TC-179: header keamanan toko dan tidak ada pelanggaran CSP", async ({ page, request }) => {
  const violations: string[] = [];
  page.on("console", (message) => {
    if (/content security policy/i.test(message.text())) violations.push(message.text());
  });
  for (const path of ["/", `/c/${seeded.category.slug}`, `/p/${seeded.products[0]?.slug ?? ""}`]) {
    const response = await page.goto(path);
    const headers = response?.headers() ?? {};
    expect(headers["content-security-policy"]).toContain("default-src 'self'");
    expect(headers["x-content-type-options"]).toBe("nosniff");
    expect(headers["referrer-policy"]).toBe("strict-origin-when-cross-origin");
    await expect(page.locator("h1").first()).toBeVisible();
  }
  expect(violations).toEqual([]);
  const admin = await request.get("/admin/login");
  expect(admin.headers()["content-security-policy"]).toMatch(/nonce-/);
});
