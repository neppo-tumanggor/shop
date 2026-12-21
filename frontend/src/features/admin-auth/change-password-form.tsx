"use client";

import { useRouter } from "next/navigation";
import { useState, type SyntheticEvent } from "react";

import { Button, Input, useToast } from "@/components/ui";
import { adminChangePassword } from "@/lib/api/admin";
import { useApiForm } from "@/lib/hooks/use-api-form";
import { messages } from "@/lib/messages";
import { useAdminSession } from "@/lib/session";
import { changePasswordSchema, firstErrors } from "@/lib/validation";

/**
 * Formulir ganti kata sandi (wajib atau sukarela): kata sandi saat ini, baru, dan ulangi dengan
 * validasi instan; mengirim `POST /admin/me/password` (R8.6).
 */
export function ChangePasswordForm() {
  const router = useRouter();
  const session = useAdminSession();
  const toast = useToast();
  const form = useApiForm(["current_password", "new_password"]);
  const [values, setValues] = useState({
    currentPassword: "",
    newPassword: "",
    repeatPassword: "",
  });
  const [touched, setTouched] = useState(false);

  const parsed = changePasswordSchema.safeParse(values);
  const local = parsed.success ? {} : firstErrors(parsed.error);
  const shown = (key: string): string | undefined => (touched ? local[key] : undefined);
  const liveNew = values.newPassword.length > 0 ? local.newPassword : undefined;

  async function submit(event: SyntheticEvent) {
    event.preventDefault();
    if (form.blocked) return;
    setTouched(true);
    if (!parsed.success) return;
    const result = await form.run(() =>
      adminChangePassword({
        current_password: parsed.data.currentPassword,
        new_password: parsed.data.newPassword,
      }),
    );
    if (!result || result.problem) return;
    session.passwordChanged();
    toast.show({ message: messages.auth.passwordChanged });
    router.replace("/admin");
  }

  const blockedLabel = form.retryIn > 0 ? messages.common.waitSeconds(form.retryIn) : null;
  const set = (key: keyof typeof values) => (event: { target: { value: string } }) => {
    setValues((current) => ({ ...current, [key]: event.target.value }));
  };

  return (
    <div className="mx-auto w-full max-w-md rounded-card border border-border bg-bg p-6 shadow-sm">
      <h1 className="mb-2 text-2xl font-bold">{messages.auth.changeTitle}</h1>
      <p className="mb-4 text-text-muted">
        {session.status === "ready" && session.mustChangePassword
          ? messages.shell.mustChange
          : messages.auth.changeHelp}
      </p>
      {form.formErrors.length > 0 ? (
        <div
          role="alert"
          className="mb-4 rounded-field border border-danger/40 bg-surface p-3 text-sm font-medium text-danger"
        >
          {form.formErrors.map((text) => (
            <p key={text}>{text}</p>
          ))}
        </div>
      ) : null}
      <form
        onSubmit={(event) => {
          void submit(event);
        }}
        noValidate
        className="flex flex-col gap-4"
      >
        <Input
          name="current_password"
          type="password"
          label={messages.auth.currentPassword}
          autoComplete="current-password"
          value={values.currentPassword}
          error={shown("currentPassword") ?? form.fieldErrors.current_password}
          onChange={set("currentPassword")}
        />
        <Input
          name="new_password"
          type="password"
          label={messages.auth.newPassword}
          description={messages.auth.passwordHint}
          autoComplete="new-password"
          value={values.newPassword}
          error={liveNew ?? form.fieldErrors.new_password}
          onChange={set("newPassword")}
        />
        <Input
          name="repeat_password"
          type="password"
          label={messages.auth.repeatPassword}
          autoComplete="new-password"
          value={values.repeatPassword}
          error={shown("repeatPassword")}
          onChange={set("repeatPassword")}
        />
        <Button type="submit" loading={form.submitting} disabled={form.retryIn > 0}>
          {blockedLabel ?? messages.auth.saveNewPassword}
        </Button>
      </form>
    </div>
  );
}
