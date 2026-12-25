"use client";

import type { ReactNode } from "react";

import { Badge } from "@/components/ui/badge";
import { formatRupiah } from "@/lib/format";
import { messages } from "@/lib/messages";
import { SelectedVariantProvider, useSelectedVariant } from "@/lib/store/selected-variant";

import { Gallery } from "./gallery";
import { formatPriceRange } from "./price";
import { stockLabel } from "./stock-label";
import type { ProductDetail } from "./types";
import { VariantPicker } from "./variant-picker";
import { initialVariant } from "./variant-selection";

function Summary({ product }: { product: ProductDetail }) {
  const { variant } = useSelectedVariant();
  const stock = stockLabel(variant.available);
  return (
    <div aria-live="polite" className="flex flex-col gap-1">
      <p className="text-3xl font-bold">{formatRupiah(variant.price)}</p>
      {product.price_min !== product.price_max ? (
        <p className="text-sm text-text-muted">
          {messages.store.product.priceFrom}:{" "}
          {formatPriceRange(product.price_min, product.price_max)}
        </p>
      ) : null}
      <div>
        <Badge tone={stock.tone}>{stock.text}</Badge>
      </div>
    </div>
  );
}

function Picker({ product }: { product: ProductDetail }) {
  const { variant, select } = useSelectedVariant();
  const hasChoices = product.variants.length > 1 && product.options.length > 0;
  if (!hasChoices) return null;
  return (
    <VariantPicker
      options={product.options}
      variants={product.variants}
      current={variant}
      onSelect={select}
    />
  );
}

function StickyBar({ actions }: { actions?: ReactNode }) {
  const { variant } = useSelectedVariant();
  const stock = stockLabel(variant.available);
  return (
    <div
      role="group"
      aria-label={messages.store.product.stickyLabel}
      className="fixed inset-x-0 bottom-[calc(3.5rem+env(safe-area-inset-bottom))] z-20 flex items-center justify-between gap-3 border-t border-border bg-bg px-4 py-2 sm:bottom-0 lg:hidden"
    >
      <div>
        <p className="text-lg font-bold">{formatRupiah(variant.price)}</p>
        <p className="text-sm text-text-muted">{stock.text}</p>
      </div>
      {actions}
    </div>
  );
}

/**
 * Isi halaman detail: galeri di kiri dan informasi di kanan pada layar ≥ 1024 px; di bawahnya
 * harga dan stok varian terpilih tetap terlihat di bilah lengket (R7.5). Harga dan stok awal sudah
 * ada di HTML sebelum JavaScript aktif (R8.6). `actions` adalah tempat tombol beli (SPEC-020):
 * selama kosong, tidak ada yang dirender (R7.6).
 */
export function ProductView({ product, actions }: { product: ProductDetail; actions?: ReactNode }) {
  return (
    <SelectedVariantProvider initial={initialVariant(product.variants)}>
      <div className="grid gap-6 lg:grid-cols-2 lg:gap-10">
        <Gallery images={product.images} name={product.name} />
        <div className="flex flex-col gap-5">
          <h1 className="text-2xl font-bold sm:text-3xl">{product.name}</h1>
          <Summary product={product} />
          <Picker product={product} />
          {actions ? <div className="hidden lg:block">{actions}</div> : null}
          {product.description ? (
            <section aria-labelledby="deskripsi-produk" className="flex flex-col gap-2">
              <h2 id="deskripsi-produk" className="text-lg font-semibold">
                {messages.store.product.description}
              </h2>
              <p className="whitespace-pre-line text-text">{product.description}</p>
            </section>
          ) : null}
        </div>
      </div>
      <div aria-hidden="true" className="h-20 lg:hidden" />
      <StickyBar actions={actions} />
    </SelectedVariantProvider>
  );
}
