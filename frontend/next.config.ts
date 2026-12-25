import type { NextConfig } from "next";

const apiTarget = (process.env.API_INTERNAL_URL?.trim() || "http://127.0.0.1:8080").replace(
  /\/+$/,
  "",
);

// Pengembangan (dan uji E2E lewat API_DEV_REWRITE=1): seluruh `/api/v1/*` diteruskan ke API.
// Produksi: Caddy yang meneruskan `/api/v1/*` (SPEC-040), tanpa hop lewat Node.
const proxyApi = process.env.NODE_ENV !== "production" || process.env.API_DEV_REWRITE === "1";

// Toko (SPEC-013 C10): CSP tetap karena halaman yang tersimpan di cache tidak bisa membawa nonce
// per permintaan. `'unsafe-inline'` diperlukan karena Next.js menyisipkan data halaman sebagai
// skrip sebaris; risikonya dibatasi React yang meng-escape teks, tidak adanya HTML dari pengguna,
// dan cookie sesi admin yang `HttpOnly`. Panel admin memakai CSP bernonce dari `proxy.ts`.
const STORE_CSP = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data:",
  "font-src 'self'",
  "connect-src 'self'",
  "object-src 'none'",
  "base-uri 'self'",
  "frame-ancestors 'none'",
  "form-action 'self'",
].join("; ");

const nextConfig: NextConfig = {
  reactStrictMode: true,
  poweredByHeader: false,
  // Cache halaman dan data hanya di memori dengan batas 32 MB (SPEC-013 R10.6): pengunjung yang
  // membuka banyak alamat acak tidak bisa memenuhi disk.
  cacheMaxMemorySize: 32 * 1024 * 1024,
  experimental: {
    isrFlushToDisk: false,
    // Cache navigasi peramban bawaan 5 menit terlalu lama untuk harga dan stok.
    staleTimes: { dynamic: 0, static: 60 },
  },
  images: {
    formats: ["image/webp"],
    // Hanya jalur gambar produk yang boleh dioptimalkan; sumber lain ditolak 400 (R9.1).
    localPatterns: [{ pathname: "/api/v1/media/images/**", search: "" }],
    qualities: [75],
    deviceSizes: [640, 750, 828, 1080, 1200],
    imageSizes: [96, 160, 256, 384],
    minimumCacheTTL: 31_536_000,
    maximumDiskCacheSize: 500_000_000,
  },
  rewrites() {
    // Pengoptimal gambar mengambil sumbernya lewat router Next.js sendiri, bukan lewat Caddy, jadi
    // jalur media diteruskan ke API di semua lingkungan (R9.3). Permintaan peramban langsung ke
    // `/api/v1/*` di produksi tetap dilayani Caddy.
    const media = {
      source: "/api/v1/media/images/:path*",
      destination: `${apiTarget}/api/v1/media/images/:path*`,
    };
    return Promise.resolve(
      proxyApi
        ? [{ source: "/api/v1/:path*", destination: `${apiTarget}/api/v1/:path*` }]
        : [media],
    );
  },
  headers() {
    const common = [
      { key: "Content-Security-Policy", value: STORE_CSP },
      { key: "X-Content-Type-Options", value: "nosniff" },
      { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
      { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=()" },
    ];
    // Semua jalur kecuali `/admin` (CSP bernonce dari `proxy.ts`).
    return Promise.resolve([{ source: "/((?!admin(?:/|$)).*)", headers: common }]);
  },
};

export default nextConfig;
