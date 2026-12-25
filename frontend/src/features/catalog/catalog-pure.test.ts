import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import {
  defaultSort,
  hasFilter,
  isIndexable,
  listRevalidate,
  parseListParams,
  toHref,
  withFilter,
  apiSort,
  type ListParams,
} from "./list-params";
import { stockLabel } from "./stock-label";
import {
  breadcrumbJsonLd,
  metaDescription,
  productJsonLd,
  serializeJsonLd,
} from "./structured-data";
import type { ProductDetail, Variant } from "./types";
import { initialVariant, selectValue, valueState } from "./variant-selection";

const rawValue = fc.oneof(
  fc.string({ maxLength: 40 }),
  fc.constantFrom(
    "50000",
    "50.000",
    "1.000.000",
    "-5",
    "abc",
    "",
    "1e3",
    "0",
    "99999999999999999999",
  ),
  fc.array(fc.string({ maxLength: 10 }), { maxLength: 3 }),
  fc.constant(undefined),
);
const rawParams = fc.record(
  { q: rawValue, urut: rawValue, min: rawValue, max: rawValue, lanjut: rawValue, x: rawValue },
  { requiredKeys: [] },
);

describe("parseListParams (TC-169, P5)", () => {
  it("never_throws_and_keeps_min_not_above_max", async () => {
    await fc.assert(
      fc.property(rawParams, fc.constantFrom("category", "search"), (raw, mode) => {
        const p = parseListParams(raw, mode);
        if (p.min !== undefined && p.max !== undefined) expect(p.min).toBeLessThanOrEqual(p.max);
        if (p.min !== undefined) expect(Number.isSafeInteger(p.min) && p.min >= 0).toBe(true);
        expect((p.q !== undefined) === (mode === "search")).toBe(true);
      }),
    );
  });

  it("round_trips_through_the_address", async () => {
    await fc.assert(
      fc.property(rawParams, fc.constantFrom("category", "search"), (raw, mode) => {
        const p = parseListParams(raw, mode);
        const href = toHref("/x", p);
        const back = parseListParams(
          Object.fromEntries(new URL(href, "https://t.test").searchParams),
          mode,
        );
        expect(back).toEqual(p);
      }),
    );
  });

  it("with_filter_never_keeps_the_cursor_and_keeps_order", async () => {
    await fc.assert(
      fc.property(
        rawParams,
        fc.option(fc.nat(2_000_000), { nil: undefined }),
        fc.option(fc.nat(2_000_000), { nil: undefined }),
        (raw, min, max) => {
          const p = withFilter(parseListParams({ ...raw, lanjut: "abc" }, "category"), {
            min,
            max,
          });
          expect(p.cursor).toBeUndefined();
          if (p.min !== undefined && p.max !== undefined) expect(p.min).toBeLessThanOrEqual(p.max);
        },
      ),
    );
  });

  it("ignores_bad_values_and_accepts_dotted_prices", () => {
    const p = parseListParams(
      { urut: "acak", min: "50.000", max: "abc", lanjut: ["k1", "k2"] },
      "category",
    );
    expect(p).toEqual({ sort: "terbaru", min: 50000, cursor: "k1" });
    expect(parseListParams({ urut: "relevansi" }, "category").sort).toBe("terbaru");
    expect(parseListParams({ q: "  kaos   polos " }, "search")).toEqual({
      q: "kaos polos",
      sort: "relevansi",
    });
    expect(parseListParams({ min: "9", max: "3" }, "category")).toEqual({
      sort: "terbaru",
      min: 3,
      max: 9,
    });
    expect(parseListParams({ min: "1.50" }, "category").min).toBeUndefined();
  });

  it("omits_defaults_from_the_address", () => {
    expect(toHref("/c/kaos", { sort: "terbaru" })).toBe("/c/kaos");
    expect(toHref("/c/kaos", { sort: "termurah", min: 1000, cursor: "abc" })).toBe(
      "/c/kaos?urut=termurah&min=1000&lanjut=abc",
    );
    expect(toHref("/cari", { q: "kaos", sort: "relevansi" })).toBe("/cari?q=kaos");
    expect(defaultSort({})).toBe("terbaru");
    expect(apiSort("termurah")).toBe("price_asc");
    expect(apiSort("termahal")).toBe("price_desc");
    expect(apiSort("terbaru")).toBe("newest");
    expect(apiSort("relevansi")).toBe("relevance");
  });

  it("flags_indexable_pages_and_filters", () => {
    expect(isIndexable({ sort: "terbaru" })).toBe(true);
    expect(isIndexable({ sort: "termurah" })).toBe(false);
    expect(isIndexable({ sort: "terbaru", cursor: "a" })).toBe(false);
    expect(isIndexable({ q: "x", sort: "relevansi" })).toBe(false);
    expect(hasFilter({ sort: "terbaru", min: 1 })).toBe(true);
    expect(hasFilter({ sort: "terbaru" })).toBe(false);
  });
});

describe("listRevalidate (TC-169, P8)", () => {
  it("is_60_exactly_when_no_search_price_filter_or_cursor", async () => {
    await fc.assert(
      fc.property(rawParams, fc.constantFrom("category", "search"), (raw, mode) => {
        const p: ListParams = parseListParams(raw, mode);
        const plain =
          p.q === undefined && p.min === undefined && p.max === undefined && p.cursor === undefined;
        expect(listRevalidate(p)).toBe(plain ? 60 : 0);
      }),
    );
  });
});

const variant = (id: string, opts: Record<string, string>, available: number): Variant => ({
  id,
  label: Object.values(opts).join(" / "),
  options: Object.entries(opts).map(([name, value]) => ({ name, value })),
  price: 10_000,
  available,
});

const variantsArb = fc
  .tuple(
    fc.uniqueArray(fc.constantFrom("S", "M", "L", "XL"), { minLength: 1, maxLength: 3 }),
    fc.uniqueArray(fc.constantFrom("Merah", "Biru", "Hijau"), { minLength: 1, maxLength: 3 }),
    fc.array(fc.nat(8), { minLength: 9, maxLength: 9 }),
    fc.array(fc.boolean(), { minLength: 9, maxLength: 9 }),
  )
  .map(([sizes, colors, stock, keep]) => {
    const all: Variant[] = [];
    let i = 0;
    for (const s of sizes) {
      for (const c of colors) {
        if (keep[i % 9] || all.length === 0) {
          all.push(variant(`v${String(i)}`, { Ukuran: s, Warna: c }, stock[i % 9] ?? 0));
        }
        i += 1;
      }
    }
    return all;
  });

describe("variant selection (TC-170, P6)", () => {
  it("initial_variant_is_first_in_stock_or_first", async () => {
    await fc.assert(
      fc.property(variantsArb, (variants) => {
        const chosen = initialVariant(variants);
        const firstStock = variants.find((v) => v.available > 0);
        expect(chosen).toBe(firstStock ?? variants[0]);
      }),
    );
    expect(() => initialVariant([])).toThrow(RangeError);
  });

  it("select_value_returns_a_variant_holding_the_value_and_the_exact_combo_when_present", async () => {
    await fc.assert(
      fc.property(
        variantsArb,
        fc.nat(100),
        fc.constantFrom("Ukuran", "Warna"),
        (variants, n, option) => {
          const current = variants[n % variants.length] as Variant;
          const target = variants[(n * 7 + 1) % variants.length] as Variant;
          const value = target.options.find((o) => o.name === option)?.value ?? "";
          const next = selectValue(variants, current, option, value);
          expect(variants).toContain(next);
          expect(next.options.find((o) => o.name === option)?.value).toBe(value);
          const other = option === "Ukuran" ? "Warna" : "Ukuran";
          const keep = current.options.find((o) => o.name === other)?.value;
          const exact = variants.find(
            (v) =>
              v.options.find((o) => o.name === option)?.value === value &&
              v.options.find((o) => o.name === other)?.value === keep,
          );
          if (exact) expect(next).toBe(exact);
          expect(valueState(variants, current, option, value) === "tidak-ada").toBe(!exact);
        },
      ),
    );
  });

  it("prefers_in_stock_among_equally_close_variants_and_ignores_unknown_values", () => {
    const vs = [
      variant("a", { Ukuran: "S", Warna: "Merah" }, 3),
      variant("b", { Ukuran: "M", Warna: "Biru" }, 0),
      variant("c", { Ukuran: "M", Warna: "Hijau" }, 4),
    ];
    const current = vs[0] as Variant;
    expect(selectValue(vs, current, "Ukuran", "M").id).toBe("c");
    expect(selectValue(vs, current, "Ukuran", "XXL")).toBe(current);
    expect(valueState(vs, current, "Ukuran", "M")).toBe("tidak-ada");
    expect(valueState(vs, vs[1] as Variant, "Warna", "Biru")).toBe("habis");
    expect(valueState(vs, current, "Ukuran", "S")).toBe("ada");
  });

  it("labels_stock_with_text", () => {
    expect(stockLabel(0)).toEqual({ text: "Habis", tone: "danger" });
    expect(stockLabel(1).text).toBe("Sisa 1");
    expect(stockLabel(5).tone).toBe("warning");
    expect(stockLabel(6)).toEqual({ text: "Stok: 6", tone: "neutral" });
  });
});

const product = (over: Partial<ProductDetail> = {}): ProductDetail => ({
  id: "p1",
  name: "Kaos",
  slug: "kaos",
  description: "Nyaman",
  price_min: 50_000,
  price_max: 60_000,
  images: [{ url: "/api/v1/media/images/i1", alt: null, width: 10, height: 10 }],
  options: [],
  variants: [variant("a", { Ukuran: "M" }, 2)],
  category: { name: "Pakaian", slug: "pakaian" },
  ancestors: [],
  ...over,
});

describe("structured data (TC-171, P7)", () => {
  it("serialize_never_contains_angle_brackets_and_round_trips", async () => {
    await fc.assert(
      fc.property(fc.string(), fc.string(), (a, b) => {
        const text = serializeJsonLd({ a, b: [`</script><!--${a}`, b] });
        expect(text).not.toMatch(/[<>&\u2028\u2029]/);
        expect(JSON.parse(text)).toEqual({ a, b: [`</script><!--${a}`, b] });
      }),
    );
  });

  it("builds_offer_or_aggregate_offer_with_availability", () => {
    const origin = "https://toko.test";
    const range = productJsonLd(product(), origin) as {
      offers: Record<string, unknown>;
      image: string[];
    };
    expect(range.offers["@type"]).toBe("AggregateOffer");
    expect(range.offers.lowPrice).toBe(50_000);
    expect(range.offers.availability).toBe("https://schema.org/InStock");
    expect(range.image).toEqual(["https://toko.test/api/v1/media/images/i1"]);
    const single = productJsonLd(
      product({
        price_max: 50_000,
        variants: [variant("a", { Ukuran: "M" }, 0)],
        images: [],
        description: null,
      }),
      origin,
    ) as { offers: Record<string, unknown>; description?: string; image?: unknown };
    expect(single.offers["@type"]).toBe("Offer");
    expect(single.offers.price).toBe(50_000);
    expect(single.offers.availability).toBe("https://schema.org/OutOfStock");
    expect(single.description).toBeUndefined();
    expect(single.image).toBeUndefined();
  });

  it("builds_breadcrumbs_and_meta_descriptions", () => {
    const list = breadcrumbJsonLd(
      [
        { name: "Beranda", path: "/" },
        { name: "Kaos", path: "/c/kaos" },
      ],
      "https://toko.test",
    ) as {
      itemListElement: { position: number; item: string }[];
    };
    expect(list.itemListElement.map((i) => i.position)).toEqual([1, 2]);
    expect(list.itemListElement[1]?.item).toBe("https://toko.test/c/kaos");
    expect(metaDescription(null, "cadangan")).toBe("cadangan");
    expect(metaDescription("  a \n b ", "x")).toBe("a b");
    expect(metaDescription("x".repeat(300), "y")).toHaveLength(160);
  });
});
