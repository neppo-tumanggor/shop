import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { Breadcrumb } from "@/features/catalog/breadcrumb";
import { getProduct } from "@/features/catalog/data";
import { ProductView } from "@/features/catalog/product-view";
import {
  breadcrumbJsonLd,
  metaDescription,
  productJsonLd,
  serializeJsonLd,
  type Crumb,
} from "@/features/catalog/structured-data";
import { messages } from "@/lib/messages";
import { siteOrigin } from "@/lib/site";

type Props = { params: Promise<{ slug: string }> };

/** ISR: dibuat saat pertama diminta lalu disegarkan tiap 60 detik atau lewat tag `catalog`. */
export const revalidate = 60;
export const dynamicParams = true;

export function generateStaticParams(): { slug: string }[] {
  return [];
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  const product = await getProduct(slug);
  if (!product) return { title: messages.store.product.notFoundTitle, robots: { index: false } };
  const description = metaDescription(product.description, messages.store.description);
  const image = product.images[0]?.url;
  return {
    title: product.name,
    description,
    alternates: { canonical: `/p/${slug}` },
    openGraph: {
      type: "website",
      title: product.name,
      description,
      url: `/p/${slug}`,
      ...(image ? { images: [{ url: image }] } : {}),
    },
  };
}

/** Detail produk: galeri, harga, varian, stok, deskripsi, dan data terstruktur. */
export default async function ProductPage({ params }: Props) {
  const { slug } = await params;
  const product = await getProduct(slug);
  if (!product) notFound();
  const origin = siteOrigin();
  const crumbs: Crumb[] = [
    { name: messages.store.nav.home, path: "/" },
    ...product.ancestors.map((a) => ({ name: a.name, path: `/c/${a.slug}` })),
    { name: product.category.name, path: `/c/${product.category.slug}` },
    { name: product.name, path: `/p/${slug}` },
  ];
  return (
    <main id="isi" className="flex flex-col gap-6 py-8">
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{ __html: serializeJsonLd(productJsonLd(product, origin)) }}
      />
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{ __html: serializeJsonLd(breadcrumbJsonLd(crumbs, origin)) }}
      />
      <Breadcrumb crumbs={crumbs} />
      <ProductView product={product} />
    </main>
  );
}
