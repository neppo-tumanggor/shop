import Link from "next/link";

import { messages } from "@/lib/messages";

/** 404 untuk produk atau kategori yang tidak ada atau tidak tampil. */
export default function StoreNotFound() {
  return (
    <main id="isi" className="mx-auto flex max-w-xl flex-col items-center gap-3 py-16 text-center">
      <h1 className="text-3xl font-bold">{messages.notFound.title}</h1>
      <p className="text-text-muted">{messages.notFound.body}</p>
      <Link
        href="/kategori"
        className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
      >
        {messages.store.categories.emptyListingAction}
      </Link>
    </main>
  );
}
