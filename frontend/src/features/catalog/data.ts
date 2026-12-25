import "server-only";

import { apiGet } from "@/lib/api/server";
import type { ApiProblem } from "@/lib/api/problem";

import { apiSort, listRevalidate, type ListParams } from "./list-params";
import type {
  CategoryDetail,
  CategoryTree,
  ProductCard,
  ProductDetail,
  SitemapSlugs,
} from "./types";

/** Tag cache tunggal untuk seluruh katalog (SPEC-013 C3). */
export const CATALOG_TAG = "catalog";
/** Masa simpan cache halaman dan data toko, dalam detik. */
export const CATALOG_REVALIDATE = 60;
/** Jumlah produk per halaman Listing (R3.5). */
export const PAGE_SIZE = 24;
/** Jumlah produk terbaru di beranda (R1.1). */
export const HOME_PRODUCTS = 10;

/** Hasil Listing: halaman produk, atau penanda bahwa kursor ditolak API (R3.5). */
export type ListResult =
  { items: ProductCard[]; nextCursor: string | null; badCursor?: undefined } | { badCursor: true };

/**
 * Kegagalan Catalog_API selain 404 dan kursor ditolak. Dilempar (bukan dirender) supaya Next.js
 * tidak menyimpan halaman kesalahan sebagai halaman sah dan tetap menyajikan versi terakhir
 * (R10.5). Pesannya tidak memuat alamat internal.
 */
export class CatalogUnavailableError extends Error {
  constructor(readonly status: number) {
    super(`Catalog_API gagal (status ${String(status)})`);
    this.name = "CatalogUnavailableError";
  }
}

function fail(problem: ApiProblem): never {
  throw new CatalogUnavailableError(problem.status);
}

async function getOrNull<T>(path: string, revalidate: number): Promise<T | null> {
  const result = await apiGet<T>(path, { revalidate, tags: [CATALOG_TAG] });
  if (result.problem) {
    if (result.problem.status === 404) return null;
    return fail(result.problem);
  }
  return result.data;
}

/** Pohon kategori aktif (cache 60 detik). */
export async function getCategoryTree(): Promise<CategoryTree> {
  const tree = await getOrNull<CategoryTree>("/categories", CATALOG_REVALIDATE);
  return tree ?? { items: [] };
}

/** Satu kategori; `null` bila tidak ada atau tidak tampil (404). */
export function getCategory(slug: string): Promise<CategoryDetail | null> {
  return getOrNull<CategoryDetail>(`/categories/${encodeURIComponent(slug)}`, CATALOG_REVALIDATE);
}

/** Satu produk; `null` bila tidak ada atau tidak tampil (404). */
export function getProduct(slug: string): Promise<ProductDetail | null> {
  return getOrNull<ProductDetail>(`/products/${encodeURIComponent(slug)}`, CATALOG_REVALIDATE);
}

function listQuery(p: ListParams, extra: Record<string, string | undefined>, limit: number) {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(extra)) {
    if (value) query.set(key, value);
  }
  query.set("sort", apiSort(p.sort));
  query.set("limit", String(limit));
  if (p.min !== undefined) query.set("price_min", String(p.min));
  if (p.max !== undefined) query.set("price_max", String(p.max));
  if (p.cursor) query.set("cursor", p.cursor);
  return query.toString();
}

async function getList(path: string, query: string, revalidate: number): Promise<ListResult> {
  const result = await apiGet<{ items: ProductCard[]; next_cursor?: string | null }>(
    `${path}?${query}`,
    { revalidate, tags: [CATALOG_TAG] },
  );
  if (result.problem) {
    const badCursor =
      result.problem.status === 422 && result.problem.fields.some((f) => f.field === "cursor");
    if (badCursor) return { badCursor: true };
    return fail(result.problem);
  }
  return { items: result.data.items, nextCursor: result.data.next_cursor ?? null };
}

/** Produk satu kategori (mencakup subkategori aktifnya); halaman pertama tanpa filter harga di-cache. */
export function listProducts(p: ListParams & { category?: string }): Promise<ListResult> {
  const query = listQuery(p, { category: p.category }, PAGE_SIZE);
  return getList("/products", query, listRevalidate(p) === 60 ? CATALOG_REVALIDATE : 0);
}

/** Produk terbaru untuk beranda (cache 60 detik). */
export function listLatest(): Promise<ListResult> {
  return getList("/products", `sort=newest&limit=${String(HOME_PRODUCTS)}`, CATALOG_REVALIDATE);
}

/** Hasil pencarian; tidak pernah di-cache (R10.1). */
export function searchProducts(p: ListParams & { q: string }): Promise<ListResult> {
  return getList("/search", listQuery(p, { q: p.q }, PAGE_SIZE), 0);
}

/** Slug untuk sitemap (cache 60 detik). */
export async function getSitemapSlugs(): Promise<SitemapSlugs> {
  const slugs = await getOrNull<SitemapSlugs>("/sitemap", CATALOG_REVALIDATE);
  return slugs ?? { categories: [], products: [] };
}
