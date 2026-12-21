import type { ReactNode } from "react";

import { ToastProvider } from "@/components/ui";
import { AdminShell } from "@/features/admin-shell";
import { AdminSessionProvider } from "@/lib/session";

// Nonce CSP per permintaan mewajibkan render dinamis untuk seluruh `/admin/*`.
export const dynamic = "force-dynamic";

/** Pembungkus panel admin: sesi, Toast, dan kerangka responsif. */
export default function AdminLayout({ children }: { children: ReactNode }) {
  return (
    <AdminSessionProvider>
      <ToastProvider>
        <AdminShell>{children}</AdminShell>
      </ToastProvider>
    </AdminSessionProvider>
  );
}
