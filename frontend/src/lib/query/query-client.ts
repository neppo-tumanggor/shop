import { QueryClient } from "@tanstack/react-query";

import { ApiProblemError } from "@/lib/api/problem";

/** Banyak percobaan ulang untuk kegagalan jaringan atau server (5xx); galat 4xx tidak diulang. */
export const MAX_RETRIES = 2;

/** Aturan ulang: hanya `NETWORK_ERROR` dan 5xx, paling banyak `MAX_RETRIES` kali. */
export function shouldRetry(failureCount: number, error: unknown): boolean {
  if (failureCount >= MAX_RETRIES) return false;
  if (!(error instanceof ApiProblemError)) return false;
  return error.problem.status === 0 || error.problem.status >= 500;
}

/**
 * QueryClient untuk panel admin (Keputusan terbuka 2): data dianggap segar 30 detik, tidak
 * memuat ulang saat jendela difokuskan, dan hanya mengulang kegagalan sementara.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { staleTime: 30_000, refetchOnWindowFocus: false, retry: shouldRetry },
      mutations: { retry: false },
    },
  });
}
