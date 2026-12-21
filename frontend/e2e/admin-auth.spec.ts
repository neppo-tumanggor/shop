import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

import {
  INITIAL_PASSWORD,
  NEW_PASSWORD,
  createOwner,
  nextTotp,
  provisionOwner,
  uniqueEmail,
} from "./helpers";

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

async function fillCredentials(page: Page, email: string, password: string): Promise<void> {
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Kata sandi", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Lanjutkan" }).click();
}

test.describe.configure({ mode: "serial" });

test("TC-108: alur penuh Pemilik baru: masuk, daftar 2FA, ganti kata sandi, dasbor, keluar, masuk ulang", async ({
  page,
}) => {
  const email = uniqueEmail("alur");
  createOwner(email);

  // Tanpa sesi, /admin dialihkan ke login dengan tujuan aman.
  await page.goto("/admin/pesanan");
  await expect(page).toHaveURL(/\/admin\/login\?next=%2Fadmin%2Fpesanan/);
  await expect(page.getByRole("heading", { name: "Masuk ke panel admin" })).toBeVisible();
  await expectNoSeriousViolations(page);

  // Langkah 1 lalu pendaftaran 2FA di halaman yang sama (tanpa pindah URL).
  const loginUrl = page.url();
  await fillCredentials(page, email, INITIAL_PASSWORD);
  await expect(
    page.getByRole("heading", { name: "Aktifkan verifikasi dua langkah" }),
  ).toBeVisible();
  expect(page.url()).toBe(loginUrl);
  await expect(
    page.getByRole("img", { name: "Kode QR untuk aplikasi autentikator" }),
  ).toBeVisible();
  const secret = (await page.locator("code").innerText()).replaceAll(/\s/g, "");
  expect(secret).toMatch(/^[A-Z2-7]{16,}$/);
  await expectNoSeriousViolations(page);
  await page.getByLabel("Kode 6 digit").fill(await nextTotp(secret));

  // Wajib ganti kata sandi sebelum apa pun.
  await expect(page).toHaveURL(/\/admin\/ganti-kata-sandi$/);
  await expect(
    page.getByText("Anda wajib mengganti kata sandi sebelum melanjutkan."),
  ).toBeVisible();
  await expect(page.getByRole("link", { name: "Ringkasan" })).toHaveCount(0);
  await page.getByLabel("Kata sandi saat ini").fill(INITIAL_PASSWORD);
  await page.getByLabel("Kata sandi baru", { exact: true }).fill("pendek");
  await expect(page.getByText("Kata sandi minimal 12 karakter.")).toBeVisible();
  await page.getByLabel("Kata sandi baru", { exact: true }).fill(NEW_PASSWORD);
  await page.getByLabel("Ulangi kata sandi baru").fill(NEW_PASSWORD);
  await expectNoSeriousViolations(page);
  await page.getByRole("button", { name: "Simpan kata sandi" }).click();

  // Dasbor sementara dengan sapaan dan EmptyState.
  await expect(page).toHaveURL(/\/admin$/);
  await expect(page.getByRole("heading", { name: "Halo, Pemilik Uji" })).toBeVisible();
  await expect(page.getByText("Belum ada data").first()).toBeVisible();
  await expectNoSeriousViolations(page);

  // Muat ulang penuh: sesi pulih lewat GET /admin/me.
  await page.reload();
  await expect(page.getByRole("heading", { name: "Halo, Pemilik Uji" })).toBeVisible();

  // Keluar mengembalikan ke halaman masuk dan menghapus akses.
  await page.getByRole("button", { name: /Menu pengguna/ }).click();
  await page.getByRole("menuitem", { name: "Keluar" }).click();
  await expect(page).toHaveURL(/\/admin\/login$/);
  await page.goto("/admin");
  await expect(page).toHaveURL(/\/admin\/login\?next=%2Fadmin$/);

  // Masuk ulang dengan kode TOTP: dua layar, tiga kolom isian.
  await fillCredentials(page, email, NEW_PASSWORD);
  await expect(page.getByRole("heading", { name: "Masukkan kode 2FA" })).toBeVisible();
  await page.getByLabel("Kode 6 digit").fill(await nextTotp(secret));
  await expect(page).toHaveURL(/\/admin$/);
  await expect(page.getByRole("heading", { name: "Halo, Pemilik Uji" })).toBeVisible();
});

test("TC-108: kata sandi salah menampilkan satu pesan seragam dan mempertahankan email", async ({
  page,
}) => {
  await page.goto("/admin/login");
  await fillCredentials(page, "tidak-ada@e2e.test", "kata sandi salah sekali");
  await expect(
    page.getByRole("alert").filter({ hasText: "Email atau kata sandi salah." }),
  ).toBeVisible();
  await expect(page.getByLabel("Email")).toHaveValue("tidak-ada@e2e.test");
});

test("TC-108: kode salah ditolak dengan pesan jelas lalu kode benar masuk", async ({
  page,
  request,
}) => {
  const owner = await provisionOwner(request, "kode");
  await page.goto("/admin/login");
  await fillCredentials(page, owner.email, owner.password);
  await page.getByLabel("Kode 6 digit").fill("000000");
  await expect(
    page.getByText("Kode salah atau sudah kedaluwarsa. Coba kode yang baru."),
  ).toBeVisible();
  await expect(page.getByLabel("Kode 6 digit")).toHaveValue("");
  await expect(page.getByLabel("Kode 6 digit")).toHaveAttribute("aria-invalid", "true");
  await page.getByLabel("Kode 6 digit").fill(await nextTotp(owner.secret));
  await expect(page).toHaveURL(/\/admin$/);
});

test("TC-108: akun terkunci menampilkan hitung mundur dan menonaktifkan tombol", async ({
  page,
  request,
}) => {
  const email = uniqueEmail("terkunci");
  for (let i = 0; i < 10; i += 1) {
    await request.post("/api/v1/admin/auth/login", {
      data: { email, password: "salah salah salah" },
    });
  }
  await page.goto("/admin/login");
  await fillCredentials(page, email, "salah salah salah");
  const button = page.getByRole("button", { name: /Coba lagi dalam \d+ detik/ });
  await expect(button).toBeVisible();
  await expect(button).toBeDisabled();
  await expectNoSeriousViolations(page);
});

test("TC-108: sesi berakhir mengalihkan ke login dengan pesan", async ({
  page,
  request,
  context,
}) => {
  const owner = await provisionOwner(request, "sesi");
  await page.goto("/admin/login");
  await fillCredentials(page, owner.email, owner.password);
  await page.getByLabel("Kode 6 digit").fill(await nextTotp(owner.secret));
  await expect(page).toHaveURL(/\/admin$/);
  await page.route("**/api/v1/admin/me", (route) =>
    route.fulfill({
      status: 401,
      contentType: "application/json",
      body: JSON.stringify({ code: "AUTH_REQUIRED", message: "Sesi berakhir" }),
    }),
  );
  await page.reload();
  await expect(page).toHaveURL(/\/admin\/login\?next=.*reason=expired/);
  await expect(page.getByText("Sesi berakhir. Silakan masuk kembali.")).toBeVisible();
  await context.clearCookies();
});

test("TC-110: variabel internal tidak bocor ke bundel klien", async ({ page }) => {
  const bodies: string[] = [];
  page.on("response", async (response) => {
    if (response.url().includes("/_next/static/") && response.url().endsWith(".js"))
      bodies.push(await response.text());
  });
  await page.goto("/admin/login");
  await page.waitForLoadState("networkidle");
  const all = bodies.join("\n");
  expect(all.length).toBeGreaterThan(1000);
  expect(all).not.toMatch(/API_INTERNAL_URL|API_ALLOW_PUBLIC_URL|APP_SECRET_KEY/);
});
