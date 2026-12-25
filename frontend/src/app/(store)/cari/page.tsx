import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { connection } from "next/server";

import { EmptyState } from "@/components/ui/empty-state";
import { searchProducts } from "@/features/catalog/data";
import { Listing } from "@/features/catalog/listing";
import { parseListParams, toHref, withFilter } from "@/features/catalog/list-params";
import { SearchBox } from "@/features/catalog/search-box";
import { messages } from "@/lib/messages";

type Props = { searchParams: Promise<Record<string, string | string[] | undefined>> };

export const metadata: Metadata = {
  title: messages.store.search.title,
  robots: { index: false, follow: true },
};

/** Hasil pencarian: tidak diindeks dan tidak di-cache; tanpa kata kunci sah tidak memanggil API. */
export default async function SearchPage({ searchParams }: Props) {
  await connection();
  const list = parseListParams(await searchParams, "search");
  const m = messages.store;
  // Kata kunci kurang dari 2 huruf tidak memanggil API (R6.5); pengguna diberi petunjuk.
  const q = list.q !== undefined && list.q.trim().length >= 2 ? list.q : undefined;
  let body;
  if (q === undefined) {
    body = <EmptyState title={m.search.title} description={m.search.hint} />;
  } else {
    const result = await searchProducts({ ...list, q });
    if (result.badCursor) {
      redirect(toHref("/cari", withFilter(list, {})));
    }
    body = (
      <Listing
        base="/cari"
        params={list}
        items={result.items}
        nextCursor={result.nextCursor}
        heading={m.listing.resultsFor(q)}
        emptyTitle={m.listing.noResults(q)}
        emptyBody={m.listing.noResultsBody}
      />
    );
  }
  return (
    <main id="isi" className="flex flex-col gap-6 py-8">
      <h1 className="text-3xl font-bold">{q ? m.listing.resultsFor(q) : m.search.title}</h1>
      <div className="max-w-xl sm:hidden">
        <SearchBox idPrefix="halaman" initialQuery={q ?? ""} />
      </div>
      {body}
    </main>
  );
}
