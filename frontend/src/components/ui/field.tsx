"use client";

import { Field as BaseField } from "@base-ui/react/field";
import type { InputHTMLAttributes, ReactNode, Ref, TextareaHTMLAttributes } from "react";

import { cn } from "@/lib/cn";

const control =
  "transition-base w-full rounded-field border bg-bg px-3 py-2 text-base text-text placeholder:text-text-muted min-h-11 disabled:opacity-60";

type CommonProps = {
  label: string;
  description?: string | undefined;
  error?: string | undefined;
  /** Elemen tambahan di sisi kanan kontrol (mis. tombol tampilkan kata sandi). */
  trailing?: ReactNode;
  className?: string | undefined;
  name: string;
};

function Shell({
  label,
  description,
  error,
  className,
  name,
  children,
}: CommonProps & { children: ReactNode }) {
  return (
    <BaseField.Root
      name={name}
      invalid={Boolean(error)}
      className={cn("flex w-full flex-col gap-1", className)}
    >
      <BaseField.Label className="text-sm font-semibold">{label}</BaseField.Label>
      {children}
      {description ? (
        <BaseField.Description className="text-sm text-text-muted">
          {description}
        </BaseField.Description>
      ) : null}
      <BaseField.Error match={Boolean(error)} className="text-sm font-medium text-danger">
        {error}
      </BaseField.Error>
    </BaseField.Root>
  );
}

/** Properti `Input`. */
export type InputProps = CommonProps &
  Omit<InputHTMLAttributes<HTMLInputElement>, "name" | "className"> & {
    ref?: Ref<HTMLInputElement>;
  };

/**
 * Kolom isian dengan label terlihat; menghubungkan petunjuk dan kesalahan lewat
 * `aria-describedby` dan menandai `aria-invalid` (R3.4).
 */
export function Input({
  label,
  description,
  error,
  trailing,
  className,
  name,
  ref,
  ...rest
}: InputProps) {
  return (
    <Shell label={label} description={description} error={error} className={className} name={name}>
      <div className="relative flex items-center">
        <BaseField.Control
          ref={ref}
          {...rest}
          className={cn(
            control,
            error ? "border-danger" : "border-border",
            trailing ? "pr-12" : "",
          )}
        />
        {trailing ? <div className="absolute right-0 flex items-center">{trailing}</div> : null}
      </div>
    </Shell>
  );
}

/** Properti `Textarea`. */
export type TextareaProps = CommonProps &
  Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "name" | "className"> & {
    ref?: Ref<HTMLTextAreaElement>;
  };

/** Kolom isian banyak baris dengan label, petunjuk, dan kesalahan seperti `Input`. */
export function Textarea({
  label,
  description,
  error,
  className,
  name,
  ref,
  ...rest
}: TextareaProps) {
  return (
    <Shell label={label} description={description} error={error} className={className} name={name}>
      <BaseField.Control
        render={<textarea ref={ref} rows={4} {...rest} />}
        className={cn(control, "min-h-24", error ? "border-danger" : "border-border")}
      />
    </Shell>
  );
}
