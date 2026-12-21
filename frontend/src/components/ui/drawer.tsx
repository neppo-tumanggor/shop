"use client";

import { Dialog as BaseDialog } from "@base-ui/react/dialog";
import { X } from "lucide-react";
import type { ReactElement, ReactNode } from "react";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

/** Sisi tempat laci muncul. */
export type DrawerSide = "left" | "right" | "bottom";

const sides: Record<DrawerSide, string> = {
  left: "inset-y-0 left-0 w-80 max-w-[85vw]",
  right: "inset-y-0 right-0 w-80 max-w-[85vw]",
  bottom: "inset-x-0 bottom-0 max-h-[85vh] rounded-t-card",
};

/**
 * Laci (drawer) di atas Dialog Base UI: menu ponsel, filter, keranjang.
 * Judul wajib; `hideTitle` menyembunyikannya secara visual tetapi tetap dibaca pembaca layar.
 */
export function Drawer({
  open,
  onOpenChange,
  side = "left",
  title,
  hideTitle = false,
  trigger,
  children,
}: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  side?: DrawerSide;
  title: string;
  hideTitle?: boolean;
  trigger?: ReactElement;
  children?: ReactNode;
}) {
  return (
    <BaseDialog.Root
      {...(open === undefined ? {} : { open })}
      {...(onOpenChange ? { onOpenChange } : {})}
    >
      {trigger ? <BaseDialog.Trigger render={trigger} /> : null}
      <BaseDialog.Portal>
        <BaseDialog.Backdrop className="fixed inset-0 z-40 bg-text/40" />
        <BaseDialog.Popup
          className={cn("fixed z-50 flex flex-col overflow-y-auto bg-bg shadow-lg", sides[side])}
        >
          <div className="flex items-center justify-between gap-2 border-b border-border p-4">
            <BaseDialog.Title className={cn("text-lg font-semibold", hideTitle && "sr-only")}>
              {title}
            </BaseDialog.Title>
            <BaseDialog.Close
              aria-label={messages.common.close}
              className="ml-auto inline-flex size-11 items-center justify-center rounded-field text-text-muted hover:bg-surface"
            >
              <X aria-hidden="true" className="size-5" />
            </BaseDialog.Close>
          </div>
          <div className="flex-1 p-4">{children}</div>
        </BaseDialog.Popup>
      </BaseDialog.Portal>
    </BaseDialog.Root>
  );
}
