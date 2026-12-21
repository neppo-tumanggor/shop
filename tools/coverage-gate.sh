#!/usr/bin/env bash
# Gerbang cakupan bertahap (SPEC-001, design C5): cakupan tidak boleh turun dari baseline.
# Pemakaian: tools/coverage-gate.sh <backend|frontend> <persen-cakupan-baris>
#
# Baseline ada di tools/coverage-baseline/<nama>.txt dan dinaikkan oleh PR yang menambah uji.
# Ambang absolut: frontend 75 % (aktif sejak SPEC-007); backend 90 % diaktifkan SPEC-002.
# Ambang per direktori frontend (lib dan components/ui >= 85 %) dijaga `vitest --coverage` (vitest.config.ts).
set -euo pipefail

name="${1:?nama (backend|frontend) wajib}"
current="${2:?persen cakupan wajib}"
baseline_file="$(dirname "${BASH_SOURCE[0]}")/coverage-baseline/${name}.txt"
baseline="$(tr -d '[:space:]' < "$baseline_file")"

echo "Cakupan ${name}: ${current} % (baseline ${baseline} %)"
if awk -v cur="$current" -v base="$baseline" 'BEGIN { exit !(cur + 0.0001 < base) }'; then
  echo "Cakupan ${name} turun di bawah baseline." >&2
  exit 1
fi

if [ "$name" = "frontend" ] && awk -v cur="$current" 'BEGIN { exit !(cur + 0.0001 < 75) }'; then
  echo "Cakupan frontend di bawah ambang global 75 %." >&2
  exit 1
fi
