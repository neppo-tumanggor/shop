"use client";

import { Checkbox as BaseCheckbox } from "@base-ui/react/checkbox";
import { Check } from "lucide-react";

import { cn } from "@/lib/cn";

/** Kotak centang dengan label wajib yang terlihat. */
export function Checkbox({
  label,
  checked,
  defaultChecked,
  onCheckedChange,
  disabled,
  name,
  className,
}: {
  label: string;
  checked?: boolean;
  defaultChecked?: boolean;
  onCheckedChange?: (checked: boolean) => void;
  disabled?: boolean;
  name?: string;
  className?: string;
}) {
  return (
    <label className={cn("flex min-h-11 cursor-pointer items-center gap-3 text-base", className)}>
      <BaseCheckbox.Root
        name={name}
        disabled={disabled}
        {...(checked === undefined ? {} : { checked })}
        {...(defaultChecked === undefined ? {} : { defaultChecked })}
        {...(onCheckedChange
          ? {
              onCheckedChange: (value: boolean) => {
                onCheckedChange(value);
              },
            }
          : {})}
        className="transition-base flex size-6 shrink-0 items-center justify-center rounded-md border border-text-muted bg-bg data-checked:border-primary data-checked:bg-primary data-checked:text-primary-foreground"
      >
        <BaseCheckbox.Indicator>
          <Check aria-hidden="true" className="size-4" />
        </BaseCheckbox.Indicator>
      </BaseCheckbox.Root>
      {label}
    </label>
  );
}
