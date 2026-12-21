# CLAUDE.md — frontend (Next.js 16)

Aturan umum ada di `../CLAUDE.md`; standar lengkap di `../.docs/docs-dev/engineering-standards.md` bagian 3. Desain visual: `../.docs/docs-dev/ui-ux-design.md`; struktur: `module-map.md` bagian 3.

## Wajib

- TypeScript `strict`; tanpa `any` (kecuali beralasan), `@ts-ignore`, atau `console.log` di kode produksi. ESLint 0 peringatan; Prettier `printWidth: 100`.
- Halaman di `app/` tipis, logika di `features/`, UI bersama di `components/ui` (Base UI + Tailwind). Fitur tidak saling impor. Server Component sebagai bawaan; `"use client"` hanya bila interaktif. Pengalihan sebelum routing di `proxy.ts`, bukan `middleware.ts`.
- Panggilan API hanya lewat klien bertipe di `lib/api` (generate dari OpenAPI), tanpa `fetch` manual. Tanpa rahasia server di kode klien.
- Warna, jarak, tipografi hanya dari token desain; elemen interaktif bisa dipakai dengan keyboard dan punya nama aksesibel. Teks UI berbahasa Indonesia dari berkas pesan terpusat.
- Paket dengan pnpm (versi dikunci di `packageManager`), Node 26; `pnpm-lock.yaml` di-commit.

## Perintah (dari folder ini)

`pnpm install --frozen-lockfile` · `pnpm dev` · `pnpm build` · `pnpm format:check` · `pnpm lint` · `pnpm typecheck` · `pnpm test` · `pnpm test:coverage`.
