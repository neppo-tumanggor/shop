/**
 * Dipanggil sekali saat server Next.js start: memvalidasi konfigurasi (fail-fast, R1.3).
 * Bila tidak sah, galat dilempar sehingga server tidak start; pesannya menyebut nama variabel
 * dan alasan, tidak pernah nilainya.
 */
export async function register(): Promise<void> {
  if (process.env.NEXT_RUNTIME !== "nodejs") return;
  const { getServerEnv } = await import("@/lib/env");
  getServerEnv();
}
