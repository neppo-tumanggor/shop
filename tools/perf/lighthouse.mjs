#!/usr/bin/env node
// SPEC-013 TC-180 (R14.1, R14.2): Lighthouse pada beranda, kategori, dan detail produk.
// Setelah satu kunjungan pemanasan, tiap halaman diukur 3 kali pada dua profil dan diambil median:
//  - profil bawaan ponsel ("slow 4G"): skor Performance, Accessibility, Best Practices, SEO ≥ 95
//    dan CLS < 0,05; LCP dicatat sebagai laporan;
//  - profil "4G" (RTT 70 ms, 9 Mbps, CPU 4× lebih lambat): LCP < 1,2 detik.
//
// Pemakaian (dari tools/perf, setelah `npm ci`): node lighthouse.mjs <alamat-dasar> <targets.json>
import { appendFileSync, readFileSync } from "node:fs";

import { launch } from "chrome-launcher";
import lighthouse from "lighthouse";

const RUNS = 3;
const MIN_SCORE = 95;
const MAX_CLS = 0.05;
const MAX_LCP_4G_MS = 1200;

const SLOW_4G = undefined; // bawaan Lighthouse untuk ponsel
const FAST_4G = {
  rttMs: 70,
  throughputKbps: 9 * 1024,
  requestLatencyMs: 70,
  downloadThroughputKbps: 9 * 1024,
  uploadThroughputKbps: 9 * 1024,
  cpuSlowdownMultiplier: 4,
};

export const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

async function measure(url, port, throttling) {
  const settings = {
    port,
    output: "json",
    logLevel: "error",
    formFactor: "mobile",
    screenEmulation: { mobile: true, width: 412, height: 823, deviceScaleFactor: 1.75, disabled: false },
    ...(throttling ? { throttlingMethod: "simulate", throttling } : {}),
  };
  const result = await lighthouse(url, settings);
  const lhr = result.lhr;
  const score = (id) => Math.round((lhr.categories[id]?.score ?? 0) * 100);
  return {
    performance: score("performance"),
    accessibility: score("accessibility"),
    bestPractices: score("best-practices"),
    seo: score("seo"),
    cls: lhr.audits["cumulative-layout-shift"].numericValue,
    lcp: lhr.audits["largest-contentful-paint"].numericValue,
  };
}

async function main() {
  const [base, targetsFile] = process.argv.slice(2);
  if (!base || !targetsFile) {
    console.error("Pemakaian: node lighthouse.mjs <alamat-dasar> <targets.json>");
    process.exit(2);
  }
  const targets = JSON.parse(readFileSync(targetsFile, "utf8"));
  const chrome = await launch({ chromeFlags: ["--headless=new", "--no-sandbox", "--disable-gpu"] });
  const lines = [];
  const failures = [];
  try {
    for (const [name, path] of Object.entries(targets)) {
      const url = new URL(path, base).href;
      await fetch(url).then((r) => r.arrayBuffer()); // pemanasan cache server
      const slow = [];
      const fast = [];
      for (let i = 0; i < RUNS; i++) slow.push(await measure(url, chrome.port, SLOW_4G));
      for (let i = 0; i < RUNS; i++) fast.push(await measure(url, chrome.port, FAST_4G));
      const m = (key, runs) => median(runs.map((r) => r[key]));
      const row = {
        performance: m("performance", slow),
        accessibility: m("accessibility", slow),
        bestPractices: m("bestPractices", slow),
        seo: m("seo", slow),
        cls: m("cls", slow),
        lcpSlow: m("lcp", slow),
        lcp4g: m("lcp", fast),
      };
      lines.push(
        `${name.padEnd(9)} P ${String(row.performance)} A ${String(row.accessibility)} BP ${String(row.bestPractices)} SEO ${String(row.seo)} | CLS ${row.cls.toFixed(3)} | LCP slow-4G ${(row.lcpSlow / 1000).toFixed(2)} s, 4G ${(row.lcp4g / 1000).toFixed(2)} s`,
      );
      for (const [label, value] of [["Performance", row.performance], ["Accessibility", row.accessibility], ["Best Practices", row.bestPractices], ["SEO", row.seo]]) {
        if (value < MIN_SCORE) failures.push(`${name}: ${label} ${String(value)} < ${String(MIN_SCORE)}`);
      }
      if (row.cls >= MAX_CLS) failures.push(`${name}: CLS ${row.cls.toFixed(3)} ≥ ${String(MAX_CLS)}`);
      if (row.lcp4g >= MAX_LCP_4G_MS) failures.push(`${name}: LCP 4G ${(row.lcp4g / 1000).toFixed(2)} s ≥ 1,2 s`);
    }
  } finally {
    await chrome.kill();
  }
  const report = `${lines.join("\n")}\n${failures.length === 0 ? "Semua batas terpenuhi." : `GAGAL:\n${failures.join("\n")}`}`;
  console.log(report);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Lighthouse (median ${String(RUNS)} pengukuran)\n\n\`\`\`\n${report}\n\`\`\`\n`);
  }
  if (failures.length > 0) process.exit(1);
}

if (import.meta.url === `file://${process.argv[1]}`) await main();
