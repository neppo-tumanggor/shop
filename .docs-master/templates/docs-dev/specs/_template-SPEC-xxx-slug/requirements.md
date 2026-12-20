# Requirements Document — SPEC-xxx <Judul>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

## Introduction
_Tujuan spec, rujukan (FR/US/BR/ADR/Q), dan yang di luar ruang lingkup._

## Glossary
- **<Nama_Sistem>**: _komponen yang menjadi subjek kriteria (mis. THE Order_Service)._

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris; isi dalam bahasa proyek.
>
> | Pola | Bentuk |
> |------|--------|
> | Selalu berlaku | THE <sistem> SHALL <respons> |
> | Dipicu peristiwa | WHEN <pemicu>, THE <sistem> SHALL <respons> |
> | Keadaan | WHILE <keadaan>, THE <sistem> SHALL <respons> |
> | Tidak diinginkan | IF <kondisi>, THEN THE <sistem> SHALL <respons> |
> | Fitur opsional | WHERE <fitur>, THE <sistem> SHALL <respons> |

## Requirements

### Requirement 1 — <nama>

**User Story:** Sebagai <peran>, saya ingin <kemampuan>, agar <manfaat>.

#### Acceptance Criteria
1. WHEN <pemicu>, THE <sistem> SHALL <respons>.
2. IF <kondisi tidak diinginkan>, THEN THE <sistem> SHALL <respons>.
3. THE <sistem> SHALL <respons>.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
