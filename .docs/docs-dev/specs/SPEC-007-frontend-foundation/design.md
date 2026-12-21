# Design Document — SPEC-007 Fondasi frontend

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-21 | Neppo | Ditinjau |

## Overview

Spec ini meletakkan lima fondasi yang dipakai semua halaman: **token desain**, **UI_Kit**, **klien API bertipe**, **model error dan status**, dan **Shell** (toko dan admin). Alur masuk admin dibangun di atasnya sebagai bukti end-to-end dengan API SPEC-006.

Prinsip desain:

1. **Logika di fungsi murni, tampilan tipis.** Semua keputusan yang bisa salah (kontras warna, `safeNext`, `decideAdminAccess`, pemetaan error, format Rupiah, filter menu, pembuat CSP, aturan kata sandi) berupa fungsi murni di `src/lib` dan diuji dengan properti (`fast-check`). Komponen hanya merangkainya.
2. **Server Component sebagai bawaan** (Q-06). Toko dirender di server dan statis bila bisa. Panel admin adalah pulau klien yang dimuat setelah login (`module-map.md` 3.1).
3. **Rahasia sesi tidak pernah menyentuh penyimpanan peramban.** Cookie sesi `HttpOnly` dikelola peramban dan API; CSRF_Token hanya di memori.
4. **Kontrak backend adalah sumber kebenaran.** Tipe dihasilkan dari OpenAPI; pesan error pengguna berasal dari `message` backend; validasi klien hanya bantuan.

Memenuhi Requirement 1–12.

## Architecture

```
frontend/src/
├── proxy.ts                         # keputusan akses admin + CSP nonce (R6)
├── app/
│   ├── layout.tsx                   # lang="id", font, metadata, tema (R2, R10.4)
│   ├── error.tsx, not-found.tsx, global-error.tsx
│   ├── (store)/layout.tsx, page.tsx # Shell toko + beranda statis (R10)
│   └── admin/
│       ├── layout.tsx               # pembungkus: AdminSessionProvider + AdminShell (R7, R9)
│       ├── login/page.tsx           # LoginFlow (R8)
│       ├── ganti-kata-sandi/page.tsx
│       └── page.tsx                 # dasbor sementara
├── features/
│   ├── admin-auth/                  # LoginFlow, TotpEnroll, ChangePasswordForm, hooks
│   └── admin-shell/                 # AdminShell, nav-config, UserMenu
├── components/ui/                   # Button, Field, Input, ... (R3)
├── lib/
│   ├── api/                         # schema.d.ts (generate), client.ts, server.ts, problem.ts
│   ├── session/                     # AdminSessionContext, permissions
│   ├── security/                    # safe-next.ts, csp.ts, access.ts
│   ├── theme/                       # contrast.ts, theme-style.ts
│   ├── format/                      # rupiah.ts, tanggal.ts
│   ├── validation/                  # schemas (zod)
│   ├── env.ts                       # konfigurasi server tervalidasi (R1.3)
│   └── messages.ts                  # teks UI terpusat (R1.5)
└── styles/globals.css               # @theme: token desain (R2)
```

Aliran data:

```
Peramban ─(/api/v1/*, cookie, X-CSRF-Token)──► Caddy (prod) / rewrites Next (dev) ──► API :8080
Server Component ─(API_INTERNAL_URL, tanpa cookie pembeli di toko)────────────────► API :8080
proxy.ts: /admin/* tanpa cookie ──► 307 /admin/login?next=…
```

Halaman toko memanggil API dari server (ADR-012). Panel admin memanggil API dari peramban pada origin yang sama, supaya cookie `__Host-admin_session` (`Path=/`, tanpa `Domain`, `SameSite=Strict`) ikut terkirim; di produksi, Caddy meneruskan `/api/v1/*` ke API dan sisanya ke Next.js (SPEC-040, catatan di indeks), di pengembangan `rewrites` Next.js melakukan hal yang sama (R4.6).

## Components and Interfaces

### C1. Token desain dan tema (`styles/globals.css`, `lib/theme`) — R2

`globals.css` memuat `@theme` dengan seluruh token pada `ui-ux-design.md` 3: warna (`primary`, `primary-foreground`, `bg`, `surface`, `border`, `text`, `text-muted`, `success`, `warning`, `danger`), skala font 12–36 px, jarak 4 px bawaan Tailwind, sudut `--radius-field: 8px`, `--radius-card: 12px`, bayangan `sm` dan `lg`, dan durasi `--duration-fast: 150ms`. Blok `@media (prefers-reduced-motion: reduce)` menyetel durasi ke 0.

```ts
/** Rasio kontras WCAG antara dua warna heksadesimal 6 digit. */
export function contrastRatio(a: string, b: string): number;
/** Putih atau hampir-hitam, mana yang kontrasnya lebih tinggi terhadap `bg`. */
export function readableForeground(bg: string): "#ffffff" | "#0f172a";
/** Gaya inline `--color-primary` dan `--color-primary-foreground`; heks tak sah → bawaan #2563EB. */
export function themeStyle(primaryHex: string): React.CSSProperties;
```

`readableForeground` memilih yang kontrasnya lebih tinggi; untuk setiap warna, salah satu dari putih atau `#0F172A` selalu ≥ 4,5 : 1 pada warna latar yang kontrasnya memadai; bila keduanya < 4,5 (warna tengah yang ekstrem, mis. `#777777` terhadap keduanya), `themeStyle` menggelapkan warna utama secukupnya (langkah 5 % luminans) sampai rasio ≥ 4,5 tercapai, dan hasil itulah yang ditulis (P1). Font dimuat di `layout.tsx` lewat `next/font/google` (diunduh saat build, disajikan dari domain sendiri).

Pemeriksaan "tidak ada hex lepas": skrip `tools/check-no-raw-colors.mjs` (dipanggil `pnpm lint:tokens` dan dari CI) memindai `src/**/*.{ts,tsx}` dan gagal pada pola `#[0-9a-fA-F]{3,8}\b` atau `rgb(`/`hsl(`, kecuali `lib/theme/*` (nilai bawaan dan konstanta kontras) dan berkas uji.

### C2. UI_Kit (`components/ui`) — R3

Satu berkas per komponen, ekspor bernama, semua `className` digabung lewat `cn()` (`clsx`). Varian dengan `class-variance-authority`? Tidak dipakai; varian ditulis sebagai objek peta kelas sederhana agar tanpa dependensi tambahan.

| Komponen | Dasar | Antarmuka utama |
|----------|-------|-----------------|
| `Button` | `button` | `variant: "primary" \| "secondary" \| "outline" \| "ghost" \| "danger"`, `loading?`, `size`; saat `loading` `aria-busy`, `disabled` ringan, klik diabaikan |
| `Field`, `Input`, `Textarea` | `@base-ui/react` Field | `label`, `description?`, `error?`; `aria-describedby` dan `aria-invalid` otomatis |
| `Select` | Base UI Select | `options`, `value`, `onValueChange`, pencarian bila > 10 opsi (Combobox) disiapkan sebagai ekstensi |
| `Checkbox`, `Switch` | Base UI | label wajib |
| `Dialog`, `AlertDialog` | Base UI | fokus terkunci, Esc menutup (kecuali AlertDialog), mengembalikan fokus |
| `Drawer` | Base UI Dialog | `side: "left" \| "right" \| "bottom"` |
| `Menu` | Base UI Menu | item, pemisah, tautan |
| `Tooltip` | Base UI | hanya untuk informasi tambahan |
| `Tabs` | Base UI Tabs | |
| `Toast` | Base UI Toast | `useToast().show({ message, action? })`, penyedia di layout |
| `Badge` | — | `tone: "neutral" \| "success" \| "warning" \| "danger"`, ikon + teks |
| `Skeleton`, `Spinner` | — | `Skeleton` menerima `className` ukuran; animasi dimatikan saat `reduced-motion` |
| `EmptyState`, `ErrorState` | — | judul, penjelasan, aksi; `ErrorState` menerima `Api_Problem` dan `onRetry` |

Ukuran minimal kontrol: kelas `min-h-11 min-w-11` (44 px) untuk target sentuh; pada `pointer: fine` boleh lebih rapat (36 px) kecuali pada Shell. Ikon: `import { Menu as MenuIcon } from "lucide-react"` per ikon; ESLint melarang `import * from "lucide-react"` dan impor ikon tanpa nama (`no-restricted-imports`).

Tombol utama di ponsel berada di bilah aksi lengket: disediakan sebagai komponen `StickyActionBar` (posisi `sticky bottom-0`, area aman `env(safe-area-inset-bottom)`), dipakai spec berikutnya.

### C3. API_Client — R4

Alat dan struktur (lihat Keputusan terbuka 1):

- `pnpm generate:api` menjalankan `openapi-typescript ../backend/openapi.json -o src/lib/api/schema.d.ts` (keluaran dipin versinya, urutan stabil).
- `lib/api/client.ts`: memakai `openapi-fetch` (`createClient<paths>`) dengan `baseUrl: "/api/v1"`, middleware yang menambah `X-CSRF-Token`, dan `credentials: "same-origin"`.

```ts
export type Api_Problem = {
  status: number;                 // 0 untuk kegagalan jaringan
  code: string;                   // mis. AUTH_INVALID_CREDENTIALS; NETWORK_ERROR; UNKNOWN
  message: string;                // bahasa Indonesia, siap ditampilkan
  fields: ReadonlyArray<{ field: string; code: string }>;
  retryAfterSeconds?: number;
};
export type Result<T> = { data: T; problem?: undefined } | { data?: undefined; problem: Api_Problem };

export function toProblem(status: number, body: unknown, headers: Headers | undefined): Api_Problem;   // total
export async function call<T>(run: () => Promise<{ data?: T; error?: unknown; response: Response }>): Promise<Result<T>>;
export function setCsrfToken(token: string | null): void;      // hanya dipakai AdminSessionProvider
```

`toProblem`: bila badan berbentuk `{ code: string, message: string }` dipakai apa adanya (termasuk `details.fields`); bila tidak, pesan umum per kelas status dari `messages.errors` (400, 401, 403, 404, 409, 422, 429, 5xx) dan kode `UNKNOWN`. `Retry-After` diurai sebagai bilangan bulat detik (nilai ≤ 0, bukan bilangan, atau > 86.400 diabaikan; format tanggal HTTP tidak dipakai karena API selalu mengirim detik).

`lib/api/server.ts` (hanya impor dari Server Component, ditandai `import "server-only"`):

```ts
export async function apiGet<T>(path: string, opts?: { revalidate?: number | false; tags?: string[]; requestId?: string }): Promise<Result<T>>;
```

dengan `AbortSignal.timeout(3000)` dan `API_INTERNAL_URL` dari `lib/env.ts`.

ESLint: `no-restricted-globals` untuk `fetch` dan `no-restricted-imports` untuk `node-fetch`, diizinkan hanya di `src/lib/api/**` lewat `overrides`.

### C4. Konfigurasi (`lib/env.ts`) — R1.3, R1.4

```ts
import "server-only";
export type ServerEnv = { apiInternalUrl: URL; publicOrigin: URL };
export function parseServerEnv(source: Record<string, string | undefined>): ServerEnv;   // murni; melempar ConfigError tanpa nilai
export const env: ServerEnv;   // dipanggil sekali di instrumentation.ts (fail-fast saat start)
```

`API_INTERNAL_URL` harus `http:` dengan host `127.0.0.1`, `::1`, atau `localhost`, kecuali `API_ALLOW_PUBLIC_URL=1` (cermin aturan `API_ALLOW_PUBLIC_BIND` di backend). `PUBLIC_ORIGIN` harus `https:` di produksi (mengikuti API) dan boleh `http://localhost:3000` di pengembangan. Kesalahan menyebut nama variabel dan alasan, tidak nilainya.

### C5. Model error dan status (`components/ui`, `lib/api/problem.ts`) — R5

- **Formulir**: hook `useApiForm` mengelola `values`, `submitting`, `problem`, `fieldErrors`. `mapFieldErrors(problem, knownFields)` memisahkan `details.fields` menjadi kesalahan kolom dan pesan tingkat formulir (P6). Kode kesalahan kolom diterjemahkan ke kalimat lewat `messages.fieldErrors[code]` (bawaan: "Isian tidak valid").
- **Hitung mundur 429**: `useCountdown(seconds)` berbasis `setInterval` 1 detik dengan pembersihan; tombol kirim dinonaktifkan sampai 0 dan teks "Coba lagi dalam N detik" dikumumkan (`aria-live="polite"` pada awal dan setiap 10 detik, bukan tiap detik).
- **Pengalihan sesi**: `useSessionGuard()` di `AdminSessionProvider` mengamati `Api_Problem` 401 dan `PASSWORD_CHANGE_REQUIRED` dari pembungkus (lewat satu pelanggan `onProblem` global) lalu memanggil `router.replace` dengan Safe_Next.
- **Batas error**: `error.tsx` per segmen menampilkan `ErrorState` ("Terjadi kendala. Coba lagi") dengan tombol `reset()`, tanpa `error.message` mentah; `global-error.tsx` untuk kegagalan di layout akar.

### C6. `proxy.ts` dan keamanan (`lib/security`) — R6

```ts
export type AccessDecision = { kind: "next" } | { kind: "redirect"; to: string };
export function decideAdminAccess(pathname: string, search: string, hasSessionCookie: boolean): AccessDecision;   // murni
export function safeNext(input: string | null | undefined): string;                                                 // murni
export function buildCsp(nonce: string, opts: { dev: boolean }): string;                                           // murni
export function newNonce(): string;                                                                                 // 128 bit acak, base64
```

`proxy.ts`:

```ts
export function proxy(request: NextRequest) {
  if (!request.nextUrl.pathname.startsWith("/admin")) return NextResponse.next();
  const decision = decideAdminAccess(request.nextUrl.pathname, request.nextUrl.search, request.cookies.has("__Host-admin_session"));
  if (decision.kind === "redirect") return NextResponse.redirect(new URL(decision.to, request.url));
  const nonce = newNonce();
  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  headers.set("Content-Security-Policy", buildCsp(nonce, { dev: process.env.NODE_ENV !== "production" }));
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("Content-Security-Policy", buildCsp(nonce, { dev: ... }));
  return response;
}
export const config = { matcher: ["/admin/:path*"] };
```

`matcher` hanya `/admin/:path*`, sehingga toko, statis, `/api/*`, dan `/internal/*` tidak melewati Proxy (R6.6, R6.7). `buildCsp`: `default-src 'self'; script-src 'self' 'nonce-…' 'strict-dynamic'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'` (`'unsafe-eval'` hanya bila `dev`). `style-src 'unsafe-inline'` dipertahankan karena Next.js dan Base UI menyisipkan gaya inline (risiko rendah; skrip tetap ketat); dikonfirmasi saat implementasi dan dapat diperketat kemudian. `safeNext`: menolak nilai yang bukan string, tidak diawali `/admin` tepat atau `/admin/`, mengandung `//` di posisi awal setelah `/admin` yang membentuk URL protokol-relatif, `\`, karakter kontrol, atau `:` sebelum garis miring pertama; hasil di-normalisasi lewat `new URL(input, "http://x")` dan dipastikan `origin` sama.

Kebijakan keamanan toko (Keputusan terbuka 4): CSP statis dari Caddy; dikerjakan di SPEC-040 dan diuji di SPEC-013.

### C7. Sesi admin klien (`lib/session`) — R7

```ts
export type SessionState =
  | { status: "loading" }
  | { status: "anonymous" }
  | { status: "ready"; principal: PrincipalView; permissions: ReadonlySet<string>; mustChangePassword: boolean };

export function AdminSessionProvider(props: { children: ReactNode }): JSX.Element;
export function useAdminSession(): SessionState & { can(permission: string): boolean; signIn(r: SignedIn): void; signOut(): Promise<void> };
```

- Saat dipasang, `AdminSessionProvider` memanggil `GET /admin/me` satu kali memakai `Promise` bersama (module-level, dibuang saat selesai) sehingga render ganda React StrictMode dan pemasangan ulang tidak menggandakan panggilan (P9). Sukses → `setCsrfToken(csrf_token)` dan `ready`; 401 → `anonymous` lalu pengalihan.
- `signIn` dari `POST /admin/auth/totp` memakai `csrf_token` dari `SignedInResponse`.
- Tidak ada import `localStorage`/`sessionStorage`/`document.cookie` di `lib/session` dan `features/admin-*`; ESLint `no-restricted-globals` + `no-restricted-properties` menegakkannya (P5).
- Karena `GET /admin/me` memutar CSRF_Token (SPEC-006 Keputusan terbuka 5), hanya satu pemanggil yang diizinkan: pemanggilan lain ke `/admin/me` dari fitur harus lewat context (aturan ESLint kustom `no-restricted-syntax` pada string `"/admin/me"` di luar `lib/session`).

### C8. Alur masuk admin (`features/admin-auth`) — R8

```
state: "credentials" → "totp" (totp_enrolled) | "enroll" (belum) → [signIn] → "change-password" (bila wajib) → /admin
```

- `LoginFlow` memegang `mfaToken` di `useState` (tidak di URL, tidak di penyimpanan). `credentials`: `POST /admin/auth/login`. `totp`: kolom `OtpInput` 6 digit (`inputmode="numeric"`, `autocomplete="one-time-code"`, `maxLength` 6, menyaring non-angka, menangani tempel), kirim otomatis saat panjang 6 dan tidak sedang mengirim. `enroll`: `POST /admin/auth/totp/enroll` memberi `secret` dan `otpauth_uri`; `<QrCode value=…>` merender SVG di klien (dimuat malas lewat `next/dynamic`, tidak masuk bundel awal), rahasia teks dikelompokkan 4 karakter dengan tombol salin; kolom kode yang sama untuk konfirmasi.
- Kesalahan: `AUTH_INVALID_CREDENTIALS` → satu pesan seragam; `AUTH_INVALID_CODE` → pesan di kolom kode dan kolom dikosongkan; bila kegagalan menandakan `mfa_token` mati (status 401 setelah lima salah atau kedaluwarsa, dibedakan dari kode salah biasa oleh `code`; bila backend tidak membedakannya, klien menganggap mati setelah 5 kegagalan atau 5 menit sejak langkah 1 menurut jam klien) → kembali ke `credentials` dengan email tetap terisi. 429 → hitung mundur.
- `ChangePasswordForm`: tiga kolom, validasi skema (R11), `POST /admin/me/password`; sukses → toast "Kata sandi diperbarui", `GET /admin/me` tidak dipanggil ulang (state `mustChangePassword` diperbarui dari respons), arahkan ke `/admin`.
- Semua teks dari `messages.auth`. Fokus otomatis ke kolom pertama tiap langkah; judul langkah memakai `h1` dan fokus dipindah ke sana saat langkah berganti agar pembaca layar mengumumkan perubahan.

### C9. Shell admin (`features/admin-shell`) — R9

```ts
export type NavItem = { href: string; label: string; icon: LucideIcon; permission: string; available: boolean };
export const NAV: readonly NavItem[];     // dasbor tersedia; sisanya available:false sampai spec-nya jadi
export function visibleNav(nav: readonly NavItem[], permissions: ReadonlySet<string>): NavItem[];   // murni
```

`visibleNav` menyaring `available && (permission === "authenticated" || permissions.has(permission))`. Tata letak: ponsel memakai header + `Drawer` kiri; `md` memakai sidebar ikon yang dapat dibuka; `lg` ke atas sidebar penuh 240 px; konten maksimal 1280 px di tengah (`ui-ux-design.md` 2). `UserMenu` (Base UI Menu): nama, peran, Ganti kata sandi, Keluar. Saat `mustChangePassword`, `AdminShell` merender hanya halaman ganti kata sandi dan tombol Keluar (R7.6).

### C10. Shell toko — R10

`(store)/layout.tsx` Server Component: header (nama toko dari konstanta `STORE_NAME_PLACEHOLDER` sampai SPEC-033, tautan cari dan keranjang), area isi, dan `MobileBottomBar` (komponen klien kecil karena menandai tab aktif lewat `usePathname`; ikon dan label saja, tanpa data). Beranda adalah halaman statis "Toko sedang disiapkan" yang memakai komponen UI_Kit sehingga tampilan dan tokennya diverifikasi. Tema: `themeStyle(DEFAULT_PRIMARY)` diterapkan pada `<html style>`; SPEC-033 menggantinya dengan nilai dari pengaturan toko.

### C11. Format dan validasi (`lib/format`, `lib/validation`) — R11

```ts
export function formatRupiah(amount: number): string;          // bilangan bulat aman; selain itu throw RangeError (kesalahan pemrogram)
export function parseRupiah(text: string): number | null;      // kebalikan, tolerir "Rp", spasi, titik
export function formatTanggal(iso: string, tz?: string): string;   // "21 Des 2026"
export function formatWaktu(iso: string, tz?: string): string;     // "21 Des 2026, 14.05"

export const passwordSchema: z.ZodString;                       // NFKC, 12–128 titik kode
export const loginSchema, totpSchema, changePasswordSchema;
```

Format memakai `Intl.NumberFormat("id-ID")` dan `Intl.DateTimeFormat("id-ID", { timeZone })`; penyesuaian kecil: `Rp` + spasi biasa, bulan singkat "Des" (Intl `id-ID` menghasilkan "Des"). Panjang kata sandi dihitung `[...text.normalize("NFKC")].length` agar sama dengan titik kode di backend (Rust `chars().count()`).

## Data Models

Tidak ada tabel baru. Tipe klien:

| Tipe | Sumber | Catatan |
|------|--------|---------|
| `paths`, `components` | `schema.d.ts` hasil generate | tidak diedit tangan; diberi header peringatan |
| `Api_Problem`, `Result<T>` | `lib/api/problem.ts` | bentuk pada C3 |
| `SessionState` | `lib/session` | hanya di memori |
| `NavItem` | `features/admin-shell/nav.ts` | konfigurasi menu |

Variabel lingkungan baru (server Next.js): `API_INTERNAL_URL`, `API_ALLOW_PUBLIC_URL`, `PUBLIC_ORIGIN`. Ditambahkan ke README dan dicatat untuk `deploy/` (SPEC-040).

Dependensi baru (versi terbaru dikonfirmasi saat implementasi): `openapi-fetch`, `zod`, `@tanstack/react-query` (hanya admin, Keputusan terbuka 2), `server-only`, `clsx`, pustaka QR kecil (Keputusan terbuka 7); dev: `openapi-typescript`, `fast-check`, `@testing-library/react`, `@testing-library/user-event`, `happy-dom` (atau `jsdom`), `vitest-axe`, `@playwright/test`, `@axe-core/playwright`.

## Correctness Properties

- **P1 — Kontras (R2.3, R2.4):** Untuk setiap string heksadesimal 6 digit, `themeStyle(hex)` menghasilkan `--color-primary` dan `--color-primary-foreground` dengan `contrastRatio ≥ 4,5`; untuk setiap string lain (acak, kosong, 3 digit, Unicode) hasilnya warna bawaan dan tidak melempar.
- **P2 — Format Rupiah (R11.1):** Untuk setiap bilangan bulat aman `n`, `parseRupiah(formatRupiah(n)) = n`; hasil format tidak pernah memuat `NaN`, `undefined`, atau desimal, dan cocok pola `^-?Rp \d{1,3}(\.\d{3})*$` (negatif: `-Rp …`).
- **P3 — `safeNext` (R6.3):** Untuk setiap string `s` (dengan generator yang memasukkan `//evil.com`, `/\\evil`, `https://…`, `javascript:`, `/admin/../x`, karakter kontrol, panjang ekstrem), `safeNext(s)` selalu diawali `/admin`, tidak memuat `//` di awal, `\`, atau skema, dan `new URL(result, origin).origin = origin`; untuk masukan sah (`/admin/orders?x=1`) hasilnya sama dengan masukan.
- **P4 — `toProblem` total (R5.1):** Untuk setiap status 100–599 dan badan sembarang (JSON acak, string, `null`, array, objek tanpa `code`), `toProblem` mengembalikan Api_Problem dengan `message` tidak kosong, `status` sama, dan tidak melempar; bila badan berbentuk `ApiError` valid, `code` dan `message` identik dengan badan.
- **P5 — CSRF dan penyimpanan (R4.3, R7.1):** Untuk setiap metode HTTP dan token, header `X-CSRF-Token` ada tepat ketika metode bukan GET/HEAD dan token terpasang; setelah alur login dan `GET /admin/me` dengan sentinel acak sebagai token, tidak ada pemanggilan `localStorage`, `sessionStorage`, atau penulisan cookie yang memuat sentinel (diamati lewat spy), dan token tidak muncul di URL.
- **P6 — Pemetaan kolom (R5.2):** Untuk setiap daftar `details.fields` dan himpunan kolom formulir, setiap entri muncul tepat satu kali, sebagai kesalahan kolom bila kolomnya dikenal dan sebagai pesan formulir bila tidak; tidak ada entri yang hilang atau ganda.
- **P7 — `Retry-After` (R5.3):** Untuk setiap nilai header (bilangan, negatif, desimal, teks, kosong), hasil parse adalah bilangan bulat 1–86.400 atau `undefined`; hitung mundur mencapai 0 tepat setelah `n` detik pada jam palsu dan tidak pernah negatif.
- **P8 — Keputusan akses (R6.1, R6.2, R6.4):** Untuk setiap `pathname`, `decideAdminAccess` mengembalikan `next` untuk `/admin/login` (dengan atau tanpa cookie) dan untuk jalur apa pun dengan cookie; mengembalikan `redirect` ke `/admin/login?next=<safeNext>` untuk setiap jalur `/admin/…` lain tanpa cookie; tidak pernah mengalihkan jalur di luar `/admin`.
- **P9 — Sesi dan izin (R7.2, R7.3, R9.2):** Untuk setiap himpunan izin dan setiap `NAV`, `visibleNav` ⊆ item yang `available` dan izinnya dimiliki (atau `authenticated`); `can(p)` benar ⇔ `p` ∈ himpunan; memasang `AdminSessionProvider` N kali berturut-turut (termasuk StrictMode) memicu tepat satu `GET /admin/me` selama permintaan pertama belum selesai.
- **P10 — Aturan kata sandi sejajar backend (R11.3):** Untuk setiap string, `passwordSchema` menerima ⇔ panjang titik kode setelah NFKC ∈ [12, 128]; kasus batas 11/12/128/129 dan karakter yang memanjang atau memendek saat NFKC (`ﬁ`, `Ａ`, gabungan) diuji eksplisit; hasil sama untuk fixture bersama yang juga dijalankan di uji backend (`tools/fixtures/password-length.json`).
- **P11 — CSP (R6.5):** Untuk setiap dua nonce berbeda, `buildCsp` berbeda hanya di nonce; hasil tidak pernah memuat `'unsafe-inline'` atau `'unsafe-eval'` pada `script-src` bila `dev = false`, dan selalu memuat `frame-ancestors 'none'`, `object-src 'none'`, `base-uri 'self'`; `newNonce()` menghasilkan nilai unik pada 10.000 panggilan dan ≥ 128 bit.
- **P12 — Tombol memuat (R3.5, R5.6):** Untuk setiap urutan klik berturut-turut pada `Button` berstatus memuat, `onClick` terpanggil paling banyak sekali; formulir dengan permintaan berjalan menolak pengiriman kedua dan mempertahankan nilai isian setelah kesalahan.
- **P13 — Aksesibilitas (R3.2, R3.4, R3.8):** Untuk setiap komponen UI_Kit dan setiap variannya, axe tidak melaporkan pelanggaran; setiap `Field` dengan `error` memiliki `aria-invalid="true"` dan `aria-describedby` yang menunjuk elemen berisi pesan; setiap kontrol dapat difokus dengan Tab dan dioperasikan dengan Enter/Spasi atau panah sesuai pola WAI-ARIA.

## Error Handling

| Situasi | Perilaku | Sumber |
|---------|----------|--------|
| Jaringan putus / batas waktu | `NETWORK_ERROR`, pesan "Tidak dapat terhubung. Periksa koneksi Anda lalu coba lagi", isian dipertahankan | R4.4 |
| 401 pada halaman admin | Kosongkan sesi, alihkan ke login dengan Safe_Next dan "Sesi berakhir" | R5.4, R7.5 |
| 403 `PASSWORD_CHANGE_REQUIRED` | Alihkan ke ganti kata sandi | R5.4 |
| 403 `FORBIDDEN` | `ErrorState` "Anda tidak memiliki akses ke halaman ini" (jarang terjadi karena menu disaring) | R5.5 |
| 403 `CSRF_INVALID` | Ambil ulang `GET /admin/me` satu kali dan ulangi permintaan sekali; bila gagal lagi, ErrorState "Muat ulang halaman" | R7.2 |
| 422 dengan `fields` | Pesan di kolom terkait | R5.2 |
| 429 | Hitung mundur dan tombol nonaktif | R5.3 |
| 5xx | Pesan umum dengan tombol coba lagi | R5.5 |
| Pengecualian render | `error.tsx` per segmen / `global-error.tsx` | R5.8 |
| Konfigurasi server salah | Proses berhenti saat start, pesan tanpa nilai | R1.3 |
| Kode QR gagal dimuat | Rahasia teks tetap tampil; pendaftaran tetap bisa | R8.2 |

Prinsip: gagal tertutup dan tidak membocorkan. Di klien, tidak ada `console.log`; `console.error` hanya untuk kesalahan pemrogram tanpa data pengguna.

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-094 | P1: kontras tema, bawaan untuk heks tak sah, `prefers-reduced-motion` | Unit (PBT) | R2.3, R2.4, R2.6 |
| TC-095 | Batas impor ESLint (fitur lintas fitur, siklus, `fetch` di luar `lib/api`, penyimpanan peramban, `/admin/me`), skrip `lint:tokens` untuk warna lepas, `lucide-react` per ikon | Uji konfigurasi lint | R1.2, R2.5, R3.7, R4.7, R7.1 |
| TC-096 | P13: axe, keyboard, nama aksesibel, target 44 px untuk semua komponen dan varian | Komponen | R3.1–R3.4, R3.6–R3.8 |
| TC-097 | P12: tombol memuat tidak mengirim ganda, formulir mempertahankan isian, Toast dan Dialog fokus | Komponen | R3.5, R5.6 |
| TC-098 | P5: header CSRF, `credentials`, tanpa penyimpanan peramban; regenerasi klien identik (`gate-openapi` diperluas) | Unit + CI | R4.1–R4.3, R7.1 |
| TC-099 | P4, P6: `toProblem` total, pemetaan kolom, jaringan putus | Unit (PBT) | R4.4, R5.1, R5.2 |
| TC-100 | P7: `Retry-After` dan hitung mundur dengan jam palsu | Unit (PBT) | R5.3 |
| TC-101 | P3, P8: `safeNext` dan `decideAdminAccess`; `proxy.ts` dengan `NextRequest` sungguhan | Unit (PBT) | R6.1–R6.4, R6.6 |
| TC-102 | P11: CSP dan nonce | Unit (PBT) | R6.5 |
| TC-103 | P9: sesi, satu panggilan `/admin/me`, 401 → login, keluar meski jaringan gagal, `must_change_password` | Komponen | R7 |
| TC-104 | P9: `visibleNav` dan Shell admin per peran (Pemilik, Admin, Staf) | Unit + komponen | R9.2, R9.3 |
| TC-105 | P2: `formatRupiah`/`parseRupiah`, `formatTanggal` zona Jakarta | Unit (PBT) | R11.1, R11.2 |
| TC-106 | P10: aturan kata sandi, fixture bersama dengan backend | Unit (PBT) + backend | R11.3, R11.4 |
| TC-107 | Alur `LoginFlow`: dua langkah, pendaftaran 2FA, tempel kode, kirim otomatis, pesan seragam, kembali ke langkah 1 | Komponen (API tiruan) | R8.1–R8.4, R8.7, R8.8 |
| TC-108 | E2E login nyata: Pemilik baru → masuk → daftar 2FA → ganti kata sandi → dasbor → keluar; masuk ulang dengan kode TOTP; kode salah; akun terkunci (TC-014, TC-016 dari sisi UI) | E2E (Playwright + API + PostgreSQL) | R8.5, R8.6, R8.9, R12.3 |
| TC-109 | E2E responsif: 6 lebar, tanpa gulir horizontal, axe tiap halaman (login, ganti kata sandi, dasbor, toko, 404), navigasi ponsel/tablet/desktop | E2E | R9.1, R10, R12.4 |
| TC-110 | `parseServerEnv`: nilai salah ditolak tanpa membocorkan nilai; variabel internal tidak ada di bundel klien (pindai `.next/static`) | Unit + CI | R1.3, R1.4 |
| TC-111 | Cakupan `lib` dan `components/ui` ≥ 85 %, build tanpa peringatan, laporan ukuran JS beranda dicatat | CI | R10.2, R12.2, R12.5, R12.6 |

Catatan gerbang CI: `gate-e2e` (sebelumnya dilewati, "diaktifkan SPEC-007") diaktifkan: menjalankan PostgreSQL 18 service, membangun API, menjalankan migrasi, `app-cli create-owner` dengan kata sandi lewat stdin, menjalankan API dan `next start`, lalu Playwright. Uji E2E menghitung kode TOTP dengan implementasi RFC 6238 sendiri di helper uji (bukan dari kode produksi) agar tidak sirkular. `gate-lighthouse-bundle` tetap dilewati sampai SPEC-013.

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **Pustaka klien API.** Usulan: **`openapi-typescript` + `openapi-fetch`**: hanya tipe dan pembungkus `fetch` ±6 KB, tanpa kode runtime hasil generate yang besar, cocok dengan kewajiban "tipe dihasilkan dari OpenAPI" (ADR-013). Alternatif: `orval` atau `@hey-api/openapi-ts` (menghasilkan fungsi per endpoint dan hook, tetapi menambah kode generate yang besar dan ketergantungan alat).
2. **Pustaka data di klien admin.** Usulan: **TanStack Query** untuk panel admin saja (cache, retry, status memuat/kesalahan seragam; ±13 KB gzip, tidak masuk bundel toko). Alternatif: tanpa pustaka (hook `useEffect` sendiri), yang cenderung menggandakan logika memuat/kesalahan di tiap fitur.
3. **Pustaka validasi formulir.** Usulan: **`zod`** di `lib/validation` (skema yang dapat dipakai bersama tipe, pesan kustom dari `messages`). Aturan penting dijaga sejajar backend dengan fixture bersama (P10); backend tetap sumber kebenaran.
4. **Kebijakan CSP.** Usulan: nonce per permintaan lewat `proxy.ts` **hanya untuk `/admin/*`** (selalu dinamis), sedangkan halaman toko tetap statis/ISR agar LCP < 1,2 s (Q-03), dan CSP toko dipasang statis oleh Caddy (SPEC-040) dengan `script-src 'self'` plus hash yang dihasilkan Next.js bila fitur SRI-nya stabil; bila belum, `'unsafe-inline'` hanya untuk skrip bawaan Next pada toko dengan catatan risiko di `06-risiko-keamanan.md`, ditinjau lagi di SPEC-013. Memaksa nonce di seluruh situs akan mematikan cache halaman toko.
5. **Aktifkan `gate-e2e` sekarang.** Usulan: **ya**, sesuai catatan di CI ("diaktifkan SPEC-007"): Playwright + axe pada 6 lebar dengan API dan PostgreSQL sungguhan. Menambah ±4–6 menit CI, tetapi menangkap kerusakan lintas lapisan sejak awal. Alternatif: hanya uji komponen sekarang dan E2E menunggu SPEC-013.
6. **Jalur peramban ke API.** Usulan: **dev lewat `rewrites` Next.js, produksi lewat Caddy** (tanpa hop tambahan lewat Node); `/api/v1/*` diteruskan oleh Caddy ke API dan sisanya ke Next.js (dicatat di baris SPEC-040). Alternatif: `rewrites` juga di produksi (lebih sederhana, tetapi semua panggilan API admin melewati proses Node).
7. **Kode QR 2FA.** Usulan: **pustaka QR kecil tanpa dependensi (mis. `uqr`, ±3 KB), dimuat malas** hanya di layar pendaftaran 2FA. Alternatif: hanya rahasia teks dan tautan `otpauth://` (lebih sedikit dependensi, tetapi pengalaman pendaftaran lebih buruk di desktop).

Asumsi yang dipakai tanpa keputusan baru (tetap terbuka di `../../ui-ux-design.md` 12 dan tidak menghalangi spec ini): warna utama bawaan `#2563EB` (dapat diganti per toko), mode gelap ditunda ke 1.x, dan wireframe visual belum dibuat (tampilan dirakit langsung dalam kode dari token).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
