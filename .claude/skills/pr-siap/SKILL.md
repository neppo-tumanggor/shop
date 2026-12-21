---
name: pr-siap
description: Pakai sebelum membuka atau menandai PR siap ditinjau; memastikan gerbang lokal, templat PR, dan dokumen sudah beres.
---

# PR siap tinjau

1. Hook terpasang (`pnpm --dir frontend exec lefthook install`) dan `tools/check.sh` lulus untuk bagian yang diubah.
2. Judul PR Conventional Commits; isi mengikuti `.github/pull_request_template.md` (ringkasan, ID terkait SPEC/FR/TC/ADR, cara menguji, dampak `.docs`, daftar periksa keamanan).
3. Satu tujuan per PR, usahakan ≤ 400 baris. PR keamanan, pembayaran, stok, atau migrasi diberi label `review:line-by-line`.
4. Tugas `tasks.md` yang selesai dicentang; `.docs` dan `specification-index.md` diperbarui bila perlu.
5. Jangan merge sendiri; tunggu `ci-ok` hijau dan persetujuan Neppo.
