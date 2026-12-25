import { ImageOff } from "lucide-react";
import Image from "next/image";
import Link from "next/link";

import { Badge } from "@/components/ui/badge";
import { messages } from "@/lib/messages";

import { formatPriceRange } from "./price";
import type { ProductCard as Card } from "./types";

/** Ukuran gambar menurut kolom grid: 2, 3, 4, dan 5 kolom (R2.5). */
export const CARD_IMAGE_SIZES =
  "(min-width: 1280px) 20vw, (min-width: 1024px) 25vw, (min-width: 640px) 33vw, 50vw";

/**
 * Kartu produk: seluruhnya satu tautan ke `/p/{slug}`; gambar 1:1, nama paling banyak 2 baris,
 * harga, dan tanda "Habis" bila stok kosong (R2.3, R2.4). Tidak memuat data saat tautan didekati
 * (`prefetch={false}`) agar satu daftar tidak merender 24 halaman detail.
 */
export function ProductCard({ product, preload = false }: { product: Card; preload?: boolean }) {
  const image = product.image;
  return (
    <Link
      href={`/p/${product.slug}`}
      prefetch={false}
      className="group flex h-full flex-col gap-2 rounded-card focus-visible:outline-offset-4"
    >
      <div className="relative aspect-square overflow-hidden rounded-card border border-border bg-surface">
        {image ? (
          <Image
            src={image.url}
            alt={image.alt ?? product.name}
            fill
            sizes={CARD_IMAGE_SIZES}
            preload={preload}
            loading={preload ? "eager" : "lazy"}
            className="object-cover"
          />
        ) : (
          <div
            role="img"
            aria-label={messages.store.product.noImage}
            className="flex size-full items-center justify-center text-text-muted"
          >
            <ImageOff aria-hidden="true" className="size-8" />
          </div>
        )}
      </div>
      <h3 className="line-clamp-2 text-sm font-medium group-hover:underline">{product.name}</h3>
      <p className="text-base font-bold">
        {formatPriceRange(product.price_min, product.price_max)}
      </p>
      {product.in_stock ? null : (
        <div>
          <Badge tone="neutral">{messages.store.product.outOfStock}</Badge>
        </div>
      )}
    </Link>
  );
}
