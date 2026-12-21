import { TriangleAlert } from "lucide-react";

import type { ApiProblem } from "@/lib/api/problem";
import { messages } from "@/lib/messages";

import { Button } from "./button";

/**
 * Keadaan kesalahan dengan tombol coba lagi. Menerima `ApiProblem` (memakai `message`-nya)
 * atau teks sendiri; tidak pernah menampilkan jejak tumpukan.
 */
export function ErrorState({
  problem,
  title = messages.errors.segmentTitle,
  description,
  onRetry,
}: {
  problem?: ApiProblem;
  title?: string;
  description?: string;
  onRetry?: () => void;
}) {
  return (
    <div
      role="alert"
      className="flex flex-col items-center gap-2 rounded-card border border-danger/40 bg-surface p-8 text-center"
    >
      <TriangleAlert aria-hidden="true" className="size-8 text-danger" />
      <h2 className="text-lg font-semibold">{title}</h2>
      <p className="max-w-prose text-text-muted">
        {description ?? problem?.message ?? messages.errors.segmentBody}
      </p>
      {onRetry ? (
        <Button variant="outline" onClick={onRetry} className="mt-2">
          {messages.common.retry}
        </Button>
      ) : null}
    </div>
  );
}
