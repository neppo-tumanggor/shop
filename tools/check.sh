#!/usr/bin/env bash
# Pemeriksaan lokal yang sama dengan CI (SPEC-001, Req 9.1).
# Urutan: backend (fmt, clippy, workspace deps, nextest, uji arsitektur, cargo deny),
# lalu frontend (prettier, eslint, tsc, vitest). Berhenti pada kegagalan pertama.
#
# Pemakaian: tools/check.sh [backend|frontend]   (tanpa argumen = keduanya)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
scope="${1:-all}"

step() {
  printf '\n\033[1m▶ %s\033[0m\n' "$*"
}

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Alat '$1' tidak ditemukan. $2" >&2
    exit 127
  fi
}

backend() {
  need cargo "Pasang Rust lewat rustup (toolchain dikunci di backend/rust-toolchain.toml)."
  need cargo-nextest "Pasang dengan: cargo install --locked cargo-nextest"
  need cargo-deny "Pasang dengan: cargo install --locked cargo-deny"
  cd "$root/backend"

  step "backend: cargo fmt --check"
  cargo fmt --all --check
  step "backend: cargo clippy"
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  step "backend: dependensi memakai workspace = true"
  python3 "$root/tools/check_workspace_deps.py" "$root/backend"
  step "backend: cargo nextest"
  cargo nextest run --workspace
  step "backend: uji arsitektur"
  cargo test --test architecture
  step "backend: cargo deny"
  cargo deny --workspace check
}

frontend() {
  need pnpm "Pasang pnpm (versi dikunci di frontend/package.json, field packageManager)."
  cd "$root/frontend"

  step "frontend: pnpm install --frozen-lockfile"
  pnpm install --frozen-lockfile
  step "frontend: prettier --check"
  pnpm exec prettier --check .
  step "frontend: eslint"
  pnpm exec eslint --max-warnings 0 .
  step "frontend: tsc --noEmit"
  pnpm exec tsc --noEmit
  step "frontend: lint:tokens (tanpa warna lepas)"
  pnpm run lint:tokens
  step "frontend: vitest"
  pnpm exec vitest run
}

case "$scope" in
  all) backend; frontend ;;
  backend) backend ;;
  frontend) frontend ;;
  *) echo "Pemakaian: tools/check.sh [backend|frontend]" >&2; exit 2 ;;
esac

printf '\n\033[1;32m✔ Semua pemeriksaan lulus\033[0m\n'
