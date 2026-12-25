# Module Map — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.5 | 2026-12-21 | Neppo | Draf |

> Pemetaan konkret dari konteks (`domain-map.md`) dan hubungan (`context-map.md`) ke **modul kode**: crate dan modul Rust, route dan fitur Next.js, skrip deploy. Dipakai sebagai peta kerja AI agent: setiap kebutuhan (FR) punya tempat yang jelas.

## 1. Struktur repositori

```
shop/                          # satu repositori (monorepo) di GitHub
├── .docs/                     # dokumen proyek (ISO + docs-dev)
├── .docs-master/              # templat (salinan dari repo docs-master)
├── backend/                   # Rust workspace
│   ├── Cargo.toml             # workspace, versi dependensi terpusat
│   ├── crates/                # crate per konteks (bagian 2)
│   ├── migrations/            # migrasi SQLx berurutan, satu folder
│   └── tests/                 # uji arsitektur dan uji integrasi lintas konteks
├── frontend/                  # Next.js (App Router, TypeScript strict)
├── deploy/                    # skrip pasang, perbarui, backup, konfigurasi Caddy/systemd
├── tools/                     # generator data uji, skrip k6, Lighthouse CI
└── .github/workflows/         # CI GitHub Actions
```

## 2. Backend: crate dan tanggung jawab

### 2.1 Struktur internal setiap crate domain

```
crates/domain-<konteks>/src/
├── lib.rs            # hanya mengekspor API publik (bagian "Publik" di tabel 2.2)
├── domain/           # agregat, value object, aturan, error domain (tanpa SQL/HTTP/async I/O)
├── application/      # use case: memuat agregat, memanggil aturan, transaksi, menulis outbox
├── infrastructure/   # repositori SQLx, adaptor (FileStore, Mailer, dsb.)
└── tests/            # uji unit domain dan uji repositori
```

Aturan:
- `domain/` tidak bergantung pada `sqlx`, `axum`, atau `tokio` I/O. Uji unitnya murni dan cepat.
- `application/` menerima trait repositori, bukan implementasi SQLx, agar mudah diuji.
- Rute HTTP **tidak** ada di crate domain; semuanya di `app-api`.
- Visibilitas `pub` hanya untuk isi `lib.rs`; sisanya `pub(crate)`.

### 2.2 Daftar crate

| Crate | Konteks | Modul utama | Publik (dipakai crate lain) | Tabel milik | FR | Tahap |
|-------|---------|-------------|-----------------------------|-------------|----|-------|
| `shared-kernel` | — | `money` (Rupiah), `ids`, `clock`, `address`, `error`, `pagination` | Semua isinya | — | — | M1 |
| `file-store` | — | `FileStore` (trait), `FileKey`, `LocalFileStore`, `MemoryFileStore` (SPEC-011, ADR-017) | `put`, `get`, `delete`, `list`, `check_writable` | — (berkas di `FILE_STORE_ROOT`) | FR-030 | M2 |
| `domain-catalog` | Katalog | `product`, `variant`, `category` (SPEC-011: `domain/product`, `variant`, `image`, `product_plan`, `product_events`, `listing`; `application/products`, `images`; `infrastructure/product_repo`, `image_repo`) (SPEC-010: `domain/category`, `slug`, `tree`, `events`; `application/categories`; `infrastructure/category_repo`), `image`, `search` | `Catalog` (`categories`, `products`, `images`), `get_variants_for_checkout`, `get_variants_for_display`, `variant_exists` | `catalog_products`, `catalog_variants`, `catalog_categories`, `catalog_images` | FR-001–004, FR-030 | M2 |
| `domain-inventory` | Inventori | SPEC-012: `domain/quantity`, `stock`, `reservation`, `reserve_plan`, `movement`, `events`; `application/inventory`, `lifecycle`; `infrastructure/stock_repo` | `Inventory` (`reserve`, `commit_reservation`, `release_reservation`, `restock`, `available`, `get`, `list`, `movements`, `adjust`, `set_threshold`), `impl VariantLifecycle` (`variants_created`, `variants_removing`) | `inventory_stock`, `inventory_reservations`, `inventory_movements` | FR-031 | M2 |
| `domain-cart` | Keranjang | `cart`, `cart_item` | `take_items`, `clear` | `cart_carts`, `cart_items` | FR-005 | M3 |
| `domain-sales` | Penjualan | `order`, `order_item`, `status`, `checkout`, `timeouts`, `auto_complete` | Use case `PlaceOrder`, `ConfirmPayment`, `CancelOrder`, `CompleteOrder`, `ExpireUnpaidOrders`, `AutoCompleteShipped` | `sales_orders`, `sales_order_items`, `sales_order_history` | FR-006, FR-026, FR-028, FR-032 | M3 |
| `domain-payment` | Pembayaran | `payment`, `proof`, `provider` (trait `PaymentProvider`), `registry` | `create_payment`, `update_amount`, `confirm`, `reject`, trait `PaymentProvider` | `payment_payments`, `payment_proofs` | FR-020–023 | M3 |
| `payment-manual` | Pembayaran (plugin) | `manual_transfer` | `ManualTransfer: PaymentProvider` | — | FR-020, FR-021 | M3 |
| `domain-shipping` | Pengiriman | `rate`, `quote`, `shipment`, `csv_import` | `quote`, `set_manual_fee`, `set_tracking` | `shipping_rates`, `shipping_shipments` | FR-024, FR-025, FR-027 | M3 |
| `domain-customer` | Pelanggan | `customer`, `address_book`, `auth`, `consent`, `privacy` (ekspor/hapus) | `get_checkout_profile`, `authenticate_customer` | `customer_customers`, `customer_addresses`, `customer_consents`, `customer_sessions` | FR-007, FR-008, FR-043, FR-044 | M4 |
| `domain-promotion` | Promosi | `coupon`, `rules` | `validate`, `redeem`, `revert` | `promotion_coupons`, `promotion_redemptions` | FR-009, FR-036 | M4 |
| `domain-review` | Ulasan | `review` | — | `review_reviews` | FR-010 | 1.x |
| `domain-store` | Toko | `settings`, `theme`, `bank_accounts`, `smtp_config` (terenkripsi) | `settings()` (cache), `smtp_config()` | `store_settings`, `store_bank_accounts` | FR-034, FR-040 | M4 |
| `domain-admin-access` | Akses admin | `admin_user`, `role`, `permission`, `totp`, `session`, `rate_limit` | `authenticate`, `authorize`, enum `Permission` | `admin_users`, `admin_sessions`, `admin_challenges`, `admin_login_throttle` (peran tetap di kode, tanpa tabel `admin_roles`) | FR-035, FR-038 | M1 |
| `domain-audit` | Audit | `entry`, `consumer` | — (hanya konsumen event) | `audit_entries` (hanya tambah) | FR-039 | M4 |
| `supervisor` | Infrastruktur bersama | `tree` (pohon supervisi), `policy` (jeda bertambah, intensitas restart), `health` (status job untuk `/ready` dan metrik), `shutdown` (CancellationToken) | `spawn_supervised`, `RestartPolicy`, `JobHealth` | — | ADR-014 | M1 |
| `secret-box` | Infrastruktur bersama | `SecretBox` (AES-256-GCM, format berversi, AAD) | `seal`, `open` | — | — | M1 |
| `outbox` | Infrastruktur bersama | `writer` (tulis event dalam transaksi), `dispatcher` | `write_event(tx, event)`, `Event` amplop | `outbox_events` | — | M1 |
| `notification` | Notifikasi | `templates` (email HTML+teks), `consumer`, `mailer` (ACL SMTP), `retry` | — (hanya konsumen event) | `notification_emails` | FR-040–042 | M4 |
| `reporting` | Pelaporan | `sales_report`, `csv_export` | Fungsi baca laporan | View `report_*` | FR-033 | M4 |
| `app-api` | Komposisi | `routes/store`, `routes/admin`, `middleware` (catch-panic, timeout, batas konkurensi, auth, CSRF, rate limit, security headers), `openapi`, `errors` | Binary | — | Semua | M1+ |
| `app-worker` | Komposisi | `jobs/outbox`, `jobs/expire_unpaid`, `jobs/auto_complete`, `jobs/low_stock`, `scheduler` (semua job di bawah `supervisor`) | Binary | — | FR-026, FR-028, FR-041, FR-042 | M1+ |
| `app-cli` | Operasi | `migrate`, `create-owner`, `check-config`, `reset-2fa` | Binary | — | FR-050 | M5 |

> Catatan: `outbox` ditambahkan sebagai crate infrastruktur bersama (bukan konteks domain) agar semua konteks bisa menulis event tanpa bergantung pada Notifikasi atau Audit. Ini sesuai aturan `context-map.md` bagian 5.2.

### 2.3 Rute API (`app-api`)

Semua di bawah `/api/v1`. Skema OpenAPI dihasilkan dari kode.

| Grup | Rute utama | Use case / crate | Izin |
|------|-----------|------------------|------|
| Toko: katalog | `GET /products`, `GET /products/{slug}`, `GET /media/images/{id}`, `GET /categories`, `GET /categories/{slug}`, `GET /search?q=`, `GET /search/suggestions?q=`, `GET /sitemap` (SPEC-013); halaman toko `/`, `/kategori`, `/c/{slug}`, `/p/{slug}`, `/cari` | catalog | Publik |
| Toko: keranjang | `GET/POST/PATCH/DELETE /cart/items` | cart | Publik (cookie keranjang) |
| Toko: checkout | `POST /checkout/quote`, `POST /orders` | sales (`PlaceOrder`) | Publik + CSRF |
| Toko: pesanan | `GET /orders/{token}`, `POST /orders/{token}/payment-proofs` | sales, payment | Token pesanan (tautan email) |
| Toko: akun | `POST /auth/register`, `/auth/login`, `/auth/logout`, `/auth/reset`, `GET /me/orders`, `/me/addresses`, `POST /me/privacy/export`, `/me/privacy/delete` | customer | Pelanggan |
| Toko: info | `GET /store` (nama, tema, kontak) | store | Publik |
| Admin: auth | `POST /admin/auth/login`, `/admin/auth/totp`, `/admin/auth/logout` | admin-access | — |
| Admin: pesanan | `GET /admin/orders`, `GET /admin/orders/{id}`, `POST .../payment/confirm`, `.../payment/reject`, `.../shipping-fee`, `.../shipment`, `.../complete`, `.../cancel` | sales, payment, shipping | `Orders*` |
| Admin: produk | `GET/POST/PATCH/DELETE /admin/products`, `GET/POST/PATCH/DELETE /admin/categories`, `PUT /admin/categories/order`, `POST /admin/products/bulk` (SPEC-014), `POST /admin/uploads/images`, `GET /admin/uploads/images/{id}` | catalog, inventory | `Products*` |
| Admin: inventori | `GET /admin/inventory/stock`, `GET/PATCH /admin/inventory/stock/{variant_id}`, `GET /admin/inventory/stock/{variant_id}/movements`, `POST /admin/inventory/adjustments` (SPEC-012) | inventory, catalog | `ProductsRead` / `ProductsWrite` |
| Admin: pelanggan | `GET /admin/customers`, `GET /admin/customers/{id}` | customer | `CustomersRead` |
| Admin: kupon | `GET/POST/PATCH/DELETE /admin/coupons` | promotion | `Coupons*` |
| Admin: pengiriman | `GET/PUT /admin/shipping/rates`, `POST /admin/shipping/rates/import` | shipping | `SettingsShipping` |
| Admin: laporan | `GET /admin/reports/sales`, `GET /admin/reports/sales.csv` | reporting | `ReportsRead` |
| Admin: pengaturan | `GET/PUT /admin/settings/{store,theme,bank-accounts,smtp,payment-timeout}`, `POST /admin/settings/smtp/test` | store | `Settings*` (Pemilik) |
| Admin: pengguna | `GET/POST/PATCH/DELETE /admin/users`, `GET /admin/roles` | admin-access | `UsersManage` (Pemilik) |
| Admin: audit | `GET /admin/audit` | audit | `AuditRead` (Pemilik) |
| Admin: dasbor | `GET /admin/dashboard` | reporting, sales, inventory | `DashboardRead` |
| Sistem | `GET /health`, `GET /ready` | — | Internal |

### 2.4 Pekerjaan latar (`app-worker`)

| Job | Jadwal | Crate | FR |
|-----|--------|-------|----|
| `outbox_dispatch` | Terus-menerus (polling 1 detik / `LISTEN/NOTIFY`) | outbox → notification, audit | FR-039, FR-041, FR-042 |
| `expire_unpaid_orders` | Setiap 5 menit | sales, inventory | FR-026 |
| `auto_complete_shipped` | Setiap jam | sales | FR-028 |
| `low_stock_check` | Setiap jam | inventory | — |
| `cleanup_sessions_carts` | Harian | customer, cart, admin-access | — |
| `image_gc` | Setiap jam | catalog (`Images::gc`, `file-store`) | FR-030 |
| `email_retry` | Terus-menerus | notification | FR-041 |

## 3. Frontend: Next.js

### 3.1 Struktur

```
frontend/src/
├── proxy.ts                         # /admin/*: alihkan tanpa cookie sesi + CSP bernonce (pengganti middleware.ts)
├── instrumentation.ts               # validasi konfigurasi server saat start (fail-fast)
├── app/
│   ├── (store)/                     # toko, dirender server (SSR/ISR)
│   │   ├── layout.tsx, page.tsx     # shell toko + beranda statis
│   │   ├── c/[slug]/page.tsx        # kategori
│   │   ├── p/[slug]/page.tsx        # detail produk
│   │   ├── search/page.tsx
│   │   ├── cart/page.tsx
│   │   ├── checkout/page.tsx
│   │   ├── order/[token]/page.tsx   # pembayaran + lacak pesanan
│   │   ├── account/...              # masuk, daftar, pesanan, alamat, privasi
│   │   └── info/[slug]/page.tsx     # tentang, kontak, kebijakan
│   ├── admin/                       # panel admin, dirender klien setelah login (selalu dinamis: nonce CSP)
│   │   ├── layout.tsx               # AdminQueryProvider + AdminSessionProvider + ToastProvider + AdminShell
│   │   ├── login/page.tsx, ganti-kata-sandi/page.tsx
│   │   ├── page.tsx                 # dasbor
│   │   ├── orders/..., products/..., categories/..., customers/...
│   │   ├── coupons/..., reports/..., settings/[section]/page.tsx
│   │   └── onboarding/page.tsx
│   ├── layout.tsx                   # lang="id", font Plus Jakarta Sans, tema bawaan (nanti dari pengaturan toko)
│   └── error.tsx, global-error.tsx, not-found.tsx
├── features/                        # logika per konteks (selaras dengan crate)
│   ├── catalog/  cart/  checkout/  order/  payment/  shipping/
│   ├── account/  promotion/  store-theme/  store-shell/
│   ├── admin-auth/  admin-shell/    # SPEC-007: alur masuk, ganti kata sandi, kerangka panel
│   └── admin/{orders,products,customers,coupons,reports,settings,users,audit,command-palette}/
├── components/ui/                   # pustaka komponen: Base UI + Tailwind (ui-ux-design bagian 6)
├── lib/
│   ├── api/                         # schema.d.ts (generate), client (openapi-fetch), server, problem, csrf, admin
│   ├── session/                     # AdminSessionProvider, can(), satu-satunya pemanggil GET /admin/me
│   ├── security/                    # safeNext, decideAdminAccess, buildCsp, newNonce
│   ├── theme/                       # kontras WCAG, themeStyle
│   ├── query/                       # TanStack Query (panel admin saja)
│   ├── hooks/                       # useApiForm, useCountdown
│   ├── format/                      # Rupiah, tanggal Indonesia
│   ├── validation/                  # skema formulir (zod; sama dengan aturan backend)
│   ├── env.ts, messages.ts          # konfigurasi server tervalidasi; teks UI terpusat
└── styles/globals.css               # token desain (ui-ux-design bagian 3)
```

Aturan:
- `app/` hanya berisi halaman tipis yang memanggil `features/`.
- Sebuah fitur hanya boleh memakai `components/ui`, `lib`, dan fiturnya sendiri; berbagi lewat `lib` atau komponen UI, bukan saling impor antar-fitur.
- Panggilan data hanya lewat `lib/api`; tidak ada akses basis data dari Next.js (ADR-004). ESLint menegakkan aturan impor antar-fitur, `fetch`, penyimpanan peramban, dan `GET /admin/me` (SPEC-007).
- Jalur peramban ke API: `/api/v1/*` pada origin yang sama; di pengembangan lewat `rewrites` Next.js, di produksi lewat Caddy (SPEC-040).
- Halaman toko dirender di server dan di-cache singkat; panel admin tidak di-cache.

### 3.2 Halaman → fitur → API

| Halaman | Fitur | API | User story |
|---------|-------|-----|-----------|
| Beranda, kategori, cari | `catalog` | `GET /products`, `/categories`, `/search` | US-01 |
| Detail produk | `catalog`, `cart` | `GET /products/{slug}`, `POST /cart/items` | US-02 |
| Keranjang | `cart` | `/cart/items` | US-03 |
| Checkout | `checkout`, `shipping`, `promotion` | `POST /checkout/quote`, `POST /orders` | US-03, US-07 |
| Pesanan / pembayaran | `order`, `payment` | `GET /orders/{token}`, `POST .../payment-proofs` | US-04, US-05 |
| Akun | `account` | `/auth/*`, `/me/*` | US-06, US-08 |
| Admin dasbor | `admin/orders`, `admin/reports` | `GET /admin/dashboard` | US-22 |
| Admin pesanan | `admin/orders` | `/admin/orders/*` | US-23, US-24, US-31 |
| Admin produk, kategori | `admin/products` | `/admin/products`, `/admin/categories` | US-20, US-21 |
| Admin pengaturan | `admin/settings`, `store-theme` | `/admin/settings/*`, `/admin/shipping/rates` | US-25, US-28, US-30 |
| Admin pengguna, audit | `admin/users`, `admin/audit` | `/admin/users`, `/admin/audit` | US-26 |
| Admin laporan | `admin/reports` | `/admin/reports/*` | US-27 |
| Admin kupon | `admin/coupons` | `/admin/coupons` | US-29 |
| Pencarian Ctrl+K | `admin/command-palette` | `/admin/orders`, `/admin/products`, `/admin/customers` (cari) | — |

## 4. Deploy dan operasi (`deploy/`)

| Modul | Isi | FR / Q |
|-------|-----|--------|
| `install.sh` | Pasang paket (PostgreSQL, Caddy, Node.js), buat pengguna sistem, salin binary dan build Next.js, jalankan migrasi, buat akun Pemilik | FR-050, Q-24 |
| `update.sh` | Backup → unduh rilis bertanda tangan → verifikasi checksum → migrasi → restart bergilir | FR-051, Q-25 |
| `backup.sh`, `restore.sh` | Backup basis data + file, arsip WAL, enkripsi, kirim ke lokasi luar (menunggu keputusan) | FR-052, Q-17 |
| `harden.sh` | SSH hanya kunci, firewall, fail2ban, pembaruan keamanan otomatis, NTP | RISK-008 |
| `systemd/` | `shop-api.service`, `shop-worker.service`, `shop-web.service` dengan `Restart=always`, `WatchdogSec`, `MemoryMax`; timer backup | ADR-007, ADR-014 |
| `caddy/Caddyfile` | TLS otomatis, header keamanan, batas laju, proxy ke Next.js dan API | Q-20, RISK-013 |
| `monitoring/` | Pemeriksaan uptime, sumber daya, peringatan | Q-15, Q-16 |

## 5. Urutan pembangunan per tahap

| Tahap (`07`) | Modul yang dibangun |
|--------------|---------------------|
| M1 Fondasi | Workspace, `shared-kernel`, `supervisor`, `outbox`, `domain-admin-access`, kerangka `app-api` dan `app-worker`, migrasi awal, CI (uji, lint, audit, uji arsitektur), kerangka Next.js + `components/ui` dasar + `lib/api` |
| M2 Katalog | `domain-catalog`, `domain-inventory`, rute katalog, fitur `catalog` dan `admin/products` |
| M3 Pesanan | `domain-cart`, `domain-sales`, `domain-payment`, `payment-manual`, `domain-shipping`, fitur `cart`, `checkout`, `order`, `payment`, `admin/orders` |
| M4 Akun, email, admin | `domain-customer`, `domain-promotion`, `domain-store`, `domain-audit`, `notification`, `reporting`, fitur sisanya |
| M5 Operasional | `app-cli`, seluruh `deploy/` |
| M6–M7 | Perbaikan, kinerja, keamanan; tanpa modul baru |

## 6. Matriks FR → modul

| FR | Backend | Frontend |
|----|---------|----------|
| FR-001–004 | `domain-catalog` | `features/catalog` |
| FR-005 | `domain-cart` | `features/cart` |
| FR-006 | `domain-sales` (`PlaceOrder`) | `features/checkout` |
| FR-007, FR-008 | `domain-customer` | `features/account` |
| FR-009, FR-036 | `domain-promotion` | `features/checkout`, `features/admin/coupons` |
| FR-010 | `domain-review` (1.x) | — |
| FR-020–023 | `domain-payment`, `payment-manual` | `features/payment`, `features/admin/orders` |
| FR-024, FR-025, FR-027 | `domain-shipping` | `features/checkout`, `features/admin/orders`, `features/admin/settings` |
| FR-026, FR-028 | `domain-sales`, `app-worker` | — |
| FR-030 | `domain-catalog` | `features/admin/products` |
| FR-031 | `domain-inventory` | `features/admin/products` |
| FR-032 | `domain-sales` | `features/admin/orders` |
| FR-033 | `reporting` | `features/admin/reports` |
| FR-034 | `domain-store` | `features/admin/settings`, `features/store-theme` |
| FR-035, FR-038 | `domain-admin-access` | `features/admin/users`, `app/admin/login` |
| FR-037 | `domain-customer` | `features/admin/customers` |
| FR-039 | `domain-audit`, `outbox` | `features/admin/audit` |
| FR-040–042 | `domain-store`, `notification` | `features/admin/settings` |
| FR-043, FR-044 | `domain-customer` | `features/account` |
| FR-050–052 | `app-cli`, `deploy/` | — |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.3 | 2026-12-20 | SPEC-006: tabel admin disesuaikan, crate `secret-box` (ADR-015) | Neppo, Claude |
| 0.4 | 2026-12-21 | SPEC-007: struktur frontend aktual (`proxy.ts`, `lib/security`, `lib/session`, `lib/theme`, fitur `admin-auth` dan `admin-shell`) | Neppo, Claude |
| 0.5 | 2026-12-21 | SPEC-011: modul produk/gambar, crate `file-store`, rute produk dan media, job `image_gc`; aksi massal ke SPEC-014 dan `GET /search` ke SPEC-013 | Claude |
| 0.6 | 2026-12-22 | SPEC-012: modul `domain-inventory`, rute `/admin/inventory/*`, kolom publik `available` (varian) dan `in_stock` (kartu) | Claude |
| 0.7 | 2026-12-25 | SPEC-013: rute `/search`, `/search/suggestions`, `/sitemap` dan alamat halaman toko | Claude |
