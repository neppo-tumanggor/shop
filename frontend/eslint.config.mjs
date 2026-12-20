import nextCoreWebVitals from "eslint-config-next/core-web-vitals";
import tseslint from "typescript-eslint";

const eslintConfig = [
  { ignores: [".next/**", "node_modules/**", "coverage/**", "next-env.d.ts"] },
  ...nextCoreWebVitals,
  ...tseslint.configs.strictTypeChecked.map((config) => ({
    ...config,
    files: ["**/*.{ts,tsx,mts}"],
  })),
  {
    files: ["**/*.{ts,tsx,mts}"],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  {
    rules: {
      "no-console": ["error", { allow: ["warn", "error"] }],
      "import/no-cycle": "error",
      // Fitur tidak saling impor; berbagi lewat lib/ atau components/ui (standar 3.2).
      "import/no-restricted-paths": [
        "error",
        {
          zones: [
            {
              target: "./src/features/*/**",
              from: "./src/features",
              except: ["./*"],
              message: "Fitur tidak boleh mengimpor fitur lain; pakai lib/ atau components/ui.",
            },
          ],
        },
      ],
    },
  },
];

export default eslintConfig;
