"use client";

import { Grid2x2, House, Search, ShoppingCart, User } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

const items = [
  { href: "/", label: messages.store.nav.home, Icon: House },
  { href: "/kategori", label: messages.store.nav.categories, Icon: Grid2x2 },
  { href: "/cari", label: messages.store.nav.search, Icon: Search },
  { href: "/keranjang", label: messages.store.nav.cart, Icon: ShoppingCart },
  { href: "/akun", label: messages.store.nav.account, Icon: User },
] as const;

/** Bilah navigasi bawah toko di ponsel; hanya ikon dan label, tanpa data. */
export function MobileBottomBar() {
  const pathname = usePathname();
  return (
    <nav
      aria-label={messages.store.nav.mobile}
      className="fixed inset-x-0 bottom-0 z-30 border-t border-border bg-bg pb-[env(safe-area-inset-bottom)] sm:hidden"
    >
      <ul className="grid grid-cols-5">
        {items.map(({ href, label, Icon }) => {
          const active = href === "/" ? pathname === "/" : pathname.startsWith(href);
          return (
            <li key={href}>
              <Link
                href={href}
                aria-current={active ? "page" : undefined}
                className={cn(
                  "flex min-h-14 flex-col items-center justify-center gap-0.5 text-xs font-medium",
                  active ? "text-primary" : "text-text-muted",
                )}
              >
                <Icon aria-hidden="true" className="size-5" />
                {label}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
