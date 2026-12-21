import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ApiProblem, Result } from "@/lib/api/problem";
import type { MeResponse } from "@/lib/session/me";
import { nav, navigationModule } from "@/test/next-mocks";
import { checkA11y } from "@/test/render";

vi.mock("next/navigation", () => navigationModule());
vi.mock("next/dynamic", () => ({
  default: () => {
    const Stub = ({ value }: { value: string }) => <div data-testid="qr">{value}</div>;
    return Stub;
  },
}));
const api = {
  adminLogin: vi.fn<(b: unknown) => Promise<Result<unknown>>>(),
  adminEnroll: vi.fn<(t: string) => Promise<Result<unknown>>>(),
  adminTotp: vi.fn<(b: unknown) => Promise<Result<unknown>>>(),
  adminChangePassword: vi.fn<(b: unknown) => Promise<Result<unknown>>>(),
  adminLogout: vi.fn<() => Promise<Result<unknown>>>(),
};
vi.mock("@/lib/api/admin", () => ({
  adminLogin: (b: unknown) => api.adminLogin(b),
  adminEnroll: (t: string) => api.adminEnroll(t),
  adminTotp: (b: unknown) => api.adminTotp(b),
  adminChangePassword: (b: unknown) => api.adminChangePassword(b),
  adminLogout: () => api.adminLogout(),
}));
const fetchMe = vi.fn<() => Promise<Result<MeResponse>>>();
vi.mock("@/lib/session/me", () => ({ fetchMe: () => fetchMe() }));

const { LoginFlow, MAX_CODE_FAILURES } = await import("./login-flow").then((m) => ({ ...m }));
const { ChangePasswordForm } = await import("./change-password-form");
const { AdminSessionProvider } = await import("@/lib/session");
const { ToastProvider } = await import("@/components/ui");

const problem = (over: Partial<ApiProblem>): { problem: ApiProblem } => ({
  problem: {
    status: 401,
    code: "AUTH_INVALID_CREDENTIALS",
    message: "Email atau kata sandi salah (dari server)",
    fields: [],
    ...over,
  },
});
const principal = {
  id: "1",
  name: "Siti",
  email: "s@t.co",
  role: "owner",
  must_change_password: false,
};
const me = (over: Partial<MeResponse> = {}): MeResponse => ({
  ...principal,
  permissions: [],
  csrf_token: "c2",
  ...over,
});

function mountLogin(props: { next?: string; expired?: boolean } = {}) {
  return render(
    <AdminSessionProvider>
      <ToastProvider>
        <LoginFlow next={props.next ?? "/admin/pesanan"} expired={props.expired ?? false} />
      </ToastProvider>
    </AdminSessionProvider>,
  );
}

async function fillCredentials(
  user: ReturnType<typeof userEvent.setup>,
  email = "siti@toko.example",
  password = "kata sandi benar 123",
) {
  await user.type(screen.getByLabelText("Email"), email);
  await user.type(screen.getByLabelText("Kata sandi"), password);
  await user.click(screen.getByRole("button", { name: "Lanjutkan" }));
}

beforeEach(() => {
  nav.pathname = "/admin/login";
  nav.replace.mockClear();
  for (const fn of Object.values(api)) fn.mockReset();
  fetchMe.mockReset();
  fetchMe.mockResolvedValue({ data: me() });
});

describe("LoginFlow (TC-107)", () => {
  it("has_two_steps_on_the_same_page_and_signs_in_with_three_fields", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    api.adminTotp.mockResolvedValue({ data: { principal, csrf_token: "c1" } });
    const user = userEvent.setup();
    mountLogin();
    expect(
      await screen.findByRole("heading", { name: "Masuk ke panel admin" }),
    ).toBeInTheDocument();
    await fillCredentials(user);
    expect(api.adminLogin).toHaveBeenCalledWith({
      email: "siti@toko.example",
      password: "kata sandi benar 123",
    });
    expect(await screen.findByRole("heading", { name: "Masukkan kode 2FA" })).toBeInTheDocument();
    expect(api.adminEnroll).not.toHaveBeenCalled();
    await user.type(screen.getByLabelText("Kode 6 digit"), "123456");
    await waitFor(() => {
      expect(api.adminTotp).toHaveBeenCalledWith({ mfa_token: "tok", code: "123456" });
    });
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/pesanan");
    });
    expect(fetchMe).toHaveBeenCalledTimes(1);
  });

  it("sets_one_time_code_numeric_and_password_manager_attributes", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    const user = userEvent.setup();
    mountLogin();
    expect(screen.getByLabelText("Email")).toHaveAttribute("autocomplete", "username");
    expect(screen.getByLabelText("Kata sandi")).toHaveAttribute("autocomplete", "current-password");
    await fillCredentials(user);
    const code = await screen.findByLabelText("Kode 6 digit");
    expect(code).toHaveAttribute("autocomplete", "one-time-code");
    expect(code).toHaveAttribute("inputmode", "numeric");
    expect(code).toHaveAttribute("maxlength", "6");
  });

  it("can_show_and_hide_the_password", async () => {
    const user = userEvent.setup();
    mountLogin();
    const field = screen.getByLabelText("Kata sandi");
    expect(field).toHaveAttribute("type", "password");
    await user.click(screen.getByRole("button", { name: "Tampilkan" }));
    expect(field).toHaveAttribute("type", "text");
    await user.click(screen.getByRole("button", { name: "Sembunyikan" }));
    expect(field).toHaveAttribute("type", "password");
  });

  it("auto_submits_when_a_six_digit_code_is_pasted_and_strips_non_digits", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    api.adminTotp.mockResolvedValue({ data: { principal, csrf_token: "c1" } });
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    const code = await screen.findByLabelText("Kode 6 digit");
    await user.click(code);
    await user.paste("123 456");
    await waitFor(() => {
      expect(api.adminTotp).toHaveBeenCalledWith({ mfa_token: "tok", code: "123456" });
    });
  });

  it("filters_non_digits_while_typing_and_does_not_submit_early", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    const code = await screen.findByLabelText("Kode 6 digit");
    await user.type(code, "12ab34");
    expect(code).toHaveValue("1234");
    expect(api.adminTotp).not.toHaveBeenCalled();
  });

  it("shows_enrollment_with_qr_secret_and_copy_when_2fa_is_not_enrolled", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: false, must_change_password: true },
    });
    api.adminEnroll.mockResolvedValue({
      data: {
        secret: "JBSWY3DPEHPK3PXP",
        otpauth_uri: "otpauth://totp/Toko:a?secret=JBSWY3DPEHPK3PXP",
      },
    });
    const user = userEvent.setup();
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    mountLogin();
    await fillCredentials(user);
    expect(
      await screen.findByRole("heading", { name: "Aktifkan verifikasi dua langkah" }),
    ).toBeInTheDocument();
    expect(api.adminEnroll).toHaveBeenCalledWith("tok");
    expect(await screen.findByTestId("qr")).toHaveTextContent(
      "otpauth://totp/Toko:a?secret=JBSWY3DPEHPK3PXP",
    );
    expect(screen.getByText("JBSW Y3DP EHPK 3PXP")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salin" }));
    expect(writeText).toHaveBeenCalledWith("JBSWY3DPEHPK3PXP");
    expect(await screen.findByRole("button", { name: "Tersalin" })).toBeInTheDocument();
  });

  it("keeps_the_secret_usable_when_the_qr_cannot_render_and_allows_retrying_enrollment", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: false, must_change_password: false },
    });
    api.adminEnroll
      .mockResolvedValueOnce(problem({ status: 500, code: "INTERNAL_ERROR" }))
      .mockResolvedValueOnce({ data: { secret: "AAAA", otpauth_uri: "otpauth://x" } });
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    expect(await screen.findByText("Kunci 2FA tidak dapat dibuat. Coba lagi.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Coba lagi" }));
    expect(await screen.findByText("AAAA")).toBeInTheDocument();
  });

  it("goes_to_change_password_when_required_after_sign_in", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: true },
    });
    api.adminTotp.mockResolvedValue({
      data: { principal: { ...principal, must_change_password: true }, csrf_token: "c1" },
    });
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    await user.type(await screen.findByLabelText("Kode 6 digit"), "654321");
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/ganti-kata-sandi");
    });
  });

  it("shows_one_uniform_message_for_wrong_credentials_whatever_the_server_says", async () => {
    api.adminLogin.mockResolvedValue(
      problem({ code: "AUTH_INVALID_CREDENTIALS", message: "Email tidak terdaftar" }),
    );
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user, "tidak@ada.co", "salah salah salah");
    expect(await screen.findByRole("alert")).toHaveTextContent("Email atau kata sandi salah.");
    expect(screen.queryByText(/tidak terdaftar/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Email")).toHaveValue("tidak@ada.co");
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("validates_locally_without_calling_the_api", async () => {
    const user = userEvent.setup();
    mountLogin();
    await user.click(screen.getByRole("button", { name: "Lanjutkan" }));
    expect(await screen.findByText("Email wajib diisi.")).toBeInTheDocument();
    expect(screen.getByText("Kata sandi wajib diisi.")).toBeInTheDocument();
    expect(api.adminLogin).not.toHaveBeenCalled();
  });

  it("marks_invalid_fields_with_aria", async () => {
    const user = userEvent.setup();
    mountLogin();
    await user.type(screen.getByLabelText("Email"), "bukan-email");
    await user.type(screen.getByLabelText("Kata sandi"), "x");
    await user.click(screen.getByRole("button", { name: "Lanjutkan" }));
    expect(await screen.findByText("Masukkan alamat email yang sah.")).toBeInTheDocument();
    expect(screen.getByLabelText("Email")).toHaveAttribute("aria-invalid", "true");
  });

  it("clears_the_code_and_explains_a_wrong_code_then_returns_to_step_1_after_five_failures_keeping_the_email", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    api.adminTotp.mockResolvedValue(problem({ code: "AUTH_INVALID_CODE" }));
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user, "siti@toko.example");
    for (let i = 1; i <= MAX_CODE_FAILURES; i += 1) {
      const code = await screen.findByLabelText("Kode 6 digit");
      await user.type(code, String(100000 + i));
      if (i < MAX_CODE_FAILURES) {
        expect(
          await screen.findByText("Kode salah atau sudah kedaluwarsa. Coba kode yang baru."),
        ).toBeInTheDocument();
        await waitFor(() => {
          expect(screen.getByLabelText("Kode 6 digit")).toHaveValue("");
        });
      }
    }
    expect(
      await screen.findByRole("heading", { name: "Masuk ke panel admin" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Waktu verifikasi habis. Masukkan email dan kata sandi lagi."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Email")).toHaveValue("siti@toko.example");
    expect(api.adminTotp).toHaveBeenCalledTimes(MAX_CODE_FAILURES);
  });

  it("returns_to_step_1_immediately_when_the_token_is_dead_for_another_reason", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "tok", totp_enrolled: true, must_change_password: false },
    });
    api.adminTotp.mockResolvedValue(problem({ code: "AUTH_REQUIRED" }));
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    await user.type(await screen.findByLabelText("Kode 6 digit"), "111111");
    expect(
      await screen.findByText("Waktu verifikasi habis. Masukkan email dan kata sandi lagi."),
    ).toBeInTheDocument();
  });

  it("disables_submit_with_a_countdown_on_429", async () => {
    api.adminLogin.mockResolvedValue(
      problem({
        status: 429,
        code: "AUTH_TOO_MANY_ATTEMPTS",
        retryAfterSeconds: 30,
        message: "Terlalu banyak",
      }),
    );
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    const button = await screen.findByRole("button", { name: "Coba lagi dalam 30 detik" });
    expect(button).toBeDisabled();
    await user.click(button);
    expect(api.adminLogin).toHaveBeenCalledTimes(1);
  });

  it("shows_the_expired_session_notice", () => {
    mountLogin({ expired: true });
    expect(screen.getByRole("status")).toHaveTextContent("Sesi berakhir. Silakan masuk kembali.");
  });

  it("does_not_send_two_login_requests_while_the_first_is_pending", async () => {
    let release: (r: Result<unknown>) => void = () => undefined;
    api.adminLogin.mockImplementation(() => new Promise((r) => (release = r)));
    const user = userEvent.setup();
    mountLogin();
    await user.type(screen.getByLabelText("Email"), "a@b.co");
    await user.type(screen.getByLabelText("Kata sandi"), "x");
    const button = screen.getByRole("button", { name: "Lanjutkan" });
    await user.click(button);
    await user.click(button);
    await user.keyboard("{Enter}");
    expect(api.adminLogin).toHaveBeenCalledTimes(1);
    await act(async () => {
      release({ problem: problem({}).problem });
      await Promise.resolve();
    });
  });

  it("never_puts_the_mfa_token_or_password_in_the_url_or_storage", async () => {
    api.adminLogin.mockResolvedValue({
      data: { mfa_token: "mfa-secret-xyz", totp_enrolled: true, must_change_password: false },
    });
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const user = userEvent.setup();
    mountLogin();
    await fillCredentials(user);
    await screen.findByLabelText("Kode 6 digit");
    expect(setItem).not.toHaveBeenCalled();
    expect(document.cookie).not.toContain("mfa-secret-xyz");
    expect(window.location.href).not.toContain("mfa-secret-xyz");
  });
});

function mountChange() {
  fetchMe.mockResolvedValue({ data: me({ must_change_password: true }) });
  nav.pathname = "/admin/ganti-kata-sandi";
  return render(
    <AdminSessionProvider>
      <ToastProvider>
        <ChangePasswordForm />
      </ToastProvider>
    </AdminSessionProvider>,
  );
}

describe("ChangePasswordForm", () => {
  it("validates_length_instantly_and_blocks_submission", async () => {
    const user = userEvent.setup();
    mountChange();
    await user.type(screen.getByLabelText("Kata sandi baru"), "pendek");
    expect(screen.getByText("Kata sandi minimal 12 karakter.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Kata sandi saat ini"), "lama");
    await user.click(screen.getByRole("button", { name: "Simpan kata sandi" }));
    expect(api.adminChangePassword).not.toHaveBeenCalled();
  });

  it("requires_matching_repeat", async () => {
    const user = userEvent.setup();
    mountChange();
    await user.type(screen.getByLabelText("Kata sandi saat ini"), "lama");
    await user.type(screen.getByLabelText("Kata sandi baru"), "kata sandi baru panjang");
    await user.type(screen.getByLabelText("Ulangi kata sandi baru"), "beda");
    await user.click(screen.getByRole("button", { name: "Simpan kata sandi" }));
    expect(await screen.findByText("Kata sandi tidak sama.")).toBeInTheDocument();
  });

  it("submits_clears_the_must_change_flag_toasts_and_goes_to_the_dashboard", async () => {
    api.adminChangePassword.mockResolvedValue({ data: undefined });
    const user = userEvent.setup();
    mountChange();
    await user.type(screen.getByLabelText("Kata sandi saat ini"), "lama");
    await user.type(screen.getByLabelText("Kata sandi baru"), "kata sandi baru panjang");
    await user.type(screen.getByLabelText("Ulangi kata sandi baru"), "kata sandi baru panjang");
    await user.click(screen.getByRole("button", { name: "Simpan kata sandi" }));
    await waitFor(() => {
      expect(api.adminChangePassword).toHaveBeenCalledWith({
        current_password: "lama",
        new_password: "kata sandi baru panjang",
      });
    });
    expect(await screen.findByText("Kata sandi diperbarui")).toBeInTheDocument();
    expect(nav.replace).toHaveBeenCalledWith("/admin");
    expect(fetchMe).toHaveBeenCalledTimes(1);
  });

  it("maps_backend_field_errors_and_keeps_the_typed_values", async () => {
    api.adminChangePassword.mockResolvedValue(
      problem({
        status: 422,
        code: "PASSWORD_WEAK",
        message: "Lemah",
        fields: [
          { field: "new_password", code: "TOO_COMMON" },
          { field: "mystery", code: "TOO_LONG" },
        ],
      }),
    );
    const user = userEvent.setup();
    mountChange();
    await user.type(screen.getByLabelText("Kata sandi saat ini"), "lama");
    await user.type(screen.getByLabelText("Kata sandi baru"), "passwordpassword1");
    await user.type(screen.getByLabelText("Ulangi kata sandi baru"), "passwordpassword1");
    await user.click(screen.getByRole("button", { name: "Simpan kata sandi" }));
    expect(
      await screen.findByText("Terlalu umum dipakai; pilih yang lebih unik"),
    ).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Terlalu panjang");
    expect(screen.getByLabelText("Kata sandi baru")).toHaveValue("passwordpassword1");
    expect(screen.getByLabelText("Kata sandi saat ini")).toHaveValue("lama");
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("shows_the_mandatory_notice_when_the_change_is_required", async () => {
    mountChange();
    expect(
      await screen.findByText("Anda wajib mengganti kata sandi sebelum melanjutkan."),
    ).toBeInTheDocument();
  });
});
