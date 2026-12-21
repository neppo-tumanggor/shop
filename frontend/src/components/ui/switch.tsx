"use client";

import { Switch as BaseSwitch } from "@base-ui/react/switch";

import { cn } from "@/lib/cn";

/** Saklar dengan label wajib yang terlihat. */
export function Switch({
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
      <BaseSwitch.Root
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
        className="transition-base relative inline-flex h-6 w-11 shrink-0 items-center rounded-pill bg-text-muted p-0.5 data-checked:bg-primary"
      >
        <BaseSwitch.Thumb className="transition-base block size-5 rounded-pill bg-white shadow-sm data-checked:translate-x-5" />
      </BaseSwitch.Root>
      {label}
    </label>
  );
}
