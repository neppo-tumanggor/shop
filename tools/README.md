# tools/

Skrip pendukung pengembangan dan CI.

| Berkas | Fungsi |
|--------|--------|
| `check.sh` | Menjalankan pemeriksaan yang sama dengan CI di mesin lokal (`tools/check.sh [backend\|frontend]`) |
| `check_workspace_deps.py` | Memastikan dependensi crate memakai `workspace = true` (Req 2.4) |
| `check-commit-msg.sh` | Memeriksa pesan commit Conventional Commits (dipakai hook lefthook) |
| `coverage-gate.sh` | Gerbang cakupan "tidak boleh turun" dengan baseline di `coverage-baseline/` |

Generator data uji, skrip k6, dan Lighthouse CI ditambahkan oleh spec yang memerlukannya.
