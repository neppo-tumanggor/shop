import type { Metadata } from "next";
import type { ReactNode } from "react";

import { SkipLink } from "@/components/skip-link";
import { SearchBox } from "@/features/catalog/search-box";
import { getCategoryTree } from "@/features/catalog/data";
import { MobileBottomBar, StoreHeader, type MenuCategory } from "@/features/store-shell";
import { siteOrigin } from "@/lib/site";

export function generateMetadata(): Metadata {
  return { metadataBase: new URL(siteOrigin()) };
}

/** Kategori untuk menu; bila API gagal, menu kosong agar halaman tetap tampil (R10.5). */
async function menuCategories(): Promise<MenuCategory[]> {
  try {
    const tree = await getCategoryTree();
    return tree.items.map((c) => ({
      name: c.name,
      slug: c.slug,
      children: c.children.map((child) => ({ name: child.name, slug: child.slug })),
    }));
  } catch {
    return [];
  }
}

/** Shell toko (Server Component): header, area isi, dan bilah bawah di ponsel. */
export default async function StoreLayout({ children }: { children: ReactNode }) {
  const categories = await menuCategories();
  return (
    <>
      <SkipLink />
      <StoreHeader categories={categories} search={<SearchBox idPrefix="header" />} />
      <div className="mx-auto min-h-[60vh] max-w-7xl px-4 pb-24 sm:pb-8">{children}</div>
      <MobileBottomBar />
    </>
  );
}
