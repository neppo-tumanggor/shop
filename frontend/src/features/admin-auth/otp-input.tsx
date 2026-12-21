"use client";

import type { ClipboardEvent, Ref } from "react";

import { Input } from "@/components/ui";

/** Ambil hanya digit dan potong menjadi paling banyak 6. */
export function sanitizeOtp(raw: string): string {
  return raw.replace(/\D/g, "").slice(0, 6);
}

/**
 * Kolom kode 6 digit: `autocomplete="one-time-code"`, `inputmode="numeric"`, menyaring non-angka,
 * menerima tempel, dan memanggil `onComplete` otomatis saat 6 digit terisi.
 */
export function OtpInput({
  value,
  onChange,
  onComplete,
  label,
  error,
  disabled,
  inputRef,
}: {
  value: string;
  onChange: (value: string) => void;
  onComplete: (value: string) => void;
  label: string;
  error?: string | undefined;
  disabled?: boolean;
  inputRef?: Ref<HTMLInputElement> | undefined;
}) {
  function apply(next: string) {
    const clean = sanitizeOtp(next);
    onChange(clean);
    if (clean.length === 6 && clean !== value) onComplete(clean);
  }
  function handlePaste(event: ClipboardEvent<HTMLInputElement>) {
    event.preventDefault();
    apply(event.clipboardData.getData("text"));
  }
  return (
    <Input
      {...(inputRef ? { ref: inputRef } : {})}
      name="code"
      label={label}
      error={error}
      value={value}
      disabled={disabled}
      inputMode="numeric"
      autoComplete="one-time-code"
      maxLength={6}
      pattern="[0-9]*"
      onChange={(event) => {
        apply(event.target.value);
      }}
      onPaste={handlePaste}
    />
  );
}
