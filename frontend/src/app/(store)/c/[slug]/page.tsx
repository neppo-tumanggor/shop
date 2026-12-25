import type { Metadata } from "next";
import Link from "next/link";
import { notFound, redirect } from "next/navigation";
import { connection } from "next/server";

import { Breadcrumb } from "@/features/catalog/breadcrumb";
import { getCategory, listProducts } from "@/features/catalog/data";
import { Listing } from "@/features/catalog/listing";
import { isIndexable, parseListParams, toHref, withFilter } from "@/features/catalog/list-params";
import {
  breadcrumbJsonLd,
  metaDescription,
  serializeJsonLd,
  type Crumb,
} from "@/features/catalog/structured-data";
import { messages } from "@/lib/messages";
import { siteOrigin } from "@/lib/site";

type Props = {
  params: Promise<{ slug: string }>;
  searchParams: Promise<Record<string, string | string[] | undefined>>;
};

export const revalidate = 60;

export async function generateMetadata({ params, searchParams }: Props): Promise<Metadata> {
  const { slug } = await params;
  const category = await getCategory(slug);
  if (!category)
    return { title: messages.store.categories.notFoundTitle, robots: { index: false } };
  const list = parseListParams(await searchParams, "category");
  const name = category.category.name;
  return {
    title: name,
    description: metaDescription(category.category.description, messages.store.description),
    alternates: { canonical: `/c/${slug}` },
    robots: isIndexable(list) ? undefined : { index: false, follow: true },
  };
}

/** Halaman kategori: jejak, subkategori, dan Listing produk kategori beserta subkategorinya. */
export default async function CategoryPage({ params, searchParams }: Props) {
  await connection();
  const { slug } = await params;
  const category = await getCategory(slug);
  if (!category) notFound();
  const list = parseListParams(await searchParams, "category");
  const base = `/c/${slug}`;
  const result = await listProducts({ ...list, category: slug });
  if (result.badCursor) {
    redirect(toHref(base, withFilter(list, {})));
  }
  const crumbs: Crumb[] = [
    { name: messages.store.nav.home, path: "/" },
    ...category.ancestors.map((a) => ({ name: a.name, path: `/c/${a.slug}` })),
    { name: category.category.name, path: base },
  ];
  const m = messages.store.categories;
  return (
    <main id="isi" className="flex flex-col gap-6 py-8">
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{
          __html: serializeJsonLd(breadcrumbJsonLd(crumbs, siteOrigin())),
        }}
      />
      <Breadcrumb crumbs={crumbs} />
      <h1 className="text-3xl font-bold">{category.category.name}</h1>
      {category.category.description ? (
        <p className="max-w-prose whitespace-pre-line text-text-muted">
          {category.category.description}
        </p>
      ) : null}
      {category.children.length > 0 ? (
        <ul aria-label={m.subcategories} className="flex flex-wrap gap-2">
          {category.children.map((child) => (
            <li key={child.slug}>
              <Link
                href={`/c/${child.slug}`}
                className="inline-flex min-h-11 items-center rounded-pill border border-border px-4 text-sm font-medium hover:bg-surface"
              >
                {child.name}
              </Link>
            </li>
          ))}
        </ul>
      ) : null}
      <Listing
        base={base}
        params={list}
        items={result.items}
        nextCursor={result.nextCursor}
        heading={category.category.name}
        emptyTitle={m.emptyListing}
        emptyBody={m.emptyListingBody}
        emptyAction={
          <Link
            href="/kategori"
            className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
          >
            {m.emptyListingAction}
          </Link>
        }
      />
    </main>
  );
}
