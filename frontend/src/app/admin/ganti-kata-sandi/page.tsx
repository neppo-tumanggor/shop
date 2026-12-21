import type { Metadata } from "next";

import { ChangePasswordForm } from "@/features/admin-auth";

export const metadata: Metadata = { title: "Ganti kata sandi" };

/** Halaman ganti kata sandi (wajib pada login pertama). */
export default function ChangePasswordPage() {
  return <ChangePasswordForm />;
}
