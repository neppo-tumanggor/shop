import "server-only";

/** Konfigurasi server Next.js yang sudah tervalidasi. */
export type ServerEnv = { apiInternalUrl: URL; publicOrigin: URL };

/** Kesalahan konfigurasi; pesannya menyebut nama variabel dan alasan, tidak pernah nilainya. */
export class ConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ConfigError";
  }
}

const LOOPBACK = new Set(["127.0.0.1", "[::1]", "::1", "localhost"]);

function parseUrl(name: string, raw: string): URL {
  try {
    return new URL(raw);
  } catch {
    throw new ConfigError(`${name} bukan URL yang sah`);
  }
}

/**
 * Membaca dan memvalidasi variabel lingkungan server. Fungsi murni (sumber disuntikkan).
 *
 * - `API_INTERNAL_URL` (bawaan `http://127.0.0.1:8080`) harus loopback kecuali `API_ALLOW_PUBLIC_URL=1`.
 * - `PUBLIC_ORIGIN` harus `https:`; `http:` hanya untuk loopback (pengembangan dan uji).
 */
export function parseServerEnv(source: Readonly<Record<string, string | undefined>>): ServerEnv {
  const rawApi = source.API_INTERNAL_URL?.trim() || "http://127.0.0.1:8080";
  const api = parseUrl("API_INTERNAL_URL", rawApi);
  if (api.protocol !== "http:" && api.protocol !== "https:") {
    throw new ConfigError("API_INTERNAL_URL harus berskema http atau https");
  }
  if (api.username || api.password) {
    throw new ConfigError("API_INTERNAL_URL tidak boleh memuat info pengguna");
  }
  const allowPublic = source.API_ALLOW_PUBLIC_URL === "1";
  if (!allowPublic && !(api.protocol === "http:" && LOOPBACK.has(api.hostname))) {
    throw new ConfigError(
      "API_INTERNAL_URL harus berupa alamat http loopback (127.0.0.1, ::1, localhost) kecuali API_ALLOW_PUBLIC_URL=1",
    );
  }

  const rawOrigin = source.PUBLIC_ORIGIN?.trim();
  if (!rawOrigin) throw new ConfigError("PUBLIC_ORIGIN belum diatur");
  const origin = parseUrl("PUBLIC_ORIGIN", rawOrigin);
  const originOk =
    (origin.protocol === "https:" ||
      (origin.protocol === "http:" && LOOPBACK.has(origin.hostname))) &&
    origin.pathname === "/" &&
    !origin.search &&
    !origin.hash &&
    !origin.username &&
    !origin.password;
  if (!originOk) {
    throw new ConfigError(
      "PUBLIC_ORIGIN harus berbentuk https://host[:port] tanpa jalur (http hanya untuk localhost)",
    );
  }
  return { apiInternalUrl: api, publicOrigin: origin };
}

let cached: ServerEnv | undefined;

/** Konfigurasi server; divalidasi sekali (dipanggil saat start lewat `instrumentation.ts`). */
export function getServerEnv(): ServerEnv {
  cached ??= parseServerEnv(process.env);
  return cached;
}
