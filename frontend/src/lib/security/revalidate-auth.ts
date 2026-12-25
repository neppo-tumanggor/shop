import { createHash, timingSafeEqual } from "node:crypto";

/**
 * Memeriksa header `Authorization: Bearer <rahasia>` dalam waktu tetap (SPEC-013 R10.3): kedua sisi
 * di-hash dulu sehingga panjang dan isi rahasia tidak bocor lewat waktu.
 */
export function isRevalidateAuthorized(header: string | null, secret: string): boolean {
  const prefix = "Bearer ";
  const given = header?.startsWith(prefix) ? header.slice(prefix.length) : "";
  const a = createHash("sha256").update(given).digest();
  const b = createHash("sha256").update(secret).digest();
  return timingSafeEqual(a, b) && given.length > 0;
}
