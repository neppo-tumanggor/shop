let token: string | null = null;

/** Menyimpan CSRF_Token di memori; hanya dipakai `AdminSessionProvider`. */
export function setCsrfToken(value: string | null): void {
  token = value;
}

/** Membaca CSRF_Token saat ini (atau `null`). */
export function getCsrfToken(): string | null {
  return token;
}

/** Benar untuk metode yang mengubah data (selain GET/HEAD). */
export function needsCsrf(method: string): boolean {
  const m = method.toUpperCase();
  return m !== "GET" && m !== "HEAD";
}

type Refresher = () => Promise<boolean>;
let refresher: Refresher | null = null;

/** Mendaftarkan fungsi pengambil CSRF_Token baru (dipakai saat `CSRF_INVALID`). */
export function setCsrfRefresher(fn: Refresher | null): void {
  refresher = fn;
}

/** Mengambil token baru; `false` bila tidak ada pengambil terdaftar atau pengambilan gagal. */
export async function refreshCsrfToken(): Promise<boolean> {
  return refresher ? refresher() : false;
}
