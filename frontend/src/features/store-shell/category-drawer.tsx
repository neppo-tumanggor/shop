"use client";

import { Menu } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { Drawer } from "@/components/ui/drawer";
import { messages } from "@/lib/messages";

import type { MenuCategory } from "./category-menu";

/** Laci kategori untuk tablet (lebar 640 sampai 1023 px). */
export function CategoryDrawer({ categories }: { categories: readonly MenuCategory[] }) {
  const [open, setOpen] = useState(false);
  const m = messages.store.nav;
  return (
    <div className="hidden sm:block lg:hidden">
      <Drawer
        open={open}
        onOpenChange={setOpen}
        title={m.categoryMenu}
        trigger={
          <button
            type="button"
            aria-label={m.openCategories}
            className="inline-flex size-11 items-center justify-center rounded-field text-text hover:bg-surface"
          >
            <Menu aria-hidden="true" className="size-5" />
          </button>
        }
      >
        <ul className="flex flex-col gap-1">
          <li>
            <Link
              href="/kategori"
              onClick={() => {
                setOpen(false);
              }}
              className="flex min-h-11 items-center rounded-field px-2 font-semibold hover:bg-surface"
            >
              {m.allCategories}
            </Link>
          </li>
          {categories.map((category) => (
            <li key={category.slug}>
              <Link
                href={`/c/${category.slug}`}
                onClick={() => {
                  setOpen(false);
                }}
                className="flex min-h-11 items-center rounded-field px-2 hover:bg-surface"
              >
                {category.name}
              </Link>
              {category.children.length > 0 ? (
                <ul className="ml-4 flex flex-col">
                  {category.children.map((child) => (
                    <li key={child.slug}>
                      <Link
                        href={`/c/${child.slug}`}
                        onClick={() => {
                          setOpen(false);
                        }}
                        className="flex min-h-11 items-center rounded-field px-2 text-text-muted hover:bg-surface"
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
      </Drawer>
    </div>
  );
}
