import { defineConfig } from "@playwright/test";

/** Penyiapan data pengukuran kinerja (perf/seed-images.spec.ts); bukan bagian `test:e2e`. */
export default defineConfig({
  testDir: "./perf",
  testMatch: /seed-images\.spec\.ts/,
  workers: 1,
  timeout: 120_000,
  reporter: [["list"]],
  use: { baseURL: process.env.E2E_BASE_URL ?? "http://localhost:3000" },
});
