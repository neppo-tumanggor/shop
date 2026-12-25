# Frontend (Next.js 16)

Aplikasi toko dan panel admin. Aturan kerja ada di [`CLAUDE.md`](CLAUDE.md); standar lengkap di
`../.docs/docs-dev/engineering-standards.md` bagian 3; desain visual di `../.docs/docs-dev/ui-ux-design.md`.

## Menjalankan

```sh
pnpm install --frozen-lockfile
# API harus jalan di 127.0.0.1:8080 (lihat README di akar repositori)
export PUBLIC_ORIGIN=http://localhost:3000   # origin publik; http hanya untuk localhost
export REVALIDATE_SECRET="$(openssl rand -hex 32)"   # rahasia pengosongan cache, sama dengan worker
pnpm dev                                     # /api/v1/* diteruskan ke API lewat rewrites
```

| Variabel (server Next.js) | Isi                                                                                                                      |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `PUBLIC_ORIGIN`           | Wajib. Origin publik tanpa path; `https` kecuali loopback                                                                |
| `REVALIDATE_SECRET`       | Wajib. Rahasia bersama dengan `app-worker` (minimal 32 karakter) untuk `POST /internal/revalidate`; tidak pernah dicetak |
| `API_INTERNAL_URL`        | Alamat API dari server Next.js; bawaan `http://127.0.0.1:8080`, harus loopback kecuali `API_ALLOW_PUBLIC_URL=1`          |
| `API_ALLOW_PUBLIC_URL`    | `1` mengizinkan `API_INTERNAL_URL` non-loopback (hindari)                                                                |
| `API_DEV_REWRITE`         | `1` mengaktifkan rewrites `/api/v1/*` pada build produksi (hanya untuk E2E; di produksi Caddy yang meneruskan, SPEC-040) |

Konfigurasi divalidasi sekali saat start (`src/instrumentation.ts`); bila salah, server berhenti dengan pesan
yang menyebut nama variabel dan alasan, tidak pernah nilainya. Jangan memakai `NEXT_PUBLIC_` untuk rahasia
atau alamat internal.

## Perintah

| Perintah                                             | Fungsi                                                                                                    |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| `pnpm lint` · `pnpm typecheck` · `pnpm format:check` | Gerbang statis (0 peringatan)                                                                             |
| `pnpm lint:tokens`                                   | Gagal bila ada warna lepas (heks, `rgb()`, dll.) di luar `globals.css` dan `lib/theme`                    |
| `pnpm test` · `pnpm test:coverage`                   | Vitest (+ `fast-check`, Testing Library, axe); ambang cakupan 75 % global, 85 % `lib` dan `components/ui` |
| `pnpm generate:api`                                  | Meregenerasi `src/lib/api/schema.d.ts` dari `../backend/openapi.json` (CI membandingkan hasilnya)         |
| `pnpm test:e2e`                                      | Playwright terhadap `next start` + API + PostgreSQL sungguhan (lihat bawah)                               |

## Struktur

```
src/
├── proxy.ts            # /admin/*: alihkan tanpa cookie sesi, CSP bernonce (bukan middleware.ts)
├── instrumentation.ts  # validasi konfigurasi saat start
├── app/                # halaman tipis: hanya merakit features/ dan components/ui
├── features/           # logika per fitur; fitur tidak saling impor
├── components/ui/      # UI_Kit: Base UI + Tailwind
├── lib/                # api, session, security, theme, format, validation, hooks, query, messages
└── styles/globals.css  # token desain (@theme)
```

Aturan yang ditegakkan ESLint (`eslint.config.mjs`, diuji di `src/test/lint-config.test.ts`): tidak ada impor
antar-fitur atau siklus, `fetch` hanya di `src/lib/api`, tidak ada `localStorage`/`sessionStorage`/`document.cookie`,
`GET /admin/me` hanya dari `lib/session`, ikon Lucide diimpor per nama, dan tidak ada klien basis data (ADR-004).

Tips: di Server Component dan `error.tsx`, impor komponen langsung dari berkasnya
(`@/components/ui/empty-state`), bukan dari `@/components/ui`; barel menarik seluruh Base UI ke JavaScript awal toko.

## Menambah halaman admin baru

1. **Rute tipis** di `src/app/admin/<slug>/page.tsx` yang hanya merakit komponen fitur. Layout admin sudah memasang
   `AdminQueryProvider`, `AdminSessionProvider`, `ToastProvider`, dan `AdminShell`; `proxy.ts` mengalihkan tanpa sesi.
2. **Fitur** di `src/features/admin-<nama>/` (tidak mengimpor fitur lain). Teks UI masuk ke `src/lib/messages.ts`.
3. **Data**: tambahkan pembungkus di `src/lib/api/` memakai `call()`, lalu pakai di TanStack Query dengan
   `unwrap()` (`useQuery({ queryKey, queryFn: async () => unwrap(await listX()) })`). Tampilkan `Skeleton`,
   `EmptyState`, dan `ErrorState` untuk tiga keadaan.
4. **Formulir**: `useApiForm(["kolom_api", ...])` menolak kirim ganda, memetakan `details.fields`, dan menjalankan
   hitung mundur 429. Validasi klien (`zod` di `lib/validation`) hanya bantuan; pesan backend tetap sumber kebenaran.
5. **Menu**: ubah `available: true` pada entri di `src/features/admin-shell/nav.ts` (izin menyaring tampilan menu).
6. **Izin**: `useAdminSession().can("izin.nama")` untuk menyembunyikan aksi; otorisasi sebenarnya di API.

## E2E lokal

```sh
# 1. PostgreSQL + migrasi (psql -f backend/migrations/*.sql), lalu API dan CLI:
export DATABASE_URL=postgres://shop:shop@localhost:5432/shop_e2e
export APP_SECRET_KEY="$(openssl rand -base64 32)" PUBLIC_ORIGIN=http://localhost:3000
(cd ../backend && cargo build -p app-api -p app-cli && ./target/debug/app-api &)
# 2. Frontend produksi dengan rewrites ke API:
API_DEV_REWRITE=1 pnpm build && pnpm start &
# 3. Playwright (pasang peramban sekali: pnpm exec playwright install chromium; atau PW_CHANNEL=chrome)
pnpm test:e2e
```

Uji membuat Pemilik lewat `app-cli create-owner` (kata sandi via stdin) dan menghitung kode TOTP sendiri (RFC 6238).
API membatasi 20 percobaan masuk per IP per 10 menit; bila mengulang uji berkali-kali secara lokal, kosongkan tabel
`admin_login_throttle`.
