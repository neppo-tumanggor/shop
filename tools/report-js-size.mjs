#!/usr/bin/env node
// Mengukur JavaScript awal halaman toko dari HTML yang disajikan (SPEC-013 R14.3, TC-180).
// Setiap halaman SHALL ≤ 170 KB gzip; skrip `noModule` (polyfill) tidak dihitung. Gagal (kode 1)
// bila ada yang melebihi batas.
//
// Pemakaian: node tools/report-js-size.mjs <alamat-dasar> <berkas-targets.json>
//   targets: {"beranda": "/", "kategori": "/c/x", "produk": "/p/y"} (dari frontend/perf/seed-images.spec.ts)
import { appendFileSync, readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

export const LIMIT_KB = 170;

/** Alamat skrip awal dalam HTML, tanpa duplikat dan tanpa skrip `noModule`. */
export function initialScripts(html) {
  const found = new Set();
  for (const match of html.matchAll(/<script\b[^>]*>/g)) {
    const tag = match[0];
    if (/\bnoModule\b/i.test(tag)) continue;
    const src = /\bsrc="([^"]+)"/.exec(tag)?.[1];
    if (src?.startsWith("/_next/static/") && /\.js(\?|$)/.test(src)) found.add(src);
  }
  return [...found];
}

/** Mengukur satu halaman; mengembalikan {gzipBytes, files}. */
export async function measurePage(base, path) {
  const html = await (await fetch(new URL(path, base))).text();
  const scripts = initialScripts(html);
  let gzipBytes = 0;
  for (const src of scripts) {
    const body = Buffer.from(await (await fetch(new URL(src, base))).arrayBuffer());
    gzipBytes += gzipSync(body).length;
  }
  return { gzipBytes, files: scripts.length };
}

async function main() {
  const [base, targetsFile] = process.argv.slice(2);
  if (!base || !targetsFile) {
    console.error("Pemakaian: node tools/report-js-size.mjs <alamat-dasar> <targets.json>");
    process.exit(2);
  }
  const targets = JSON.parse(readFileSync(targetsFile, "utf8"));
  const lines = [];
  let failed = false;
  for (const [name, path] of Object.entries(targets)) {
    const { gzipBytes, files } = await measurePage(base, path);
    const kb = gzipBytes / 1024;
    const ok = kb <= LIMIT_KB;
    if (!ok) failed = true;
    lines.push(`${ok ? "ok " : "GAGAL"} ${name.padEnd(9)} ${kb.toFixed(1).padStart(6)} KB gzip, ${String(files)} berkas (batas ${String(LIMIT_KB)} KB)`);
  }
  console.log(lines.join("\n"));
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### JavaScript awal halaman toko\n\n\`\`\`\n${lines.join("\n")}\n\`\`\`\n`);
  }
  if (failed) process.exit(1);
}

if (import.meta.url === `file://${process.argv[1]}`) await main();
