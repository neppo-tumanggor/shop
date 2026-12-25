import "server-only";

import { getServerEnv } from "@/lib/env";

/**
 * Origin publik toko untuk tautan kanonis, Open Graph, sitemap, dan data terstruktur. Saat build
 * tanpa konfigurasi (mis. pemeriksaan lokal) dipakai alamat lokal supaya `pnpm build` tidak
 * bergantung pada lingkungan; di produksi `PUBLIC_ORIGIN` wajib dan sudah divalidasi saat start.
 */
export function siteOrigin(): string {
  try {
    return getServerEnv().publicOrigin.origin;
  } catch {
    return "http://localhost:3000";
  }
}
