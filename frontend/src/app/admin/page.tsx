import type { Metadata } from "next";

import { AdminDashboard } from "@/features/admin-shell";

export const metadata: Metadata = { title: "Ringkasan" };

/** Dasbor sementara (diganti spec dasbor). */
export default function AdminHomePage() {
  return <AdminDashboard />;
}
