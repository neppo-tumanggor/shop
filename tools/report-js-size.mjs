#!/usr/bin/env node
// Melaporkan ukuran JavaScript awal halaman beranda (SPEC-007 R12.5). Hanya laporan: batas keras
// diaktifkan SPEC-013 (gate-lighthouse-bundle).
//
// Pemakaian (setelah `pnpm build`): node ../tools/report-js-size.mjs [direktori .next]
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const nextDir = process.argv[2] ?? ".next";
const html = readFileSync(join(nextDir, "server/app/index.html"), "utf8");
const scripts = [...new Set([...html.matchAll(/<script[^>]+src="(\/_next\/static\/[^"]+\.js)[^"]*"/g)].map((m) => m[1]))];

let raw = 0;
let gz = 0;
console.log("JavaScript awal halaman beranda (/):");
for (const src of scripts) {
  const file = readFileSync(join(nextDir, src.replace("/_next/", "")));
  const gzSize = gzipSync(file).length;
  raw += file.length;
  gz += gzSize;
  console.log(`  ${(gzSize / 1024).toFixed(1).padStart(7)} KB gzip  ${src}`);
}
console.log(`Total: ${(gz / 1024).toFixed(1)} KB gzip (${(raw / 1024).toFixed(1)} KB mentah), ${String(scripts.length)} berkas`);
if (process.env.GITHUB_STEP_SUMMARY) {
  const { appendFileSync } = await import("node:fs");
  appendFileSync(
    process.env.GITHUB_STEP_SUMMARY,
    `### JS awal beranda\n\n${(gz / 1024).toFixed(1)} KB gzip (${String(scripts.length)} berkas). Batas keras diaktifkan SPEC-013.\n`,
  );
}
