import type { ButtonHTMLAttributes, MouseEvent, Ref } from "react";

import { cn } from "@/lib/cn";
import { messages } from "@/lib/messages";

import { Spinner } from "./spinner";

/** Varian tampilan tombol. */
export type ButtonVariant = "primary" | "secondary" | "outline" | "ghost" | "danger";

const variants: Record<ButtonVariant, string> = {
  primary: "bg-primary text-primary-foreground hover:brightness-95",
  secondary: "bg-surface text-text border border-border hover:bg-border/50",
  outline: "border border-primary bg-bg text-primary hover:bg-surface",
  ghost: "bg-transparent text-primary hover:bg-surface",
  danger: "bg-danger text-white hover:brightness-95",
};

const sizes = {
  md: "min-h-11 min-w-11 px-4 text-base",
  sm: "min-h-9 min-w-9 px-3 text-sm pointer-coarse:min-h-11 pointer-coarse:min-w-11",
} as const;

/** Properti `Button`. */
export type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: keyof typeof sizes;
  /** Saat benar, klik diabaikan dan status diumumkan ke pembaca layar. */
  loading?: boolean;
  ref?: Ref<HTMLButtonElement>;
};

/**
 * Tombol dasar. Pakai untuk semua aksi; status `loading` menolak klik kedua dan
 * mengumumkan "Sedang memproses" lewat `role="status"`.
 */
export function Button({
  variant = "primary",
  size = "md",
  loading = false,
  className,
  children,
  onClick,
  type = "button",
  disabled,
  ref,
  ...rest
}: ButtonProps) {
  function handleClick(event: MouseEvent<HTMLButtonElement>) {
    if (loading) {
      event.preventDefault();
      return;
    }
    onClick?.(event);
  }
  return (
    <button
      ref={ref}
      type={type}
      disabled={disabled}
      aria-busy={loading || undefined}
      aria-disabled={loading || undefined}
      onClick={handleClick}
      className={cn(
        "transition-base inline-flex cursor-pointer items-center justify-center gap-2 rounded-field font-semibold select-none",
        "disabled:cursor-not-allowed disabled:opacity-60 aria-disabled:cursor-wait aria-disabled:opacity-80",
        variants[variant],
        sizes[size],
        className,
      )}
      {...rest}
    >
      {loading ? <Spinner /> : null}
      {children}
      {loading ? (
        <span role="status" className="sr-only">
          {messages.common.sending}
        </span>
      ) : null}
    </button>
  );
}
