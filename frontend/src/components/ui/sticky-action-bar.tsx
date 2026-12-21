import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

/**
 * Bilah aksi lengket di dasar layar ponsel (zona jempol) dengan area aman perangkat.
 * Dipakai halaman produk, keranjang, dan checkout.
 */
export function StickyActionBar({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "sticky bottom-0 z-30 border-t border-border bg-bg p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] shadow-lg",
        className,
      )}
    >
      {children}
    </div>
  );
}
