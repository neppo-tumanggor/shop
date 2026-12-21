import { LoaderCircle } from "lucide-react";

import { cn } from "@/lib/cn";

/** Spinner kecil dekoratif (di dalam tombol); animasi dimatikan saat `reduced-motion`. */
export function Spinner({ className }: { className?: string }) {
  return (
    <LoaderCircle
      aria-hidden="true"
      className={cn("size-4 animate-spin motion-reduce:animate-none", className)}
    />
  );
}
