import Link from "next/link";
import type { ReactNode } from "react";

import { EmptyState } from "@/components/ui/empty-state";
import { messages } from "@/lib/messages";

import { FilterForm } from "./filter-form";
import { hasFilter, toHref, withFilter, type ListParams } from "./list-params";
import { ProductGrid } from "./product-grid";
import type { ProductCard } from "./types";

/**
 * Listing: filter (sidebar di desktop, bagian lipat di ponsel), grid, dan navigasi halaman
 * ("Halaman berikutnya", "Ke halaman pertama"). `emptyAction` dipakai bila daftar kosong tanpa
 * filter (R2.6); dengan filter selalu ada tautan **Hapus filter** (R3.7).
 */
export function Listing({
  base,
  params,
  items,
  nextCursor,
  emptyTitle,
  emptyBody,
  emptyAction,
  heading,
}: {
  base: string;
  params: ListParams;
  items: readonly ProductCard[];
  nextCursor: string | null;
  emptyTitle?: string;
  emptyBody?: string;
  emptyAction?: ReactNode;
  heading?: string;
}) {
  const m = messages.store.listing;
  const filtered = hasFilter(params);
  const paged = params.cursor !== undefined;
  return (
    <div className="grid gap-6 lg:grid-cols-[14rem_1fr]">
      <aside aria-label={m.openFilter} className="lg:order-first">
        <details className="rounded-card border border-border lg:hidden">
          <summary className="flex min-h-11 cursor-pointer items-center px-4 font-semibold">
            {m.openFilter}
          </summary>
          <div className="border-t border-border p-4">
            <FilterForm base={base} params={params} idPrefix="filter-m" />
          </div>
        </details>
        <div className="hidden lg:block">
          <FilterForm base={base} params={params} idPrefix="filter-d" />
        </div>
      </aside>
      <section aria-label={heading}>
        {items.length === 0 ? (
          filtered ? (
            <EmptyState
              title={m.emptyTitle}
              description={m.emptyBody}
              action={
                <Link
                  href={toHref(base, withFilter(params, { min: undefined, max: undefined }))}
                  className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
                >
                  {m.clearFilter}
                </Link>
              }
            />
          ) : (
            <EmptyState
              {...(emptyTitle ? { title: emptyTitle } : {})}
              {...(emptyBody ? { description: emptyBody } : {})}
              action={emptyAction}
            />
          )
        ) : (
          <>
            <ProductGrid products={items} {...(heading ? { label: heading } : {})} />
            {nextCursor || paged ? (
              <nav aria-label={m.paging} className="mt-8 flex flex-wrap items-center gap-4">
                {paged ? (
                  <Link
                    href={toHref(base, withFilter(params, {}))}
                    className="inline-flex min-h-11 items-center rounded-field border border-border px-4 hover:bg-surface"
                  >
                    {m.firstPage}
                  </Link>
                ) : null}
                {nextCursor ? (
                  <Link
                    href={toHref(base, { ...params, cursor: nextCursor })}
                    rel="next"
                    className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
                  >
                    {m.nextPage}
                  </Link>
                ) : null}
              </nav>
            ) : null}
          </>
        )}
      </section>
    </div>
  );
}
