"use client";

import { EmptyState } from "@/components/ui";
import { messages } from "@/lib/messages";
import { useAdminSession } from "@/lib/session";

/** Dasbor sementara: sapaan dan EmptyState, akan diganti spec dasbor (R9.4). */
export function AdminDashboard() {
  const session = useAdminSession();
  const name = session.status === "ready" ? session.principal.name : "";
  return (
    <section>
      <h1 className="mb-6 text-2xl font-bold">{messages.shell.greeting(name)}</h1>
      <EmptyState
        title={messages.shell.dashboardEmptyTitle}
        description={messages.shell.dashboardEmptyBody}
      />
    </section>
  );
}
