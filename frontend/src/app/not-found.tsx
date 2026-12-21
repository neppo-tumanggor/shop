import Link from "next/link";

import { messages } from "@/lib/messages";

/** Halaman 404 global yang ramah dengan tautan kembali. */
export default function NotFound() {
  return (
    <main
      id="isi"
      className="mx-auto flex min-h-screen max-w-xl flex-col items-center justify-center gap-3 p-6 text-center"
    >
      <h1 className="text-3xl font-bold">{messages.notFound.title}</h1>
      <p className="text-text-muted">{messages.notFound.body}</p>
      <Link
        href="/"
        className="inline-flex min-h-11 items-center rounded-field bg-primary px-4 font-semibold text-primary-foreground"
      >
        {messages.common.backHome}
      </Link>
    </main>
  );
}
