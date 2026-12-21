"use client";

import { useCallback, useRef, useState } from "react";

import { mapFieldErrors, type ApiProblem, type Result } from "@/lib/api/problem";

import { useCountdown } from "./use-countdown";

/** State dan pembantu pengiriman formulir ke API. */
export type ApiForm = {
  /** Benar selama permintaan berjalan. */
  submitting: boolean;
  /** Pesan tingkat formulir (kesalahan umum atau kolom yang tidak dikenal). */
  formErrors: readonly string[];
  /** Pesan per kolom yang dikenal. */
  fieldErrors: Readonly<Record<string, string>>;
  /** Sisa detik hitung mundur 429; tombol kirim dinonaktifkan selama > 0. */
  retryIn: number;
  /** Benar bila pengiriman harus ditolak (sedang mengirim atau menunggu hitung mundur). */
  blocked: boolean;
  /** Masalah terakhir dari API, bila ada. */
  problem: ApiProblem | undefined;
  /** Menjalankan satu permintaan; menolak pengiriman kedua selama yang pertama berjalan. */
  run: <T>(request: () => Promise<Result<T>>) => Promise<Result<T> | undefined>;
  /** Mengosongkan semua pesan kesalahan. */
  clear: () => void;
};

/**
 * Pengelola formulir: menolak pengiriman ganda, memetakan `details.fields` ke kolom
 * (`knownFields`), dan memulai hitung mundur saat 429. Nilai isian dipegang komponen sehingga
 * tidak pernah hilang saat terjadi kesalahan.
 */
export function useApiForm(knownFields: readonly string[]): ApiForm {
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<ApiProblem | undefined>(undefined);
  const [fieldErrors, setFieldErrors] = useState<Readonly<Record<string, string>>>({});
  const [formErrors, setFormErrors] = useState<readonly string[]>([]);
  const inFlight = useRef(false);
  const countdown = useCountdown();

  const clear = useCallback(() => {
    setProblem(undefined);
    setFieldErrors({});
    setFormErrors([]);
  }, []);

  const run = useCallback(
    async <T>(request: () => Promise<Result<T>>): Promise<Result<T> | undefined> => {
      if (inFlight.current) return undefined;
      inFlight.current = true;
      setSubmitting(true);
      clear();
      try {
        const result = await request();
        if (result.problem) {
          const mapped = mapFieldErrors(result.problem, knownFields);
          setProblem(result.problem);
          setFieldErrors(mapped.byField);
          const hasFieldDetail = Object.keys(mapped.byField).length > 0 || mapped.form.length > 0;
          setFormErrors(hasFieldDetail ? [...mapped.form] : [result.problem.message]);
          if (result.problem.status === 429 && result.problem.retryAfterSeconds !== undefined) {
            countdown.start(result.problem.retryAfterSeconds);
          }
        }
        return result;
      } finally {
        inFlight.current = false;
        setSubmitting(false);
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `countdown.start` stabil; `knownFields` konstan per formulir
    [clear],
  );

  return {
    submitting,
    formErrors,
    fieldErrors,
    retryIn: countdown.remaining,
    blocked: submitting || countdown.remaining > 0,
    problem,
    run,
    clear,
  };
}
