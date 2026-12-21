import { defineConfig, devices } from "@playwright/test";

/**
 * E2E (SPEC-007 R12.3, R12.4): menjalankan peramban terhadap `next start` dan API Rust sungguhan
 * dengan PostgreSQL. Server dijalankan di luar Playwright (lihat job `gate-e2e` di CI dan README).
 * Lokal tanpa unduhan peramban: `PW_CHANNEL=chrome pnpm test:e2e`.
 */
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: [["list"]],
  use: {
    baseURL: process.env.E2E_BASE_URL ?? "http://localhost:3000",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        ...(process.env.PW_CHANNEL ? { channel: process.env.PW_CHANNEL } : {}),
      },
    },
  ],
});
