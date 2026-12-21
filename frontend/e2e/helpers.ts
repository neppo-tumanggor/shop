import { spawnSync } from "node:child_process";
import { createHmac, randomBytes } from "node:crypto";
import { resolve } from "node:path";

import type { APIRequestContext } from "@playwright/test";

/** Kata sandi sementara yang dipakai Pemilik baru (harus diganti saat masuk pertama). */
export const INITIAL_PASSWORD = "kata-sandi-awal-yang-panjang-1";
/** Kata sandi baru yang dipilih saat penggantian wajib. */
export const NEW_PASSWORD = "kata sandi baru yang lebih panjang 2";

const STEP_SECONDS = 30;
const BASE32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

function base32Decode(input: string): Buffer {
  let bits = "";
  for (const char of input.replace(/=+$/, "").toUpperCase()) {
    const value = BASE32.indexOf(char);
    if (value < 0) throw new Error("rahasia base32 tidak sah");
    bits += value.toString(2).padStart(5, "0");
  }
  const bytes: number[] = [];
  for (let i = 0; i + 8 <= bits.length; i += 8)
    bytes.push(Number.parseInt(bits.slice(i, i + 8), 2));
  return Buffer.from(bytes);
}

/** Kode TOTP RFC 6238 (SHA-1, 6 digit) untuk `step`; implementasi sendiri agar uji tidak sirkular. */
export function totpAt(secretBase32: string, step: number): string {
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(step));
  const digest = createHmac("sha1", base32Decode(secretBase32)).update(counter).digest();
  const offset = (digest[digest.length - 1] ?? 0) & 0x0f;
  const binary =
    (((digest[offset] ?? 0) & 0x7f) << 24) |
    (((digest[offset + 1] ?? 0) & 0xff) << 16) |
    (((digest[offset + 2] ?? 0) & 0xff) << 8) |
    ((digest[offset + 3] ?? 0) & 0xff);
  return (binary % 1_000_000).toString().padStart(6, "0");
}

const lastStep = new Map<string, number>();

/**
 * Kode TOTP berikutnya yang pasti diterima: API menolak langkah yang sudah dipakai dan hanya
 * menerima selisih ±1 langkah, jadi pilih langkah terkecil yang lebih baru dari yang terakhir
 * dipakai; bila sudah melewati jendela, tunggu pergantian langkah.
 */
export async function nextTotp(secret: string): Promise<string> {
  for (;;) {
    const center = Math.floor(Date.now() / 1000 / STEP_SECONDS);
    const step = Math.max((lastStep.get(secret) ?? -1) + 1, center - 1);
    if (step <= center + 1) {
      lastStep.set(secret, step);
      return totpAt(secret, step);
    }
    const wait = (center + 1) * STEP_SECONDS * 1000 - Date.now() + 250;
    await new Promise((r) => setTimeout(r, wait));
  }
}

/** Email unik per pemanggilan agar uji tidak saling bergantung. */
export function uniqueEmail(prefix: string): string {
  return `${prefix}-${randomBytes(4).toString("hex")}@e2e.test`;
}

/** Membuat Pemilik lewat `app-cli create-owner`; kata sandi dikirim lewat stdin, bukan argumen. */
export function createOwner(email: string, password: string = INITIAL_PASSWORD): void {
  const bin = process.env.APP_CLI_BIN ?? resolve(process.cwd(), "../backend/target/debug/app-cli");
  const result = spawnSync(
    bin,
    ["create-owner", "--email", email, "--name", "Pemilik Uji", "--force"],
    {
      input: `${password}\n`,
      encoding: "utf8",
      env: process.env,
    },
  );
  if (result.status !== 0) throw new Error(`app-cli gagal: ${result.stderr}`);
}

/** Pemilik yang sudah mendaftarkan 2FA dan mengganti kata sandi, siap dipakai uji. */
export type ProvisionedOwner = { email: string; password: string; secret: string };

/** Menyiapkan Pemilik lewat API (login, daftar 2FA, ganti kata sandi) tanpa UI. */
export async function provisionOwner(
  request: APIRequestContext,
  prefix = "owner",
): Promise<ProvisionedOwner> {
  const email = uniqueEmail(prefix);
  createOwner(email);
  const login = await request.post("/api/v1/admin/auth/login", {
    data: { email, password: INITIAL_PASSWORD },
  });
  if (!login.ok()) throw new Error(`login gagal: ${String(login.status())} ${await login.text()}`);
  const { mfa_token: mfaToken } = (await login.json()) as { mfa_token: string };
  const enroll = await request.post("/api/v1/admin/auth/totp/enroll", {
    data: { mfa_token: mfaToken },
  });
  if (!enroll.ok())
    throw new Error(`enroll gagal: ${String(enroll.status())} ${await enroll.text()}`);
  const { secret } = (await enroll.json()) as { secret: string };
  const signed = await request.post("/api/v1/admin/auth/totp", {
    data: { mfa_token: mfaToken, code: await nextTotp(secret) },
  });
  if (!signed.ok())
    throw new Error(`totp gagal: ${String(signed.status())} ${await signed.text()}`);
  const { csrf_token: csrf } = (await signed.json()) as { csrf_token: string };
  const changed = await request.post("/api/v1/admin/me/password", {
    headers: { "X-CSRF-Token": csrf },
    data: { current_password: INITIAL_PASSWORD, new_password: NEW_PASSWORD },
  });
  if (changed.status() !== 204)
    throw new Error(`ganti kata sandi gagal: ${String(changed.status())}`);
  return { email, password: NEW_PASSWORD, secret };
}
