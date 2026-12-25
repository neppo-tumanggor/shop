"use client";

import { Menu, X } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";

import { messages } from "@/lib/messages";

import type { MenuCategory } from "./category-menu";

const link = "flex min-h-11 items-center rounded-field px-2 hover:bg-surface";

/**
 * Laci kategori untuk tablet (lebar 640 sampai 1023 px). Memakai elemen `<dialog>` bawaan
 * peramban (jebakan fokus, Esc, dan `aria-modal` sudah ada) agar JavaScript awal toko tidak
 * memuat pustaka dialog (anggaran 170 KB gzip, SPEC-013 R14.3).
 */
export function CategoryDrawer({ categories }: { categories: readonly MenuCategory[] }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const m = messages.store.nav;
  const close = () => {
    dialog.current?.close();
  };
  return (
    <div className="hidden sm:block lg:hidden">
      <button
        type="button"
        aria-label={m.openCategories}
        onClick={() => {
          dialog.current?.showModal();
        }}
        className="inline-flex size-11 items-center justify-center rounded-field text-text hover:bg-surface"
      >
        <Menu aria-hidden="true" className="size-5" />
      </button>
      <dialog
        ref={dialog}
        aria-labelledby="laci-kategori-judul"
        onClick={(event) => {
          // Klik pada latar (elemen dialog itu sendiri) menutup laci.
          if (event.target === dialog.current) close();
        }}
        className="m-0 h-full max-h-none w-80 max-w-[85vw] overflow-y-auto bg-bg p-4 text-text shadow-lg backdrop:bg-black/40"
      >
        <div className="mb-3 flex items-center justify-between">
          <h2 id="laci-kategori-judul" className="text-lg font-semibold">
            {m.categoryMenu}
          </h2>
          <button
            type="button"
            aria-label={m.closeCategories}
            onClick={close}
            className="inline-flex size-11 items-center justify-center rounded-field hover:bg-surface"
          >
            <X aria-hidden="true" className="size-5" />
          </button>
        </div>
        <ul className="flex flex-col gap-1">
          <li>
            <Link href="/kategori" onClick={close} className={`${link} font-semibold`}>
              {m.allCategories}
            </Link>
          </li>
          {categories.map((category) => (
            <li key={category.slug}>
              <Link href={`/c/${category.slug}`} onClick={close} className={link}>
                {category.name}
              </Link>
              {category.children.length > 0 ? (
                <ul className="ml-4 flex flex-col">
                  {category.children.map((child) => (
                    <li key={child.slug}>
                      <Link
                        href={`/c/${child.slug}`}
                        onClick={close}
                        className={`${link} text-text-muted`}
                      >
                        {child.name}
                      </Link>
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          ))}
        </ul>
      </dialog>
    </div>
  );
}
