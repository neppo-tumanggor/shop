import { Inbox } from "lucide-react";
import type { ReactNode } from "react";

import { messages } from "@/lib/messages";

/** Keadaan kosong: penjelasan singkat dan satu aksi opsional. */
export function EmptyState({
  title = messages.empty.title,
  description = messages.empty.description,
  action,
}: {
  title?: string;
  description?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center gap-2 rounded-card border border-border bg-surface p-8 text-center">
      <Inbox aria-hidden="true" className="size-8 text-text-muted" />
      <h2 className="text-lg font-semibold">{title}</h2>
      <p className="max-w-prose text-text-muted">{description}</p>
      {action ? <div className="mt-2">{action}</div> : null}
    </div>
  );
}
