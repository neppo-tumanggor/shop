import type { components } from "@/lib/api/schema";

/** Kartu produk dari `GET /products` dan `GET /search`. */
export type ProductCard = components["schemas"]["PublicProductCardView"];
/** Detail produk dari `GET /products/{slug}`. */
export type ProductDetail = components["schemas"]["PublicProductView"];
/** Varian aktif untuk toko. */
export type Variant = components["schemas"]["PublicVariantView"];
/** Gambar produk untuk toko. */
export type ProductImage = components["schemas"]["PublicImageView"];
/** Pohon kategori aktif. */
export type CategoryTree = components["schemas"]["PublicCategoryListResponse"];
/** Kategori utama beserta anaknya. */
export type CategoryNode = components["schemas"]["PublicCategoryView"];
/** Halaman satu kategori dengan leluhur dan anak. */
export type CategoryDetail = components["schemas"]["PublicCategoryDetailResponse"];
/** Saran pencarian. */
export type Suggestions = components["schemas"]["SuggestionsResponse"];
/** Slug untuk sitemap. */
export type SitemapSlugs = components["schemas"]["SitemapResponse"];
