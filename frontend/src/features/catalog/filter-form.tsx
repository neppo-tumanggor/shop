import Link from "next/link";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

import {
  defaultSort,
  hasFilter,
  toHref,
  withFilter,
  type ListParams,
  type SortParam,
} from "./list-params";

const SORT_LABEL: Record<SortParam, string> = {
  relevansi: messages.store.listing.sortRelevance,
  terbaru: messages.store.listing.sortLatest,
  termurah: messages.store.listing.sortCheapest,
  termahal: messages.store.listing.sortPriciest,
};

/**
 * Urutan (tiga atau empat tautan) dan filter harga (`<form method="get">`): bekerja tanpa
 * JavaScript (R3.3). Dipasang dua kali (sidebar desktop dan bagian lipat di ponsel), karena itu
 * `idPrefix` membuat id kolom unik.
 */
export function FilterForm({
  base,
  params,
  idPrefix,
}: {
  base: string;
  params: ListParams;
  idPrefix: string;
}) {
  const m = messages.store.listing;
  const sorts: SortParam[] =
    params.q === undefined
      ? ["terbaru", "termurah", "termahal"]
      : ["relevansi", "terbaru", "termurah", "termahal"];
  const minId = `${idPrefix}-min`;
  const maxId = `${idPrefix}-max`;
  return (
    <div className="flex flex-col gap-5">
      <nav aria-label={m.sortLabel}>
        <p className="mb-1 text-sm font-semibold">{m.sortLabel}</p>
        <ul className="flex flex-wrap gap-2 lg:flex-col lg:gap-1">
          {sorts.map((sort) => {
            const active = sort === params.sort;
            return (
              <li key={sort}>
                <Link
                  href={toHref(base, withFilter(params, { sort }))}
                  aria-current={active ? "true" : undefined}
                  className={cn(
                    "inline-flex min-h-11 items-center rounded-pill border px-4 text-sm lg:w-full lg:rounded-field",
                    active
                      ? "border-primary bg-primary font-semibold text-primary-foreground"
                      : "border-border hover:bg-surface",
                  )}
                >
                  {SORT_LABEL[sort]}
                </Link>
              </li>
            );
          })}
        </ul>
      </nav>
      <form method="get" action={base} className="flex flex-col gap-3" aria-label={m.priceFilter}>
        {params.q ? <input type="hidden" name="q" value={params.q} /> : null}
        {params.sort === defaultSort(params) ? null : (
          <input type="hidden" name="urut" value={params.sort} />
        )}
        <fieldset className="flex flex-col gap-3">
          <legend className="mb-1 text-sm font-semibold">{m.priceFilter}</legend>
          <div className="flex flex-col gap-1">
            <label htmlFor={minId} className="text-sm">
              {m.minLabel}
            </label>
            <input
              id={minId}
              name="min"
              type="text"
              inputMode="numeric"
              pattern="[0-9.]*"
              autoComplete="off"
              defaultValue={params.min ?? ""}
              className="min-h-11 rounded-field border border-border bg-bg px-3"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={maxId} className="text-sm">
              {m.maxLabel}
            </label>
            <input
              id={maxId}
              name="max"
              type="text"
              inputMode="numeric"
              pattern="[0-9.]*"
              autoComplete="off"
              defaultValue={params.max ?? ""}
              className="min-h-11 rounded-field border border-border bg-bg px-3"
            />
          </div>
        </fieldset>
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
          >
            {m.apply}
          </button>
          {hasFilter(params) ? (
            <Link
              href={toHref(base, withFilter(params, { min: undefined, max: undefined }))}
              className="inline-flex min-h-11 items-center text-sm text-primary underline"
            >
              {m.clearFilter}
            </Link>
          ) : null}
        </div>
      </form>
    </div>
  );
}
