import { revalidateTag } from "next/cache";

import { getServerEnv } from "@/lib/env";
import { isRevalidateAuthorized } from "@/lib/security/revalidate-auth";

/** Tag cache tunggal seluruh katalog (sama dengan `CATALOG_TAG` di `features/catalog`). */
const CATALOG_TAG = "catalog";

/**
 * Titik masuk pengosongan cache toko (SPEC-013 C8), dipanggil `Cache_Refresher` di worker lewat
 * loopback. Hanya menerima rahasia bersama yang benar; badan permintaan diabaikan. `expire: 0`
 * membuat kunjungan berikutnya menunggu data baru, bukan melihat versi lama sekali lagi.
 */
export function POST(request: Request): Response {
  if (
    !isRevalidateAuthorized(request.headers.get("authorization"), getServerEnv().revalidateSecret)
  ) {
    return new Response(null, { status: 401 });
  }
  revalidateTag(CATALOG_TAG, { expire: 0 });
  return new Response(null, { status: 204 });
}
