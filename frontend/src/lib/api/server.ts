import "server-only";

import { getServerEnv } from "@/lib/env";

import { networkProblem, toProblem, type Result } from "./problem";

/** Opsi pemanggilan dari Server Component. */
export type ApiGetOptions = {
  revalidate?: number | false;
  tags?: string[];
  requestId?: string;
  fetchImpl?: typeof fetch;
};

/** Batas waktu pemanggilan server ke API (R4.5). */
export const SERVER_TIMEOUT_MS = 3000;

/**
 * GET dari Server Component ke `API_INTERNAL_URL` dengan batas waktu 3 detik.
 * Meneruskan `X-Request-Id` bila ada dan menerima opsi cache per panggilan.
 */
export async function apiGet<T>(path: string, opts: ApiGetOptions = {}): Promise<Result<T>> {
  const base = getServerEnv().apiInternalUrl;
  const url = new URL(`/api/v1${path}`, base);
  const headers = new Headers({ Accept: "application/json" });
  if (opts.requestId) headers.set("X-Request-Id", opts.requestId);
  const next: { revalidate?: number | false; tags?: string[] } = {};
  if (opts.revalidate !== undefined) next.revalidate = opts.revalidate;
  if (opts.tags) next.tags = opts.tags;
  try {
    const response = await (opts.fetchImpl ?? fetch)(url, {
      method: "GET",
      headers,
      signal: AbortSignal.timeout(SERVER_TIMEOUT_MS),
      next,
    });
    const body: unknown = await response.json().catch(() => undefined);
    if (response.ok) return { data: body as T };
    return { problem: toProblem(response.status, body, response.headers) };
  } catch {
    return { problem: networkProblem() };
  }
}
