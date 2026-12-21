---
description: Jalankan gerbang pemeriksaan seperti CI (backend, frontend, atau keduanya)
argument-hint: "[backend|frontend]"
---

Jalankan `tools/check.sh $ARGUMENTS` dari root repo. Bila ada yang gagal, jalankan ulang hanya langkah yang gagal sambil memperbaiki, lalu laporkan hasil akhir dalam bahasa Indonesia. Backend butuh `DATABASE_URL` untuk uji; bila belum diatur, katakan terus terang.
