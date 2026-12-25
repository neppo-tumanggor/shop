import { messages } from "@/lib/messages";

/** Ambang "sisa sedikit" (R7.4). */
export const LOW_STOCK_MAX = 5;

/** Label stok: selalu teks, nada hanya pelengkap (R7.4). */
export function stockLabel(available: number): {
  text: string;
  tone: "danger" | "warning" | "neutral";
} {
  const m = messages.store.product;
  if (available <= 0) return { text: m.stockOut, tone: "danger" };
  if (available <= LOW_STOCK_MAX) return { text: m.stockLow(available), tone: "warning" };
  return { text: m.stockOk(available), tone: "neutral" };
}
