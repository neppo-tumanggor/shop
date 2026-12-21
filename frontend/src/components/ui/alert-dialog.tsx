"use client";

import { AlertDialog as BaseAlertDialog } from "@base-ui/react/alert-dialog";
import type { ReactElement } from "react";

import { messages } from "@/lib/messages";

import { Button } from "./button";

/**
 * Dialog konfirmasi untuk aksi berbahaya (hapus, batalkan). Tidak menutup dengan klik di luar;
 * pengguna harus memilih Batal atau konfirmasi.
 */
export function AlertDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel = messages.common.confirm,
  cancelLabel = messages.common.cancel,
  destructive = true,
  onConfirm,
  trigger,
}: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  title: string;
  description: string;
  confirmLabel?: string;
  cancelLabel?: string;
  destructive?: boolean;
  onConfirm: () => void;
  trigger?: ReactElement;
}) {
  return (
    <BaseAlertDialog.Root
      {...(open === undefined ? {} : { open })}
      {...(onOpenChange ? { onOpenChange } : {})}
    >
      {trigger ? <BaseAlertDialog.Trigger render={trigger} /> : null}
      <BaseAlertDialog.Portal>
        <BaseAlertDialog.Backdrop className="fixed inset-0 z-40 bg-text/40" />
        <BaseAlertDialog.Popup className="fixed top-1/2 left-1/2 z-50 w-[calc(100vw-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 rounded-card bg-bg p-6 shadow-lg">
          <BaseAlertDialog.Title className="text-xl font-semibold">{title}</BaseAlertDialog.Title>
          <BaseAlertDialog.Description className="mt-2 text-text-muted">
            {description}
          </BaseAlertDialog.Description>
          <div className="mt-6 flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <BaseAlertDialog.Close render={<Button variant="secondary" />}>
              {cancelLabel}
            </BaseAlertDialog.Close>
            <BaseAlertDialog.Close
              render={<Button variant={destructive ? "danger" : "primary"} />}
              onClick={onConfirm}
            >
              {confirmLabel}
            </BaseAlertDialog.Close>
          </div>
        </BaseAlertDialog.Popup>
      </BaseAlertDialog.Portal>
    </BaseAlertDialog.Root>
  );
}
