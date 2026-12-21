import { readdirSync } from "node:fs";

import nextCoreWebVitals from "eslint-config-next/core-web-vitals";
import tseslint from "typescript-eslint";

const srcDir = new URL("./src/", import.meta.url);
const features = readdirSync(new URL("features/", srcDir), { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);

const TS_FILES = ["**/*.{ts,tsx,mts}"];
const TEST_FILES = ["src/**/*.test.{ts,tsx}", "src/test/**", "e2e/**"];

// Selektor `no-restricted-syntax` bersama (SPEC-007 R3.7, R7.1).
const lucideWildcard = {
  selector:
    "ImportDeclaration[source.value='lucide-react'] > :matches(ImportNamespaceSpecifier, ImportDefaultSpecifier)",
  message: 'Impor ikon Lucide per nama (import { Ikon } from "lucide-react"), bukan namespace.',
};
const documentCookie = {
  selector: "MemberExpression[object.name='document'][property.name='cookie']",
  message: "Cookie tidak boleh disentuh dari kode klien; sesi dikelola API (HttpOnly).",
};
const adminMe = {
  selector: "Literal[value='/admin/me']",
  message: "GET /admin/me memutar CSRF_Token; hanya lib/session yang boleh memanggilnya.",
};

// Larangan koneksi basis data dari frontend (ADR-004).
const dbPackages = [
  "pg",
  "postgres",
  "mysql",
  "mysql2",
  "sqlite3",
  "better-sqlite3",
  "mongodb",
  "mongoose",
  "redis",
  "ioredis",
  "@prisma/client",
  "drizzle-orm",
  "kysely",
  "typeorm",
  "sequelize",
  "knex",
  "@neondatabase/serverless",
  "@vercel/postgres",
];

const eslintConfig = [
  {
    ignores: [
      ".next/**",
      "node_modules/**",
      "coverage/**",
      "next-env.d.ts",
      "src/lib/api/schema.d.ts",
      "playwright-report/**",
      "test-results/**",
    ],
  },
  ...nextCoreWebVitals,
  ...tseslint.configs.strictTypeChecked.map((config) => ({ ...config, files: TS_FILES })),
  {
    files: TS_FILES,
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  {
    settings: { "import/resolver": { typescript: { project: "./tsconfig.json" } } },
    rules: {
      "no-console": ["error", { allow: ["warn", "error"] }],
      "import/no-cycle": "error",
      "no-restricted-globals": [
        "error",
        { name: "fetch", message: "Panggil API lewat src/lib/api (R4.7)." },
        {
          name: "localStorage",
          message: "Rahasia sesi tidak boleh di penyimpanan peramban (R7.1).",
        },
        {
          name: "sessionStorage",
          message: "Rahasia sesi tidak boleh di penyimpanan peramban (R7.1).",
        },
      ],
      "no-restricted-properties": [
        "error",
        {
          object: "window",
          property: "localStorage",
          message: "Tidak boleh memakai penyimpanan peramban.",
        },
        {
          object: "window",
          property: "sessionStorage",
          message: "Tidak boleh memakai penyimpanan peramban.",
        },
        {
          object: "globalThis",
          property: "fetch",
          message: "Panggil API lewat src/lib/api (R4.7).",
        },
        { object: "window", property: "fetch", message: "Panggil API lewat src/lib/api (R4.7)." },
      ],
      "no-restricted-syntax": ["error", lucideWildcard, documentCookie, adminMe],
      "no-restricted-imports": [
        "error",
        {
          paths: [
            { name: "node-fetch", message: "Panggil API lewat src/lib/api (R4.7)." },
            { name: "axios", message: "Panggil API lewat src/lib/api (R4.7)." },
            ...dbPackages.map((name) => ({
              name,
              message: "Frontend tidak boleh membuka koneksi basis data (ADR-004).",
            })),
          ],
        },
      ],
    },
  },
  // Satu fitur tidak boleh mengimpor fitur lain; berbagi lewat lib/ atau components/ui (standar 3.2, R1.2).
  ...features.map((feature) => {
    const others = features.filter((other) => other !== feature);
    return {
      files: [`src/features/${feature}/**/*.{ts,tsx}`],
      rules: {
        "no-restricted-imports": [
          "error",
          {
            paths: [
              { name: "node-fetch", message: "Panggil API lewat src/lib/api (R4.7)." },
              { name: "axios", message: "Panggil API lewat src/lib/api (R4.7)." },
              ...dbPackages.map((name) => ({
                name,
                message: "Frontend tidak boleh membuka koneksi basis data (ADR-004).",
              })),
            ],
            patterns: [
              {
                group: others.flatMap((other) => [
                  `@/features/${other}`,
                  `@/features/${other}/**`,
                  `**/features/${other}`,
                  `**/features/${other}/**`,
                  `../${other}`,
                  `../${other}/**`,
                  `../../${other}`,
                  `../../${other}/**`,
                ]),
                message: "Fitur tidak boleh mengimpor fitur lain; pakai lib/ atau components/ui.",
              },
            ],
          },
        ],
      },
    };
  }),
  // Halaman di app/ hanya merakit komponen; tanpa logika bisnis atau klien API (R1.1).
  {
    files: ["src/app/**/*.{ts,tsx}"],
    ignores: ["src/app/**/*.test.{ts,tsx}"],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              group: ["@/lib/api", "@/lib/api/**"],
              message: "Halaman tidak memanggil API langsung; rakit komponen dari features/.",
            },
          ],
        },
      ],
    },
  },
  // lib/api adalah satu-satunya tempat `fetch` dan pemanggilan API.
  {
    files: ["src/lib/api/**/*.{ts,tsx}"],
    rules: { "no-restricted-globals": "off", "no-restricted-properties": "off" },
  },
  // lib/session satu-satunya pemanggil GET /admin/me.
  {
    files: ["src/lib/session/**/*.{ts,tsx}"],
    rules: { "no-restricted-syntax": ["error", lucideWildcard, documentCookie] },
  },
  // Uji boleh menyentuh `fetch`, penyimpanan (untuk spy), dan /admin/me.
  {
    files: TEST_FILES,
    rules: {
      "no-restricted-globals": "off",
      "no-restricted-properties": "off",
      "no-restricted-syntax": ["error", lucideWildcard],
    },
  },
];

export default eslintConfig;
