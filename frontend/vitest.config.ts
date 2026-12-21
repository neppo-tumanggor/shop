import { fileURLToPath } from "node:url";

import { defineConfig } from "vitest/config";

export default defineConfig({
  oxc: { jsx: { runtime: "automatic" } },
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
      // `server-only` melempar di luar RSC; di uji diganti modul kosong.
      "server-only": fileURLToPath(new URL("./src/test/server-only-stub.ts", import.meta.url)),
    },
  },
  test: {
    environment: "happy-dom",
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["./src/test/setup.ts"],
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: [
        "src/**/*.test.{ts,tsx}",
        "src/test/**",
        "src/lib/api/schema.d.ts",
        "src/**/*.d.ts",
      ],
      reporter: ["text", "json-summary"],
      // Ambang SPEC-007 R12.2: global 75 %, lib dan components/ui 85 %.
      thresholds: {
        lines: 75,
        "src/lib/**": { lines: 85 },
        "src/components/ui/**": { lines: 85 },
      },
    },
  },
});
