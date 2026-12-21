#!/usr/bin/env node
// Memastikan variabel lingkungan server tidak masuk bundel klien (SPEC-007 R1.4, TC-110).
// Pemakaian (setelah `pnpm build`): node ../tools/check-client-bundle.mjs [direktori .next]
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const dir = join(process.argv[2] ?? ".next", "static");
const FORBIDDEN = ["API_INTERNAL_URL", "API_ALLOW_PUBLIC_URL", "APP_SECRET_KEY", "DATABASE_URL"];

function* walk(path) {
  for (const name of readdirSync(path)) {
    const full = join(path, name);
    if (statSync(full).isDirectory()) yield* walk(full);
    else if (/\.(js|css|map)$/.test(name)) yield full;
  }
}

let bad = 0;
let scanned = 0;
for (const file of walk(dir)) {
  scanned += 1;
  const text = readFileSync(file, "utf8");
  for (const word of FORBIDDEN) {
    if (text.includes(word)) {
      bad += 1;
      console.error(`${file}: memuat "${word}"`);
    }
  }
}
if (scanned === 0) {
  console.error("Tidak ada berkas statis untuk dipindai; jalankan pnpm build dulu.");
  process.exit(2);
}
if (bad > 0) process.exit(1);
console.log(`Bundel klien bersih (${String(scanned)} berkas dipindai).`);
