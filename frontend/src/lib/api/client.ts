import createClient, { type Middleware } from "openapi-fetch";

import { getCsrfToken, needsCsrf, refreshCsrfToken } from "./csrf";
import { networkProblem, toProblem, type ApiProblem, type Result } from "./problem";
import type { paths } from "./schema";

/** Pangkal jalur API pada origin yang sama. */
export const API_BASE = "/api/v1";

type ProblemListener = (problem: ApiProblem) => void;
const listeners = new Set<ProblemListener>();

/** Berlangganan semua `ApiProblem` dari pembungkus; mengembalikan fungsi berhenti. */
export function onProblem(listener: ProblemListener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Middleware CSRF: header hanya pada metode pengubah dan hanya bila token terpasang. */
export const csrfMiddleware: Middleware = {
  onRequest({ request }) {
    const token = getCsrfToken();
    if (token && needsCsrf(request.method)) request.headers.set("X-CSRF-Token", token);
    return request;
  },
};

/** Membuat klien bertipe; `fetchImpl` dapat disuntikkan untuk uji. */
export function createApiClient(options?: { baseUrl?: string; fetchImpl?: typeof fetch }) {
  const client = createClient<paths>({
    baseUrl: options?.baseUrl ?? API_BASE,
    credentials: "same-origin",
    ...(options?.fetchImpl ? { fetch: options.fetchImpl } : {}),
  });
  client.use(csrfMiddleware);
  return client;
}

/** Klien bersama untuk peramban. */
export const api = createApiClient();

type RawResult<T> = { data?: T; error?: unknown; response: Response };

/**
 * Membungkus pemanggilan `openapi-fetch` menjadi `Result<T>`: tidak melempar untuk status
 * 4xx/5xx maupun kegagalan jaringan (`NETWORK_ERROR`). Setiap problem juga diumumkan ke `onProblem`.
 */
export async function call<T>(run: () => Promise<RawResult<T>>): Promise<Result<T>> {
  let result = await attempt(run);
  // CSRF_INVALID: ambil token baru satu kali lalu ulangi permintaan sekali (R7.2).
  if (result.problem?.code === "CSRF_INVALID" && (await refreshCsrfToken())) {
    result = await attempt(run);
  }
  if (result.problem) {
    for (const listener of [...listeners]) listener(result.problem);
  }
  return result;
}

async function attempt<T>(run: () => Promise<RawResult<T>>): Promise<Result<T>> {
  try {
    const { data, error, response } = await run();
    if (response.ok) return { data: data as T };
    return { problem: toProblem(response.status, error, response.headers) };
  } catch {
    return { problem: networkProblem() };
  }
}
