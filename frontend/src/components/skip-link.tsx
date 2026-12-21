import { messages } from "@/lib/messages";

/** Tautan "Lewati ke isi": tab pertama di setiap halaman (R9.5). */
export function SkipLink({ targetId = "isi" }: { targetId?: string }) {
  return (
    <a
      href={`#${targetId}`}
      className="sr-only rounded-field bg-bg px-4 py-3 font-semibold text-primary focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50"
    >
      {messages.common.skipToContent}
    </a>
  );
}
