import type { CSSProperties } from "react";

import {
  DEFAULT_PRIMARY,
  MIN_CONTRAST,
  contrastRatio,
  hexToRgb,
  isHex6,
  readableForeground,
  rgbToHex,
} from "./contrast";

/** Menggelapkan warna sebesar `step` (0–1) ke arah hitam. */
function darken(hex: string, step: number): string {
  const [r, g, b] = hexToRgb(hex);
  const k = 1 - step;
  return rgbToHex(r * k, g * k, b * k);
}

/**
 * Menyesuaikan warna utama sampai teks di atasnya memenuhi kontras 4,5 : 1.
 * Warna tengah yang ekstrem digelapkan bertahap (5 % per langkah).
 */
function ensureReadable(hex: string): { primary: string; foreground: string } {
  let primary = hex.toLowerCase();
  for (let i = 0; i < 64; i += 1) {
    const foreground = readableForeground(primary);
    if (contrastRatio(primary, foreground) >= MIN_CONTRAST) return { primary, foreground };
    primary = darken(primary, 0.05);
  }
  return { primary: "#000000", foreground: "#ffffff" };
}

/**
 * Gaya inline `--color-primary` dan `--color-primary-foreground` untuk elemen akar.
 * Dipakai saat warna merek toko diganti saat runtime; heksadesimal tak sah memakai `#2563EB`.
 */
export function themeStyle(primaryHex: string): CSSProperties {
  const source = isHex6(primaryHex) ? primaryHex : DEFAULT_PRIMARY;
  const { primary, foreground } = ensureReadable(source);
  return {
    "--color-primary": primary,
    "--color-primary-foreground": foreground,
  } as CSSProperties;
}
