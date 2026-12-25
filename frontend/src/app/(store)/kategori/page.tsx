import type { Metadata } from "next";
import Link from "next/link";
import { connection } from "next/server";

import { EmptyState } from "@/components/ui/empty-state";
import { getCategoryTree } from "@/features/catalog/data";
import { messages } from "@/lib/messages";

export const revalidate = 60;

export const metadata: Metadata = {
  title: messages.store.categories.title,
  description: messages.store.categories.description,
  alternates: { canonical: "/kategori" },
};

/** Semua kategori aktif beserta subkategorinya. */
export default async function CategoriesPage() {
  await connection();
  const tree = await getCategoryTree();
  const m = messages.store.categories;
  return (
    <main id="isi" className="flex flex-col gap-6 py-8">
      <h1 className="text-3xl font-bold">{m.title}</h1>
      {tree.items.length === 0 ? (
        <EmptyState title={m.empty} description={m.emptyBody} />
      ) : (
        <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {tree.items.map((category) => (
            <li key={category.slug} className="rounded-card border border-border p-4">
              <Link
                href={`/c/${category.slug}`}
                className="inline-flex min-h-11 items-center text-lg font-semibold underline-offset-2 hover:underline"
              >
                {category.name}
              </Link>
              {category.children.length > 0 ? (
                <ul aria-label={m.subcategories} className="mt-1 flex flex-wrap gap-2">
                  {category.children.map((child) => (
                    <li key={child.slug}>
                      <Link
                        href={`/c/${child.slug}`}
                        className="inline-flex min-h-11 items-center rounded-pill border border-border px-3 text-sm hover:bg-surface"
                      >
                        {child.name}
                      </Link>
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          ))}
        </ul>
      )}
    </main>
  );
}
