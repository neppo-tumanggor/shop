"use client";

import { Select as BaseSelect } from "@base-ui/react/select";
import { Check, ChevronsUpDown } from "lucide-react";

import { cn } from "@/lib/cn";

/** Satu opsi pilihan. */
export type SelectOption = { label: string; value: string };

/**
 * Pilihan dropdown dengan label terlihat. Untuk lebih dari 10 opsi, ekstensi pencarian
 * (Combobox) disiapkan oleh spec yang membutuhkannya.
 */
export function Select({
  label,
  options,
  value,
  onValueChange,
  placeholder,
  name,
  className,
}: {
  label: string;
  options: readonly SelectOption[];
  value?: string | null;
  onValueChange?: (value: string) => void;
  placeholder?: string;
  name?: string;
  className?: string;
}) {
  return (
    <BaseSelect.Root
      items={options as SelectOption[]}
      name={name}
      {...(value === undefined ? {} : { value })}
      {...(onValueChange
        ? {
            onValueChange: (next: string | null) => {
              if (next !== null) onValueChange(next);
            },
          }
        : {})}
    >
      <div className={cn("flex flex-col gap-1", className)}>
        <BaseSelect.Label className="text-sm font-semibold">{label}</BaseSelect.Label>
        <BaseSelect.Trigger className="transition-base flex min-h-11 w-full items-center justify-between gap-3 rounded-field border border-border bg-bg px-3 text-base">
          <BaseSelect.Value
            placeholder={placeholder}
            className="data-placeholder:text-text-muted"
          />
          <BaseSelect.Icon>
            <ChevronsUpDown aria-hidden="true" className="size-4 text-text-muted" />
          </BaseSelect.Icon>
        </BaseSelect.Trigger>
      </div>
      <BaseSelect.Portal>
        <BaseSelect.Positioner sideOffset={4} className="z-50 outline-hidden">
          <BaseSelect.Popup className="min-w-(--anchor-width) rounded-field border border-border bg-bg py-1 shadow-lg">
            <BaseSelect.List className="max-h-(--available-height) overflow-y-auto">
              {options.map((option) => (
                <BaseSelect.Item
                  key={option.value}
                  value={option.value}
                  className="grid min-h-11 cursor-default grid-cols-[1.25rem_1fr] items-center gap-2 px-3 text-base outline-hidden data-highlighted:bg-surface"
                >
                  <BaseSelect.ItemIndicator className="col-start-1">
                    <Check aria-hidden="true" className="size-4" />
                  </BaseSelect.ItemIndicator>
                  <BaseSelect.ItemText className="col-start-2">{option.label}</BaseSelect.ItemText>
                </BaseSelect.Item>
              ))}
            </BaseSelect.List>
          </BaseSelect.Popup>
        </BaseSelect.Positioner>
      </BaseSelect.Portal>
    </BaseSelect.Root>
  );
}
