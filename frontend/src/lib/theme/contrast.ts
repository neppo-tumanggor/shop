/** Warna bawaan toko bila warna utama dari pengaturan tidak sah. */
export const DEFAULT_PRIMARY = "#2563EB";
/** Warna teks gelap untuk latar terang (sama dengan token `--color-text`). */
export const DARK_FOREGROUND = "#0f172a";
/** Warna teks putih untuk latar gelap. */
export const LIGHT_FOREGROUND = "#ffffff";
/** Rasio kontras minimum WCAG 2.2 AA untuk teks biasa. */
export const MIN_CONTRAST = 4.5;

const HEX6 = /^#[0-9a-fA-F]{6}$/;

/** Benar bila `value` heksadesimal 6 digit berawalan `#`. */
export function isHex6(value: unknown): value is string {
  return typeof value === "string" && HEX6.test(value);
}

/** Memecah `#rrggbb` menjadi tiga saluran 0–255. */
export function hexToRgb(hex: string): [number, number, number] {
  const n = Number.parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Menyusun saluran 0–255 menjadi `#rrggbb` huruf kecil. */
export function rgbToHex(r: number, g: number, b: number): string {
  const part = (v: number) =>
    Math.round(Math.min(255, Math.max(0, v)))
      .toString(16)
      .padStart(2, "0");
  return `#${part(r)}${part(g)}${part(b)}`;
}

function channel(v: number): number {
  const s = v / 255;
  return s <= 0.039_28 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

/** Luminans relatif WCAG dari warna heksadesimal 6 digit. */
export function luminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex);
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** Rasio kontras WCAG antara dua warna heksadesimal 6 digit (1–21). */
export function contrastRatio(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  const [hi, lo] = la >= lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

/** Putih atau hampir-hitam, mana yang kontrasnya lebih tinggi terhadap `bg`. */
export function readableForeground(bg: string): typeof DARK_FOREGROUND | typeof LIGHT_FOREGROUND {
  return contrastRatio(bg, LIGHT_FOREGROUND) >= contrastRatio(bg, DARK_FOREGROUND)
    ? LIGHT_FOREGROUND
    : DARK_FOREGROUND;
}
