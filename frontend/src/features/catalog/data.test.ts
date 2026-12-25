import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ApiProblem, Result } from "@/lib/api/problem";

const apiGet = vi.fn<(path: string, opts?: unknown) => Promise<Result<unknown>>>();
vi.mock("@/lib/api/server", () => ({
  apiGet: (path: string, opts?: unknown) => apiGet(path, opts),
}));

import {
  CatalogUnavailableError,
  CATALOG_TAG,
  getCategory,
  getCategoryTree,
  getProduct,
  getSitemapSlugs,
  listLatest,
  listProducts,
  searchProducts,
} from "./data";

const problem = (status: number, fields: { field: string; code: string }[] = []): ApiProblem => ({
  status,
  code: "X",
  message: "pesan",
  fields,
});

beforeEach(() => {
  apiGet.mockReset();
});

describe("katalog data (TC-169, TC-175 sisi server)", () => {
  it("maps_404_to_null_and_other_failures_to_a_thrown_error", async () => {
    apiGet.mockResolvedValueOnce({ problem: problem(404) });
    expect(await getProduct("tidak-ada")).toBeNull();
    apiGet.mockResolvedValueOnce({ problem: problem(404) });
    expect(await getCategory("tidak-ada")).toBeNull();
    for (const status of [0, 500, 503]) {
      apiGet.mockResolvedValueOnce({ problem: problem(status) });
      await expect(getProduct("x")).rejects.toBeInstanceOf(CatalogUnavailableError);
    }
  });

  it("tags_every_call_and_uses_a_60_second_cache_only_for_stable_pages", async () => {
    apiGet.mockResolvedValue({ data: { items: [], next_cursor: null } });
    await listProducts({ sort: "terbaru", category: "kaos" });
    await listProducts({ sort: "terbaru", category: "kaos", min: 1000 });
    await listProducts({ sort: "terbaru", category: "kaos", cursor: "abc" });
    await searchProducts({ sort: "relevansi", q: "kaos polos" });
    const calls = apiGet.mock.calls as [string, { revalidate: number; tags: string[] }][];
    expect(calls.map(([, o]) => o.revalidate)).toEqual([60, 0, 0, 0]);
    for (const [, opts] of calls) expect(opts.tags).toEqual([CATALOG_TAG]);
    expect(calls[0]?.[0]).toBe("/products?category=kaos&sort=newest&limit=24");
    expect(calls[1]?.[0]).toContain("price_min=1000");
    expect(calls[2]?.[0]).toContain("cursor=abc");
    expect(calls[3]?.[0]).toBe("/search?q=kaos+polos&sort=relevance&limit=24");
  });

  it("turns_a_rejected_cursor_into_bad_cursor_but_other_422s_into_errors", async () => {
    apiGet.mockResolvedValueOnce({ problem: problem(422, [{ field: "cursor", code: "INVALID" }]) });
    expect(await listProducts({ sort: "terbaru", cursor: "rusak" })).toEqual({ badCursor: true });
    apiGet.mockResolvedValueOnce({ problem: problem(422, [{ field: "q", code: "INVALID" }]) });
    await expect(searchProducts({ sort: "relevansi", q: "a" })).rejects.toBeInstanceOf(
      CatalogUnavailableError,
    );
  });

  it("returns_pages_trees_and_slugs", async () => {
    apiGet.mockResolvedValueOnce({ data: { items: [{ id: "1" }], next_cursor: "n" } });
    expect(await listLatest()).toEqual({ items: [{ id: "1" }], nextCursor: "n" });
    apiGet.mockResolvedValueOnce({ problem: problem(404) });
    expect(await getCategoryTree()).toEqual({ items: [] });
    apiGet.mockResolvedValueOnce({ problem: problem(404) });
    expect(await getSitemapSlugs()).toEqual({ categories: [], products: [] });
    apiGet.mockResolvedValueOnce({ data: { items: [{ id: "c" }] } });
    expect(await getCategoryTree()).toEqual({ items: [{ id: "c" }] });
    expect((apiGet.mock.calls.at(0) as [string])[0]).toBe("/products?sort=newest&limit=10");
  });

  it("never_exposes_the_internal_url_in_the_error_message", () => {
    expect(new CatalogUnavailableError(500).message).not.toMatch(/http|127\.0\.0\.1/);
  });
});
