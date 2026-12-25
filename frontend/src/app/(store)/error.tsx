"use client";

import { ErrorState } from "@/components/ui/error-state";
import { messages } from "@/lib/messages";

/** Galat halaman toko: pesan ramah dan tombol "Coba lagi"; detail teknis tidak ditampilkan. */
export default function StoreError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <main id="isi" className="mx-auto max-w-xl py-8">
      <ErrorState
        title={messages.store.errorTitle}
        description={messages.store.errorBody}
        onRetry={reset}
      />
    </main>
  );
}
