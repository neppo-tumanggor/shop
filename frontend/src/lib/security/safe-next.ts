const FALLBACK = "/admin";
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;

/**
 * Memvalidasi tujuan setelah masuk. Hanya jalur relatif yang diawali `/admin` di situs yang sama
 * yang lolos; selain itu mengembalikan `/admin`. Dipakai di Proxy dan halaman masuk.
 */
export function safeNext(input: string | null | undefined): string {
  if (typeof input !== "string" || input.length === 0 || input.length > 2048) return FALLBACK;
  if (CONTROL.test(input) || input.includes("\\") || input.includes("//")) return FALLBACK;
  if (!(input === "/admin" || /^\/admin[/?#]/.test(input))) return FALLBACK;
  try {
    const base = "http://safe-next.invalid";
    const url = new URL(input, base);
    if (url.origin !== base) return FALLBACK;
    if (!(url.pathname === "/admin" || url.pathname.startsWith("/admin/"))) return FALLBACK;
    return `${url.pathname}${url.search}${url.hash}`;
  } catch {
    return FALLBACK;
  }
}
