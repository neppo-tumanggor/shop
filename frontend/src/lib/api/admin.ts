import { api, call } from "./client";
import type { components } from "./schema";

export type LoginRequest = components["schemas"]["LoginRequest"];
export type LoginResponse = components["schemas"]["LoginResponse"];
export type TotpRequest = components["schemas"]["TotpRequest"];
export type EnrollResponse = components["schemas"]["EnrollResponse"];
export type SignedInResponse = components["schemas"]["SignedInResponse"];
export type PrincipalView = components["schemas"]["PrincipalView"];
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
