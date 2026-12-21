import { cn } from "@/lib/cn";

/** Kerangka memuat; beri ukuran lewat `className`. Dekoratif (disembunyikan dari pembaca layar). */
export function Skeleton({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn("animate-pulse rounded-field bg-border motion-reduce:animate-none", className)}
    />
  );
}
