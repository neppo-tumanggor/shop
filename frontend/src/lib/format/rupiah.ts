/**
 * Memformat bilangan bulat rupiah menjadi `Rp 125.000` (tanpa desimal; negatif: `-Rp 1.000`).
 * Melempar `RangeError` untuk bilangan non-bulat atau di luar rentang aman (kesalahan pemrogram).
 */
export function formatRupiah(amount: number): string {
  if (!Number.isSafeInteger(amount)) {
    throw new RangeError("Jumlah rupiah harus bilangan bulat yang aman");
  }
  const digits = Math.abs(amount)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  return `${amount < 0 ? "-" : ""}Rp ${digits}`;
}

/**
 * Kebalikan `formatRupiah`; menoleransi "Rp", spasi, dan titik pemisah ribuan.
 * Mengembalikan `null` bila teks bukan bilangan bulat rupiah yang sah.
 */
export function parseRupiah(text: string): number | null {
  const cleaned = text.trim().replace(/\s+/g, "");
  const match = /^(-?)(?:Rp)?(-?)(\d{1,3}(?:\.\d{3})+|\d+)$/i.exec(cleaned);
  if (!match) return null;
  const negative = (match[1] ?? "") === "-" || (match[2] ?? "") === "-";
  const value = Number((match[3] ?? "").replaceAll(".", ""));
  if (!Number.isSafeInteger(value)) return null;
  return (negative ? -value : value) + 0;
}
