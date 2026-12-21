---
name: spec-kiro
description: Pakai saat menulis, meninjau, atau mengimplementasikan spec pola Kiro (requirements, design, tasks) di .docs/docs-dev/specs.
---

# Spec pola Kiro

Format baku: `.docs/docs-dev/specs/specification-index.md` bagian 4. Contoh: `SPEC-006-admin-access/`.

**Menulis:** `requirements.md` (User Story + kriteria EARS) → `design.md` (termasuk Correctness Properties dan Testing Strategy) → `tasks.md` (wave, `- [ ]`, `_Requirements: x.y_`). Pertanyaan yang butuh keputusan masuk "Keputusan terbuka"; bagian itu harus kosong sebelum Disetujui. Status **Disetujui** diberikan Neppo lewat PR tersendiri.

**Mengimplementasikan:** hanya dari spec berstatus Disetujui. Kerjakan `tasks.md` per wave, tulis uji bersama kode, centang `- [x]` saat tugas selesai, perbarui `.docs` bila perilaku berubah. Bila rancangan harus berubah, perbarui spec lebih dulu. PR menyebut SPEC-xxx dan ID kebutuhan; Neppo merge setelah `ci-ok` hijau.
