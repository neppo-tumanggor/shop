#!/usr/bin/env bash
# Memeriksa pesan commit mengikuti Conventional Commits (engineering-standards 7.2).
# Dipanggil oleh hook commit-msg lefthook dengan jalur berkas pesan sebagai argumen.
set -euo pipefail

first_line="$(head -n 1 "$1")"
pattern='^(feat|fix|docs|test|refactor|chore|perf|security|ci|build|style|revert)(\([a-z0-9-]+\))?!?: .+'

# Commit gabungan dan revert buatan git dibiarkan lolos.
case "$first_line" in
  Merge\ *|Revert\ \"*) exit 0 ;;
esac

if ! printf '%s' "$first_line" | grep -Eq "$pattern"; then
  cat >&2 <<MSG
Pesan commit tidak sesuai Conventional Commits:
  $first_line

Contoh: feat(sales): reservasi stok saat checkout
Jenis: feat, fix, docs, test, refactor, chore, perf, security, ci, build, style, revert
MSG
  exit 1
fi
