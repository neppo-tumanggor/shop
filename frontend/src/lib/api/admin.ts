import { api, call } from "./client";
import type { components } from "./schema";

/** Isian langkah 1 masuk admin. */
export type LoginRequest = components["schemas"]["LoginRequest"];
/** Hasil langkah 1: `mfa_token`, status 2FA, dan kewajiban ganti kata sandi. */
export type LoginResponse = components["schemas"]["LoginResponse"];
/** Isian langkah 2 masuk admin (kode 6 digit). */
export type TotpRequest = components["schemas"]["TotpRequest"];
/** Rahasia dan URI `otpauth://` untuk pendaftaran 2FA. */
export type EnrollResponse = components["schemas"]["EnrollResponse"];
/** Hasil masuk penuh: Principal dan CSRF_Token. */
export type SignedInResponse = components["schemas"]["SignedInResponse"];
/** Admin yang masuk. */
export type PrincipalView = components["schemas"]["PrincipalView"];
/** Isian ganti kata sandi sendiri. */
export type ChangePasswordRequest = components["schemas"]["ChangePasswordRequest"];

/** Langkah 1 masuk admin: email dan kata sandi. */
export const adminLogin = (body: LoginRequest) =>
  call(() => api.POST("/admin/auth/login", { body }));

/** Langkah 2 masuk admin: kode TOTP; sukses memasang cookie sesi. */
export const adminTotp = (body: TotpRequest) => call(() => api.POST("/admin/auth/totp", { body }));

/** Membuat rahasia 2FA baru untuk akun yang belum mendaftar. */
export const adminEnroll = (mfaToken: string) =>
  call(() => api.POST("/admin/auth/totp/enroll", { body: { mfa_token: mfaToken } }));

/** Mengganti kata sandi sendiri. */
export const adminChangePassword = (body: ChangePasswordRequest) =>
  call(() => api.POST("/admin/me/password", { body }));

/** Keluar: menghapus sesi di server. */
export const adminLogout = () => call(() => api.POST("/admin/auth/logout"));
