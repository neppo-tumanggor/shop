import { z } from "zod";

import { messages } from "@/lib/messages";

/** Panjang minimum kata sandi dalam titik kode setelah NFKC (sejajar backend). */
export const PASSWORD_MIN = 12;
/** Panjang maksimum kata sandi dalam titik kode setelah NFKC (sejajar backend). */
export const PASSWORD_MAX = 128;

/** Banyak titik kode setelah normalisasi NFKC, sama dengan `chars().count()` di Rust. */
export function passwordLength(text: string): number {
  return Array.from(text.normalize("NFKC")).length;
}

/** Aturan kata sandi baru: 12–128 titik kode setelah NFKC. Hanya bantuan; backend tetap sumber kebenaran. */
export const passwordSchema = z.string().superRefine((value, ctx) => {
  const length = passwordLength(value);
  if (length < PASSWORD_MIN)
    ctx.addIssue({ code: "custom", message: messages.auth.passwordTooShort });
  else if (length > PASSWORD_MAX)
    ctx.addIssue({ code: "custom", message: messages.auth.passwordTooLong });
});

const emailSchema = z
  .string()
  .trim()
  .min(1, messages.auth.emailRequired)
  .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, messages.auth.emailInvalid);

/** Langkah 1 masuk: email sah dan kata sandi tidak kosong. */
export const loginSchema = z.object({
  email: emailSchema,
  password: z.string().min(1, messages.auth.passwordRequired),
});

/** Kode TOTP: tepat 6 digit angka. */
export const totpSchema = z.string().regex(/^\d{6}$/, messages.auth.codeInvalid);

/** Ganti kata sandi: kata sandi saat ini wajib, baru 12–128, dan pengulangan sama. */
export const changePasswordSchema = z
  .object({
    currentPassword: z.string().min(1, messages.auth.passwordRequired),
    newPassword: passwordSchema,
    repeatPassword: z.string(),
  })
  .refine((v) => v.newPassword === v.repeatPassword, {
    path: ["repeatPassword"],
    error: messages.auth.passwordMismatch,
  });

/** Mengubah hasil `safeParse` yang gagal menjadi peta `kolom → pesan pertama`. */
export function firstErrors(error: z.ZodError): Record<string, string> {
  const out: Record<string, string> = {};
  for (const issue of error.issues) {
    const key = issue.path.map(String).join(".");
    out[key] ??= issue.message;
  }
  return out;
}
