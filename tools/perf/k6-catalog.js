// SPEC-013 TC-181 (R14.4): 50 permintaan/detik selama 30 detik ke API publik dengan katalog uji
// 10.000 produk (tools/perf/seed.sql). Lulus bila p95 < 20 ms dan tidak ada kesalahan.
//
// Pemakaian: k6 run -e API=http://127.0.0.1:8080/api/v1 tools/perf/k6-catalog.js
import http from "k6/http";
import { check } from "k6";

const API = __ENV.API || "http://127.0.0.1:8080/api/v1";

export const options = {
  scenarios: {
    publik: {
      executor: "constant-arrival-rate",
      rate: 50,
      timeUnit: "1s",
      duration: "30s",
      preAllocatedVUs: 20,
      maxVUs: 100,
    },
  },
  thresholds: {
    http_req_duration: ["p(95)<20"],
    http_req_failed: ["rate==0"],
    checks: ["rate==1"],
  },
};

// Kata "kaos" cocok dengan semua produk (pencarian terberat dalam campuran). Pencarian dengan
// filter harga di atasnya dibatasi < 50 ms oleh TC-167 (R14.5), bukan oleh campuran beban ini.
// Slug contoh berasal dari seed.sql.
const requests = [
  () => `/products?sort=newest&limit=24`,
  () => `/products?sort=price_asc&limit=24&price_min=20000&price_max=40000`,
  () => `/products/kaos-contoh-${1 + Math.floor(Math.random() * 10000)}`,
  () => `/categories`,
  () => `/categories/kategori-${1 + Math.floor(Math.random() * 10)}`,
  () => `/products?category=kategori-${1 + Math.floor(Math.random() * 10)}&limit=24`,
  () => `/search?q=kaos&sort=relevance&limit=24`,
  () => `/search/suggestions?q=kao`,
];

export default function () {
  const path = requests[Math.floor(Math.random() * requests.length)]();
  const response = http.get(`${API}${path}`);
  check(response, { "status 200": (r) => r.status === 200 });
}
