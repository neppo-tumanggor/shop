import type { MetadataRoute } from "next";

import { getSitemapSlugs } from "@/features/catalog/data";
import { siteOrigin } from "@/lib/site";

export const revalidate = 60;

/** Peta situs: beranda, kategori, dan produk yang tampil (dari `GET /sitemap`). */
export default async function sitemap(): Promise<MetadataRoute.Sitemap> {
  const origin = siteOrigin();
  let slugs;
  try {
    slugs = await getSitemapSlugs();
  } catch {
    // Tanpa API (mis. saat build) peta situs berisi beranda saja; dibuat ulang saat berikutnya.
    slugs = { categories: [], products: [] };
  }
  return [
    { url: `${origin}/` },
    { url: `${origin}/kategori` },
    ...slugs.categories.map((slug) => ({ url: `${origin}/c/${slug}` })),
    ...slugs.products.map((slug) => ({ url: `${origin}/p/${slug}` })),
  ];
}
