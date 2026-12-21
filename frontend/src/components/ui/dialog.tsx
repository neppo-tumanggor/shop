"use client";

import { Dialog as BaseDialog } from "@base-ui/react/dialog";
import { X } from "lucide-react";
import type { ReactElement, ReactNode } from "react";

import { messages } from "@/lib/messages";

/**
 * Dialog modal. Fokus terkunci di dalam, Esc menutup, dan fokus kembali ke pemicu.
 * Judul wajib agar punya nama yang dapat dibaca pembaca layar.
 */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  trigger,
  children,
}: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  title: string;
  description?: string;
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
        <BaseDialog.Popup className="fixed top-1/2 left-1/2 z-50 w-[calc(100vw-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 rounded-card bg-bg p-6 shadow-lg">
          <BaseDialog.Title className="pr-10 text-xl font-semibold">{title}</BaseDialog.Title>
          {description ? (
            <BaseDialog.Description className="mt-2 text-text-muted">
              {description}
            </BaseDialog.Description>
          ) : null}
          <div className="mt-4">{children}</div>
          <BaseDialog.Close
            aria-label={messages.common.close}
            className="absolute top-3 right-3 inline-flex size-11 items-center justify-center rounded-field text-text-muted hover:bg-surface"
          >
            <X aria-hidden="true" className="size-5" />
          </BaseDialog.Close>
        </BaseDialog.Popup>
      </BaseDialog.Portal>
    </BaseDialog.Root>
  );
}
