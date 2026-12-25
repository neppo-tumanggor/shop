/** Urutan daftar yang dikenal di alamat (`urut`). */
export type SortParam = "relevansi" | "terbaru" | "termurah" | "termahal";

/**
 * Keadaan Listing yang tersimpan di alamat (SPEC-013 R3): `q`, `urut`, `min`, `max`, `lanjut`.
 * `q` hanya ada (mungkin kosong) pada mode pencarian; pada mode kategori selalu `undefined`.
 */
export type ListParams = {
  q?: string;
  sort: SortParam;
  min?: number;
  max?: number;
  cursor?: string;
};

/** Mode halaman: daftar kategori atau hasil pencarian. */
export type ListMode = "category" | "search";

type RawParams = Readonly<Record<string, string | readonly string[] | undefined>>;

const CATEGORY_SORTS: readonly SortParam[] = ["terbaru", "termurah", "termahal"];
const SEARCH_SORTS: readonly SortParam[] = ["relevansi", "terbaru", "termurah", "termahal"];
const CURSOR_MAX = 512;
const QUERY_MAX = 80;

/** Urutan bawaan: relevansi untuk pencarian, terbaru untuk kategori. */
export function defaultSort(p: Pick<ListParams, "q">): SortParam {
  return p.q === undefined ? "terbaru" : "relevansi";
}

function first(raw: RawParams, key: string): string | undefined {
  const value = raw[key];
  const text = Array.isArray(value)
    ? (value as readonly string[])[0]
    : (value as string | undefined);
  return text === undefined ? undefined : text;
}

/** Harga dari alamat: `50000` atau `50.000`; selain itu `undefined`. */
function parsePrice(text: string | undefined): number | undefined {
  if (text === undefined) return undefined;
  const trimmed = text.trim();
  if (!/^(\d{1,3}(\.\d{3})+|\d+)$/.test(trimmed)) return undefined;
  const value = Number(trimmed.replaceAll(".", ""));
  return Number.isSafeInteger(value) ? value : undefined;
}

/** Menukar `min` dan `max` bila terbalik (R3.4). */
function ordered(min: number | undefined, max: number | undefined) {
  if (min !== undefined && max !== undefined && min > max) return { min: max, max: min };
  return { min, max };
}

/**
 * Membaca parameter alamat. Total: tidak pernah melempar; nilai tak sah diabaikan, harga terbalik
 * ditukar (R3.4).
 */
export function parseListParams(raw: RawParams, mode: ListMode): ListParams {
  const allowed = mode === "search" ? SEARCH_SORTS : CATEGORY_SORTS;
  const urut = first(raw, "urut");
  const base: Pick<ListParams, "q"> = {};
  if (mode === "search") {
    const q = (first(raw, "q") ?? "").trim().replace(/\s+/g, " ").slice(0, QUERY_MAX);
    base.q = q;
  }
  const sort = allowed.find((s) => s === urut) ?? defaultSort(base);
  const { min, max } = ordered(parsePrice(first(raw, "min")), parsePrice(first(raw, "max")));
  const cursorRaw = first(raw, "lanjut");
  const cursor = cursorRaw && cursorRaw.length <= CURSOR_MAX ? cursorRaw : undefined;
  const params: ListParams = { sort };
  if (base.q !== undefined) params.q = base.q;
  if (min !== undefined) params.min = min;
  if (max !== undefined) params.max = max;
  if (cursor !== undefined) params.cursor = cursor;
  return params;
}

/** Alamat untuk `base` dan `p`: tanpa nilai bawaan, urutan kunci tetap. */
export function toHref(base: string, p: ListParams): string {
  const query = new URLSearchParams();
  if (p.q) query.set("q", p.q);
  if (p.sort !== defaultSort(p)) query.set("urut", p.sort);
  if (p.min !== undefined) query.set("min", String(p.min));
  if (p.max !== undefined) query.set("max", String(p.max));
  if (p.cursor) query.set("lanjut", p.cursor);
  const text = query.toString();
  return text ? `${base}?${text}` : base;
}

/** Mengubah filter: kursor selalu dibuang (kembali ke halaman pertama, R3.6). */
export function withFilter(
  p: ListParams,
  patch: {
    q?: string | undefined;
    sort?: SortParam;
    min?: number | undefined;
    max?: number | undefined;
  },
): ListParams {
  const merged = { ...p, ...patch } as ListParams;
  delete merged.cursor;
  const { min, max } = ordered(merged.min, merged.max);
  if (min === undefined) delete merged.min;
  else merged.min = min;
  if (max === undefined) delete merged.max;
  else merged.max = max;
  return merged;
}

/** Halaman boleh diindeks mesin pencari hanya bila tanpa pencarian, filter, urutan lain, atau kursor (R11.3). */
export function isIndexable(p: ListParams): boolean {
  return (
    p.q === undefined &&
    p.sort === defaultSort(p) &&
    p.min === undefined &&
    p.max === undefined &&
    p.cursor === undefined
  );
}

/** Detik penyimpanan cache: 60 hanya untuk halaman pertama tanpa pencarian dan filter harga (R10.1). */
export function listRevalidate(p: ListParams): 60 | 0 {
  return p.q === undefined && p.min === undefined && p.max === undefined && p.cursor === undefined
    ? 60
    : 0;
}

/** Nilai `sort` untuk Catalog_API. */
export function apiSort(sort: SortParam): "relevance" | "newest" | "price_asc" | "price_desc" {
  switch (sort) {
    case "relevansi":
      return "relevance";
    case "termurah":
      return "price_asc";
    case "termahal":
      return "price_desc";
    case "terbaru":
      return "newest";
  }
}

/** Apakah ada filter yang bisa dihapus (urutan bukan bagian filter). */
export function hasFilter(p: ListParams): boolean {
  return p.min !== undefined || p.max !== undefined;
}
