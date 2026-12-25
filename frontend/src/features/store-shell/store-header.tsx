import { Search } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { messages } from "@/lib/messages";

import { CategoryDrawer } from "./category-drawer";
import { CategoryMenu, type MenuCategory } from "./category-menu";
import { availableNav } from "./nav";

const iconLink =
  "inline-flex size-11 items-center justify-center rounded-field text-text hover:bg-surface";

/**
 * Header toko: nama, menu kategori (desktop), laci kategori (tablet), kolom pencarian (slot dari
 * halaman agar fitur tidak saling mengimpor), dan tautan yang halamannya sudah ada.
 */
export function StoreHeader({
  categories,
  search,
}: {
  categories: readonly MenuCategory[];
  search: ReactNode;
}) {
  const icons = availableNav().filter((item) => !["/", "/kategori", "/cari"].includes(item.href));
  return (
    <header className="border-b border-border bg-bg">
      <div className="mx-auto flex h-16 max-w-7xl items-center gap-2 px-4">
        <CategoryDrawer categories={categories} />
        <Link href="/" className="inline-flex min-h-11 items-center text-xl font-bold">
          {messages.store.name}
        </Link>
        <CategoryMenu categories={categories} />
        <div className="ml-auto hidden w-full max-w-xs sm:block">{search}</div>
        <nav
          aria-label={messages.store.nav.main}
          className="ml-auto flex items-center gap-1 sm:ml-0"
        >
          <Link
            href="/cari"
            aria-label={messages.store.nav.search}
            className={`${iconLink} sm:hidden`}
          >
            <Search aria-hidden="true" className="size-5" />
          </Link>
          {icons.map(({ href, label, Icon }) => (
            <Link key={href} href={href} aria-label={label} className={iconLink}>
              <Icon aria-hidden="true" className="size-5" />
            </Link>
          ))}
        </nav>
      </div>
    </header>
  );
}
