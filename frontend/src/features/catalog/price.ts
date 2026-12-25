import { formatRupiah } from "@/lib/format";
import { messages } from "@/lib/messages";

/** Harga atau rentang harga produk: `Rp 50.000` atau `Rp 50.000 – Rp 60.000` (R2.3). */
export function formatPriceRange(min: number, max: number): string {
  return min === max
    ? formatRupiah(min)
    : messages.store.product.priceRange(formatRupiah(min), formatRupiah(max));
}
