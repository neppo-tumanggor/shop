// SPEC-013 C11: menyiapkan produk bergambar (lewat API admin) untuk halaman yang diukur
// Lighthouse, lalu menulis alamat halaman ke `PERF_TARGETS` (JSON). Dijalankan dengan
// `playwright.perf.config.ts`; bukan bagian rangkaian E2E.
import { writeFileSync } from "node:fs";

import { test } from "@playwright/test";

import { seedStore } from "../e2e/store-helpers";

test("menyiapkan produk bergambar untuk pengukuran", async ({ playwright, baseURL }) => {
  const request = await playwright.request.newContext({
    baseURL: baseURL ?? "http://localhost:3000",
  });
  const seeded = await seedStore(request, 10);
  const first = seeded.products[0];
  if (!first) throw new Error("tidak ada produk");
  const targets = {
    beranda: "/",
    kategori: `/c/${seeded.category.slug}`,
    produk: `/p/${first.slug}`,
  };
  writeFileSync(process.env.PERF_TARGETS ?? "/tmp/perf-targets.json", JSON.stringify(targets));
  await request.dispose();
});
