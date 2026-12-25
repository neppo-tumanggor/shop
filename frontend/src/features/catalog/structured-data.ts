import type { ProductDetail } from "./types";

/** Satu butir jejak navigasi. */
export type Crumb = { name: string; path: string };

type Json = Record<string, unknown>;

/**
 * Membuat teks JSON yang aman ditaruh di dalam `<script type="application/ld+json">`: `<`, `>`,
 * `&`, U+2028, dan U+2029 diganti escape `\uXXXX` sehingga teks dari admin tidak bisa menutup
 * elemen. Satu-satunya tempat `dangerouslySetInnerHTML` boleh dipakai (R12.2).
 */
export function serializeJsonLd(value: unknown): string {
  return JSON.stringify(value).replace(
    /[<>&\u2028\u2029]/g,
    (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`,
  );
}

function absolute(origin: string, path: string): string {
  return new URL(path, origin).href;
}

/** Data terstruktur schema.org `Product` dengan harga IDR dan ketersediaan (R11.2). */
export function productJsonLd(product: ProductDetail, origin: string): Json {
  const inStock = product.variants.some((v) => v.available > 0);
  const availability = `https://schema.org/${inStock ? "InStock" : "OutOfStock"}`;
  const single = product.price_min === product.price_max;
  const offers: Json = single
    ? {
        "@type": "Offer",
        priceCurrency: "IDR",
        price: product.price_min,
        availability,
        url: absolute(origin, `/p/${product.slug}`),
      }
    : {
        "@type": "AggregateOffer",
        priceCurrency: "IDR",
        lowPrice: product.price_min,
        highPrice: product.price_max,
        offerCount: product.variants.length,
        availability,
      };
  const json: Json = {
    "@context": "https://schema.org",
    "@type": "Product",
    name: product.name,
    url: absolute(origin, `/p/${product.slug}`),
    offers,
  };
  if (product.description) json.description = product.description;
  if (product.images.length > 0) {
    json.image = product.images.map((i) => absolute(origin, i.url));
  }
  return json;
}

/** Data terstruktur schema.org `BreadcrumbList`. */
export function breadcrumbJsonLd(crumbs: readonly Crumb[], origin: string): Json {
  return {
    "@context": "https://schema.org",
    "@type": "BreadcrumbList",
    itemListElement: crumbs.map((c, index) => ({
      "@type": "ListItem",
      position: index + 1,
      name: c.name,
      item: absolute(origin, c.path),
    })),
  };
}

/** Deskripsi meta: 160 karakter pertama deskripsi (R11.1), atau cadangan. */
export function metaDescription(text: string | null | undefined, fallback: string): string {
  const clean = (text ?? "").replace(/\s+/g, " ").trim();
  if (!clean) return fallback;
  return clean.length <= 160 ? clean : `${clean.slice(0, 159).trimEnd()}…`;
}
