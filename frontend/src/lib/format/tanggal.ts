/** Zona waktu bawaan toko. */
export const DEFAULT_TIME_ZONE = "Asia/Jakarta";

/** Memformat tanggal ISO menjadi `21 Des 2026` (lokal id-ID, zona dapat disetel). */
export function formatTanggal(iso: string, timeZone: string = DEFAULT_TIME_ZONE): string {
  return new Intl.DateTimeFormat("id-ID", {
    day: "numeric",
    month: "short",
    year: "numeric",
    timeZone,
  }).format(new Date(iso));
}

/** Memformat waktu ISO menjadi `21 Des 2026, 14.05` (lokal id-ID, zona dapat disetel). */
export function formatWaktu(iso: string, timeZone: string = DEFAULT_TIME_ZONE): string {
  const time = new Intl.DateTimeFormat("id-ID", {
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
    timeZone,
  }).format(new Date(iso));
  return `${formatTanggal(iso, timeZone)}, ${time}`;
}
