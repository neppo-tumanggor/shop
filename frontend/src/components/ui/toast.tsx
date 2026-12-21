"use client";

import { Toast as BaseToast } from "@base-ui/react/toast";
import { X } from "lucide-react";
import { createContext, use, useMemo, type ReactNode } from "react";

import { messages } from "@/lib/messages";

/** Isi toast: pesan dan aksi opsional (mis. "Urungkan"). */
export type ToastInput = { message: string; action?: { label: string; onClick: () => void } };

type ToastApi = { show: (input: ToastInput) => void };
const ToastContext = createContext<ToastApi | null>(null);

function Bridge({ children }: { children: ReactNode }) {
  const manager = BaseToast.useToastManager();
  const api = useMemo<ToastApi>(
    () => ({
      show: ({ message, action }) => {
        manager.add({
          title: message,
          ...(action ? { actionProps: { children: action.label, onClick: action.onClick } } : {}),
        });
      },
    }),
    [manager],
  );
  return <ToastContext value={api}>{children}</ToastContext>;
}

function List() {
  const { toasts } = BaseToast.useToastManager();
  return toasts.map((toast) => (
    <BaseToast.Root
      key={toast.id}
      toast={toast}
      className="mb-2 flex items-center gap-3 rounded-field border border-border bg-bg p-3 shadow-lg"
    >
      <BaseToast.Content className="flex flex-1 items-center gap-3">
        <BaseToast.Title className="flex-1 font-medium" />
        <BaseToast.Action className="min-h-11 rounded-field px-3 font-semibold text-primary hover:bg-surface" />
        <BaseToast.Close
          aria-label={messages.common.close}
          className="inline-flex size-11 items-center justify-center rounded-field text-text-muted hover:bg-surface"
        >
          <X aria-hidden="true" className="size-4" />
        </BaseToast.Close>
      </BaseToast.Content>
    </BaseToast.Root>
  ));
}

/** Penyedia Toast; pasang sekali di layout yang membutuhkan konfirmasi aksi. */
export function ToastProvider({ children }: { children: ReactNode }) {
  return (
    <BaseToast.Provider>
      <Bridge>{children}</Bridge>
      <BaseToast.Portal>
        <BaseToast.Viewport className="fixed right-4 bottom-4 z-50 w-[calc(100vw-2rem)] sm:w-96">
          <List />
        </BaseToast.Viewport>
      </BaseToast.Portal>
    </BaseToast.Provider>
  );
}

/** Hook untuk menampilkan toast: `useToast().show({ message })`. */
export function useToast(): ToastApi {
  const api = use(ToastContext);
  if (!api) throw new Error("useToast harus dipakai di dalam ToastProvider");
  return api;
}
