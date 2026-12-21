"use client";

import { messages } from "@/lib/messages";

/** Batas error untuk kegagalan di layout akar; berdiri sendiri karena layout tidak tersedia. */
export default function GlobalError({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <html lang="id">
      <body style={{ fontFamily: "system-ui, sans-serif", padding: "2rem", textAlign: "center" }}>
        <main>
          <h1>{messages.errors.segmentTitle}</h1>
          <p>{messages.errors.segmentBody}</p>
          <button
            type="button"
            onClick={reset}
            style={{ minHeight: 44, minWidth: 44, padding: "0 1rem", fontSize: "1rem" }}
          >
            {messages.common.retry}
          </button>
        </main>
      </body>
    </html>
  );
}
