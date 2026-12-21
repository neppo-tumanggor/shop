import type { ReactNode } from "react";

import { ToastProvider } from "@/components/ui";
import { AdminShell } from "@/features/admin-shell";
import { AdminQueryProvider } from "@/lib/query";
import { AdminSessionProvider } from "@/lib/session";

// Nonce CSP per permintaan mewajibkan render dinamis untuk seluruh `/admin/*`.
export const dynamic = "force-dynamic";

/** Pembungkus panel admin: data (TanStack Query), sesi, Toast, dan kerangka responsif. */
export default function AdminLayout({ children }: { children: ReactNode }) {
  return (
    <AdminQueryProvider>
      <AdminSessionProvider>
        <ToastProvider>
          <AdminShell>{children}</AdminShell>
        </ToastProvider>
      </AdminSessionProvider>
    </AdminQueryProvider>
  );
}
