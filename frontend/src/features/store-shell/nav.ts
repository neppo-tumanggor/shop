import { Grid2x2, House, Search, ShoppingCart, User, type LucideIcon } from "lucide-react";

import { messages } from "@/lib/messages";

/** Satu tujuan navigasi toko. `available: false` menyembunyikannya sampai halamannya ada (R1.5). */
export type StoreNavItem = {
  href: string;
  label: string;
  Icon: LucideIcon;
  available: boolean;
};

/**
 * Daftar tunggal navigasi toko (header dan bilah bawah). Keranjang dan Akun disembunyikan sampai
 * SPEC-020 dan SPEC-030 membalik `available`.
 */
export const STORE_NAV: readonly StoreNavItem[] = [
  { href: "/", label: messages.store.nav.home, Icon: House, available: true },
  { href: "/kategori", label: messages.store.nav.categories, Icon: Grid2x2, available: true },
  { href: "/cari", label: messages.store.nav.search, Icon: Search, available: true },
  { href: "/keranjang", label: messages.store.nav.cart, Icon: ShoppingCart, available: false },
  { href: "/akun", label: messages.store.nav.account, Icon: User, available: false },
];

/** Hanya tujuan yang halamannya sudah ada. */
export function availableNav(items: readonly StoreNavItem[] = STORE_NAV): StoreNavItem[] {
  return items.filter((item) => item.available);
}
