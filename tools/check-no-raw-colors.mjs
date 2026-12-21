#!/usr/bin/env node
// Memastikan kode komponen tidak memuat warna lepas (SPEC-007 R2.5): semua warna lewat token di
// `globals.css`. Gagal (exit 1) bila ada heksadesimal, rgb()/rgba()/hsl()/oklch() di berkas
// .ts/.tsx di bawah direktori yang diberikan, kecuali `lib/theme/` dan berkas uji.
//
// Pemakaian: node tools/check-no-raw-colors.mjs <direktori-src>
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";

const root = process.argv[2];
if (!root) {
  console.error("Pemakaian: check-no-raw-colors.mjs <direktori>");
  process.exit(2);
}

const HEX = /#[0-9a-fA-F]{3,8}\b/g;
const FUNC = /\b(?:rgb|rgba|hsl|hsla|oklch|oklab|lab|lch|hwb)\(/g;

function isExempt(path) {
  const rel = relative(root, path).split(sep).join("/");
  return (
    rel.startsWith("lib/theme/") ||
    rel.startsWith("test/") ||
    rel.endsWith(".d.ts") ||
    /\.test\.tsx?$/.test(rel)
  );
}

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) yield* walk(full);
    else if (/\.tsx?$/.test(name)) yield full;
  }
}

let failures = 0;
for (const file of walk(root)) {
  if (isExempt(file)) continue;
  const lines = readFileSync(file, "utf8").split("\n");
  lines.forEach((line, index) => {
    const code = line.replace(/\/\/.*$/, "");
    const hits = [...(code.match(HEX) ?? []), ...(code.match(FUNC) ?? [])];
    for (const hit of hits) {
      failures += 1;
      console.error(`${relative(process.cwd(), file)}:${String(index + 1)}: warna lepas "${hit}" (pakai token di globals.css)`);
    }
  });
}

if (failures > 0) {
  console.error(`${String(failures)} warna lepas ditemukan.`);
  process.exit(1);
}
console.log("Tidak ada warna lepas di luar globals.css.");
