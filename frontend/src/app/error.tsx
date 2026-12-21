"use client";

import { ErrorState } from "@/components/ui/error-state";
import { messages } from "@/lib/messages";

/** Batas error per segmen rute: ErrorState ramah tanpa jejak tumpukan (R5.8). */
export default function SegmentError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <main id="isi" className="mx-auto max-w-xl p-6">
      <ErrorState
        title={messages.errors.segmentTitle}
        description={messages.errors.segmentBody}
        onRetry={reset}
      />
    </main>
  );
}
