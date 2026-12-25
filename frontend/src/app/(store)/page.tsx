import type { Metadata } from "next";
import Link from "next/link";
import { connection } from "next/server";

import { ProductGrid } from "@/features/catalog/product-grid";
import { getCategoryTree, listLatest } from "@/features/catalog/data";
import { EmptyState } from "@/components/ui/empty-state";
import { messages } from "@/lib/messages";

export const revalidate = 60;

export const metadata: Metadata = {
  title: { absolute: messages.store.name },
  description: messages.store.description,
  alternates: { canonical: "/" },
};

/**
 * Beranda: nama toko, kategori utama, dan hingga 10 produk terbaru. Dirender sesuai permintaan
 * lalu di-cache 60 detik; kegagalan API dilempar ke `error.tsx` sehingga tidak ikut tersimpan.
 */
export default async function HomePage() {
  await connection();
  const [tree, latest] = await Promise.all([getCategoryTree(), listLatest()]);
  const m = messages.store;
  const items = latest.badCursor ? [] : latest.items;
  const empty = items.length === 0 && tree.items.length === 0;
  return (
    <main id="isi" className="flex flex-col gap-10 py-8">
      <h1 className="text-3xl font-bold">{m.name}</h1>
      {empty ? (
        <EmptyState title={m.placeholderHeading} description={m.placeholderBody} />
      ) : (
        <>
          {tree.items.length > 0 ? (
            <section aria-labelledby="beranda-kategori" className="flex flex-col gap-3">
              <h2 id="beranda-kategori" className="text-xl font-semibold">
                {m.home.categoriesHeading}
              </h2>
              <ul className="flex flex-wrap gap-2">
                {tree.items.map((category) => (
                  <li key={category.slug}>
                    <Link
                      href={`/c/${category.slug}`}
                      className="inline-flex min-h-11 items-center rounded-pill border border-border px-4 text-sm font-medium hover:bg-surface"
                    >
                      {category.name}
                    </Link>
                  </li>
                ))}
              </ul>
            </section>
          ) : null}
          {items.length > 0 ? (
            <section aria-labelledby="beranda-terbaru" className="flex flex-col gap-3">
              <h2 id="beranda-terbaru" className="text-xl font-semibold">
                {m.home.latestHeading}
              </h2>
              <ProductGrid products={items} label={m.home.latestHeading} />
            </section>
          ) : null}
        </>
      )}
    </main>
  );
}
