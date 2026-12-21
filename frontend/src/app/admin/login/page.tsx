import type { Metadata } from "next";

import { LoginFlow } from "@/features/admin-auth";
import { safeNext } from "@/lib/security";

export const metadata: Metadata = { title: "Masuk admin" };

/** Halaman masuk admin; `next` divalidasi `safeNext` dan `reason=expired` menampilkan "Sesi berakhir". */
export default async function LoginPage({
  searchParams,
}: {
  searchParams: Promise<Record<string, string | string[] | undefined>>;
}) {
  const params = await searchParams;
  const next = safeNext(typeof params.next === "string" ? params.next : undefined);
  const expired = params.reason === "expired";
  return (
    <main id="isi" className="flex min-h-screen items-center bg-surface p-4">
      <LoginFlow next={next} expired={expired} />
    </main>
  );
}
