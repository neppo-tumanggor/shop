"use client";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

import type { ProductDetail, Variant } from "./types";
import { selectValue, valueState } from "./variant-selection";

/**
 * Pemilih varian: satu kelompok radio berlabel per pilihan (R8.2), dengan nilai menurut urutan
 * dari Catalog_API. Nilai yang habis atau kombinasinya tidak ada ditandai secara visual dan untuk
 * pembaca layar, tetapi tetap bisa dipilih (R8.4). Radio asli dalam `<fieldset>` memberi perilaku
 * panah dan pembaca layar dari peramban.
 */
export function VariantPicker({
  options,
  variants,
  current,
  onSelect,
  idPrefix = "varian",
}: {
  options: ProductDetail["options"];
  variants: readonly Variant[];
  current: Variant;
  onSelect: (variant: Variant) => void;
  idPrefix?: string;
}) {
  const m = messages.store.product;
  return (
    <div className="flex flex-col gap-4">
      {options.map((option) => {
        const selected = current.options.find((o) => o.name === option.name)?.value;
        return (
          <fieldset key={option.name} className="flex flex-col gap-2">
            <legend className="mb-1 text-sm font-semibold">{option.name}</legend>
            <div className="flex flex-wrap gap-2">
              {option.values.map((value) => {
                const id = `${idPrefix}-${option.name}-${value}`.replace(/\s+/g, "-");
                const state = valueState(variants, current, option.name, value);
                const note =
                  state === "tidak-ada"
                    ? m.optionUnavailable
                    : state === "habis"
                      ? m.optionOutOfStock
                      : null;
                return (
                  <div key={value}>
                    <input
                      id={id}
                      type="radio"
                      name={`${idPrefix}-${option.name}`}
                      value={value}
                      checked={selected === value}
                      onChange={() => {
                        onSelect(selectValue(variants, current, option.name, value));
                      }}
                      className="peer sr-only"
                    />
                    <label
                      htmlFor={id}
                      className={cn(
                        "inline-flex min-h-11 min-w-11 cursor-pointer items-center justify-center rounded-field border px-4 text-sm",
                        "peer-checked:border-primary peer-checked:bg-primary peer-checked:font-semibold peer-checked:text-primary-foreground",
                        "peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-primary",
                        state === "ada"
                          ? "border-border"
                          : "border-dashed border-border text-text-muted line-through",
                      )}
                    >
                      {value}
                      {note ? <span className="sr-only"> ({note})</span> : null}
                    </label>
                  </div>
                );
              })}
            </div>
          </fieldset>
        );
      })}
    </div>
  );
}
