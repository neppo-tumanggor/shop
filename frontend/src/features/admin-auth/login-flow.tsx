"use client";

import { Eye, EyeOff } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type SyntheticEvent } from "react";

import { Button, Input } from "@/components/ui";
import { adminEnroll, adminLogin, adminTotp, type EnrollResponse } from "@/lib/api/admin";
import type { ApiProblem } from "@/lib/api/problem";
import { useApiForm } from "@/lib/hooks/use-api-form";
import { messages } from "@/lib/messages";
import { CHANGE_PASSWORD_PATH, useAdminSession } from "@/lib/session";
import { firstErrors, loginSchema, totpSchema } from "@/lib/validation";

import { OtpInput } from "./otp-input";
import { LazyQr } from "./qr-loader";
import { SecretCopy } from "./secret-copy";

type Step = "credentials" | "totp" | "enroll";

/** Batas percobaan kode dan umur Challenge di sisi klien (backend tidak membedakan penyebabnya). */
export const MAX_CODE_FAILURES = 5;
export const CHALLENGE_TTL_MS = 5 * 60 * 1000;

/**
 * Alur masuk admin pada satu halaman: email + kata sandi → kode TOTP atau pendaftaran 2FA →
 * masuk. `mfa_token` hanya disimpan di state komponen (R8.1).
 */
export function LoginFlow({ next, expired = false }: { next: string; expired?: boolean }) {
  const router = useRouter();
  const session = useAdminSession();
  const [step, setStep] = useState<Step>("credentials");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [code, setCode] = useState("");
  const [mfaToken, setMfaToken] = useState("");
  const [enroll, setEnroll] = useState<EnrollResponse | null>(null);
  const [notice, setNotice] = useState<string | null>(
    expired ? messages.auth.sessionExpired : null,
  );
  const [localErrors, setLocalErrors] = useState<Record<string, string>>({});
  const [enrollProblem, setEnrollProblem] = useState<ApiProblem | null>(null);
  const failures = useRef(0);
  const startedAt = useRef(0);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const firstField = useRef<HTMLInputElement>(null);
  const form = useApiForm(["email", "password", "code"]);

  // Fokus ke judul saat langkah berganti agar pembaca layar mengumumkannya; lalu ke kolom pertama.
  useEffect(() => {
    headingRef.current?.focus();
  }, [step]);

  function backToCredentials(message: string) {
    setStep("credentials");
    setMfaToken("");
    setEnroll(null);
    setCode("");
    setPassword("");
    setNotice(message);
    failures.current = 0;
    form.clear();
  }

  async function loadEnroll(token: string) {
    setEnrollProblem(null);
    const result = await adminEnroll(token);
    if (result.problem) setEnrollProblem(result.problem);
    else setEnroll(result.data);
  }

  async function submitCredentials(event: SyntheticEvent) {
    event.preventDefault();
    if (form.blocked) return;
    const parsed = loginSchema.safeParse({ email, password });
    if (!parsed.success) {
      setLocalErrors(firstErrors(parsed.error));
      return;
    }
    setLocalErrors({});
    setNotice(null);
    const result = await form.run(() => adminLogin({ email: parsed.data.email, password }));
    if (!result) return;
    if (result.problem) return;
    const { mfa_token: token, totp_enrolled: enrolled } = result.data;
    setMfaToken(token);
    setPassword("");
    startedAt.current = Date.now();
    failures.current = 0;
    if (enrolled) {
      setStep("totp");
    } else {
      setStep("enroll");
      void loadEnroll(token);
    }
  }

  async function submitCode(value: string) {
    if (form.blocked) return;
    const parsed = totpSchema.safeParse(value);
    if (!parsed.success) {
      setLocalErrors({ code: messages.auth.codeInvalid });
      return;
    }
    setLocalErrors({});
    if (Date.now() - startedAt.current > CHALLENGE_TTL_MS) {
      backToCredentials(messages.auth.challengeExpired);
      return;
    }
    const result = await form.run(() => adminTotp({ mfa_token: mfaToken, code: parsed.data }));
    if (!result) return;
    if (result.problem) {
      if (result.problem.status === 401) {
        failures.current += 1;
        setCode("");
        if (failures.current >= MAX_CODE_FAILURES || result.problem.code !== "AUTH_INVALID_CODE") {
          backToCredentials(messages.auth.challengeExpired);
        }
      }
      return;
    }
    const problem = await session.signIn(result.data);
    if (problem) return;
    router.replace(result.data.principal.must_change_password ? CHANGE_PASSWORD_PATH : next);
  }

  const showTotpError = form.problem?.status === 401 && step !== "credentials";
  const codeError =
    localErrors.code ??
    form.fieldErrors.code ??
    (showTotpError ? messages.auth.totpInvalid : undefined);
  const blockedLabel = form.retryIn > 0 ? messages.common.waitSeconds(form.retryIn) : null;
  const generalErrors =
    step === "credentials" && form.problem?.status === 401
      ? [messages.auth.invalidCredentials]
      : showTotpError
        ? []
        : form.formErrors;

  return (
    <div className="mx-auto w-full max-w-md rounded-card border border-border bg-bg p-6 shadow-sm">
      <h1 ref={headingRef} tabIndex={-1} className="mb-4 text-2xl font-bold outline-none">
        {step === "credentials"
          ? messages.auth.loginTitle
          : step === "totp"
            ? messages.auth.totpTitle
            : messages.auth.enrollTitle}
      </h1>

      {notice ? (
        <p role="status" className="mb-4 rounded-field bg-surface p-3 text-sm">
          {notice}
        </p>
      ) : null}
      {generalErrors.length > 0 ? (
        <div
          role="alert"
          className="mb-4 rounded-field border border-danger/40 bg-surface p-3 text-sm font-medium text-danger"
        >
          {generalErrors.map((text) => (
            <p key={text}>{text}</p>
          ))}
        </div>
      ) : null}
      {blockedLabel ? (
        <p role="status" aria-live="polite" className="mb-4 text-sm text-text-muted">
          {form.retryIn % 10 === 0 || form.retryIn <= 1
            ? blockedLabel
            : messages.errors.tooManyRequests}
        </p>
      ) : null}

      {step === "credentials" ? (
        <form
          onSubmit={(event) => {
            void submitCredentials(event);
          }}
          noValidate
          className="flex flex-col gap-4"
        >
          <Input
            ref={firstField}
            name="email"
            type="email"
            label={messages.auth.email}
            autoComplete="username"
            autoFocus
            value={email}
            error={localErrors.email ?? form.fieldErrors.email}
            onChange={(event) => {
              setEmail(event.target.value);
            }}
          />
          <Input
            name="password"
            type={showPassword ? "text" : "password"}
            label={messages.auth.password}
            autoComplete="current-password"
            value={password}
            error={localErrors.password ?? form.fieldErrors.password}
            onChange={(event) => {
              setPassword(event.target.value);
            }}
            trailing={
              <Button
                variant="ghost"
                size="sm"
                aria-label={showPassword ? messages.common.hide : messages.common.show}
                aria-pressed={showPassword}
                onClick={() => {
                  setShowPassword((value) => !value);
                }}
              >
                {showPassword ? (
                  <EyeOff aria-hidden="true" className="size-5" />
                ) : (
                  <Eye aria-hidden="true" className="size-5" />
                )}
              </Button>
            }
          />
          <Button type="submit" loading={form.submitting} disabled={form.retryIn > 0}>
            {blockedLabel ?? messages.auth.continue}
          </Button>
        </form>
      ) : (
        <div className="flex flex-col gap-4">
          <p className="text-text-muted">
            {step === "totp" ? messages.auth.totpHelp : messages.auth.enrollHelp}
          </p>
          {step === "enroll" ? (
            enroll ? (
              <div className="flex flex-col items-center gap-3">
                <LazyQr value={enroll.otpauth_uri} />
                <SecretCopy secret={enroll.secret} />
              </div>
            ) : enrollProblem ? (
              <div role="alert" className="flex flex-col gap-2 text-sm">
                <p className="font-medium text-danger">{messages.auth.enrollFailed}</p>
                <Button
                  variant="outline"
                  onClick={() => {
                    void loadEnroll(mfaToken);
                  }}
                >
                  {messages.common.retry}
                </Button>
              </div>
            ) : (
              <p role="status" className="text-text-muted">
                {messages.auth.enrollLoading}
              </p>
            )
          ) : null}
          <form
            onSubmit={(event) => {
              event.preventDefault();
              void submitCode(code);
            }}
            noValidate
            className="flex flex-col gap-4"
          >
            <OtpInput
              value={code}
              onChange={setCode}
              onComplete={(value) => {
                void submitCode(value);
              }}
              label={messages.auth.totpLabel}
              error={codeError}
              disabled={step === "enroll" && !enroll && !enrollProblem}
              inputRef={firstField}
            />
            <Button type="submit" loading={form.submitting} disabled={form.retryIn > 0}>
              {blockedLabel ?? (step === "totp" ? messages.auth.signIn : messages.auth.verify)}
            </Button>
          </form>
          <Button
            variant="ghost"
            onClick={() => {
              backToCredentials("");
              setNotice(null);
            }}
          >
            {messages.common.back}
          </Button>
        </div>
      )}
    </div>
  );
}
