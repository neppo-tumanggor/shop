"use client";

import { createContext, useContext, useMemo, useState, type ReactNode } from "react";

import type { components } from "@/lib/api/schema";

/** Varian terpilih di halaman detail (Selected_Variant, SPEC-013 R7.6). */
export type SelectedVariant = components["schemas"]["PublicVariantView"];

type Value = { variant: SelectedVariant; select: (variant: SelectedVariant) => void };

const Context = createContext<Value | undefined>(undefined);

/**
 * Menyimpan varian terpilih dan membagikannya ke komponen di bawahnya, misalnya tombol beli dari
 * SPEC-020. Letaknya di `lib` karena fitur tidak boleh saling mengimpor.
 */
export function SelectedVariantProvider({
  initial,
  children,
}: {
  initial: SelectedVariant;
  children: ReactNode;
}) {
  const [variant, select] = useState(initial);
  const value = useMemo(() => ({ variant, select }), [variant]);
  return <Context value={value}>{children}</Context>;
}

/** Varian terpilih dan fungsi untuk menggantinya; melempar bila dipakai di luar penyedia. */
export function useSelectedVariant(): Value {
  const value = useContext(Context);
  if (!value) throw new Error("useSelectedVariant harus dipakai di dalam SelectedVariantProvider");
  return value;
}
