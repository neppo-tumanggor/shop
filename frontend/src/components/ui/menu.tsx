"use client";

import { Menu as BaseMenu } from "@base-ui/react/menu";
import type { ReactElement, ReactNode } from "react";

import { cn } from "@/lib/cn";

/** Satu entri menu: aksi, tautan, atau pemisah. */
export type MenuEntry =
  | { type?: "item"; label: string; onSelect: () => void; icon?: ReactNode; danger?: boolean }
  | { type: "link"; label: string; href: string; icon?: ReactNode }
  | { type: "separator" };

const itemClass =
  "flex min-h-11 cursor-default items-center gap-2 rounded-md px-3 text-base outline-hidden select-none data-highlighted:bg-surface";

/**
 * Menu aksi dropdown (klik pemicu, panah, Enter, Esc). `trigger` adalah elemen tombol
 * yang sudah punya nama aksesibel.
 */
export function Menu({
  trigger,
  entries,
}: {
  trigger: ReactElement;
  entries: readonly MenuEntry[];
}) {
  return (
    <BaseMenu.Root>
      <BaseMenu.Trigger render={trigger} />
      <BaseMenu.Portal>
        <BaseMenu.Positioner sideOffset={6} align="end" className="z-50 outline-hidden">
          <BaseMenu.Popup className="min-w-52 rounded-field border border-border bg-bg p-1 shadow-lg">
            {entries.map((entry, index) => {
              if (entry.type === "separator") {
                return (
                  <BaseMenu.Separator
                    key={`sep-${String(index)}`}
                    className="my-1 h-px bg-border"
                  />
                );
              }
              if (entry.type === "link") {
                return (
                  <BaseMenu.LinkItem key={entry.href} href={entry.href} className={itemClass}>
                    {entry.icon}
                    {entry.label}
                  </BaseMenu.LinkItem>
                );
              }
              return (
                <BaseMenu.Item
                  key={entry.label}
                  onClick={entry.onSelect}
                  className={cn(itemClass, entry.danger && "text-danger")}
                >
                  {entry.icon}
                  {entry.label}
                </BaseMenu.Item>
              );
            })}
          </BaseMenu.Popup>
        </BaseMenu.Positioner>
      </BaseMenu.Portal>
    </BaseMenu.Root>
  );
}
