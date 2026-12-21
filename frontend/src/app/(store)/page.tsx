import { EmptyState } from "@/components/ui/empty-state";
import { messages } from "@/lib/messages";

/** Beranda toko: statis, tanpa panggilan API, memakai UI_Kit agar token terverifikasi. */
export default function HomePage() {
  return (
    <main id="isi" className="py-12">
      <h1 className="mb-6 text-3xl font-bold">{messages.store.placeholderHeading}</h1>
      <EmptyState title={messages.store.comingSoon} description={messages.store.placeholderBody} />
    </main>
  );
}
