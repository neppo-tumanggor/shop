import { Search, ShoppingCart } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { SkipLink } from "@/components/skip-link";
import { MobileBottomBar } from "@/features/store-shell";
import { messages } from "@/lib/messages";

// Nama toko sementara sampai SPEC-033 membaca pengaturan toko.
const STORE_NAME_PLACEHOLDER = messages.store.name;

const iconLink =
  "inline-flex size-11 items-center justify-center rounded-field text-text hover:bg-surface";

/** Shell toko (Server Component): header, area isi, dan bilah bawah di ponsel. */
export default function StoreLayout({ children }: { children: ReactNode }) {
  return (
    <>
      <SkipLink />
      <header className="border-b border-border bg-bg">
        <div className="mx-auto flex h-16 max-w-7xl items-center justify-between gap-2 px-4">
          <Link href="/" className="inline-flex min-h-11 items-center text-xl font-bold">
            {STORE_NAME_PLACEHOLDER}
          </Link>
          <nav aria-label={messages.store.nav.main} className="flex items-center gap-1">
            <Link href="/cari" aria-label={messages.store.nav.search} className={iconLink}>
              <Search aria-hidden="true" className="size-5" />
            </Link>
            <Link href="/keranjang" aria-label={messages.store.nav.cart} className={iconLink}>
              <ShoppingCart aria-hidden="true" className="size-5" />
            </Link>
          </nav>
        </div>
      </header>
      <div className="mx-auto min-h-[60vh] max-w-7xl px-4 pb-24 sm:pb-8">{children}</div>
      <MobileBottomBar />
    </>
  );
}
