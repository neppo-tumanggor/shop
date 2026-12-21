import { CircleAlert, CircleCheck, CircleX, Info } from "lucide-react";
import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

/** Nada badge status. */
export type BadgeTone = "neutral" | "success" | "warning" | "danger";

const tones = {
  neutral: { box: "bg-surface border-border", Icon: Info, icon: "text-text-muted" },
  success: { box: "bg-success/15 border-success/40", Icon: CircleCheck, icon: "text-success" },
  warning: { box: "bg-warning/15 border-warning/40", Icon: CircleAlert, icon: "text-warning" },
  danger: { box: "bg-danger/10 border-danger/40", Icon: CircleX, icon: "text-danger" },
} as const;

/**
 * Badge status. Selalu menampilkan teks dan ikon, tidak hanya warna (R3.6);
 * pakai untuk status pesanan, pembayaran, dan stok.
 */
export function Badge({ tone = "neutral", children }: { tone?: BadgeTone; children: ReactNode }) {
  const { box, Icon, icon } = tones[tone];
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-pill border px-2.5 py-0.5 text-xs font-semibold text-text",
        box,
      )}
    >
      <Icon aria-hidden="true" className={cn("size-3.5", icon)} />
      {children}
    </span>
  );
}
