import Link from "next/link";

import { messages } from "@/lib/messages";

/** Kategori untuk menu: hanya nama dan slug. */
export type MenuCategory = {
  name: string;
  slug: string;
  children: readonly { name: string; slug: string }[];
};

/**
 * Menu kategori di header (lebar ≥ 1024 px): deretan tautan yang bisa dipakai dengan keyboard
 * (Tab). Subkategori ada di halaman kategori.
 */
export function CategoryMenu({ categories }: { categories: readonly MenuCategory[] }) {
  if (categories.length === 0) return null;
  return (
    <nav aria-label={messages.store.nav.categoryMenu} className="hidden lg:block">
      <ul className="flex items-center gap-1">
        {categories.slice(0, 7).map((category) => (
          <li key={category.slug}>
            <Link
              href={`/c/${category.slug}`}
              className="inline-flex min-h-11 items-center rounded-field px-3 text-sm font-medium hover:bg-surface"
            >
              {category.name}
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
