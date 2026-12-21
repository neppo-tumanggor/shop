import type { NextConfig } from "next";

const apiTarget = (process.env.API_INTERNAL_URL?.trim() || "http://127.0.0.1:8080").replace(
  /\/+$/,
  "",
);

// Pengembangan (dan uji E2E lewat API_DEV_REWRITE=1): `/api/v1/*` diteruskan ke API.
// Produksi: Caddy yang meneruskan `/api/v1/*` (SPEC-040), tanpa hop lewat Node.
const proxyApi = process.env.NODE_ENV !== "production" || process.env.API_DEV_REWRITE === "1";

const nextConfig: NextConfig = {
  reactStrictMode: true,
  poweredByHeader: false,
  rewrites() {
    return Promise.resolve(
      proxyApi ? [{ source: "/api/v1/:path*", destination: `${apiTarget}/api/v1/:path*` }] : [],
    );
  },
};

export default nextConfig;
