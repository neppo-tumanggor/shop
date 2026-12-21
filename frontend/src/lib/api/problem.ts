import { messages } from "@/lib/messages";

/** Satu kesalahan kolom dari backend (`details.fields`). */
export type FieldProblem = { field: string; code: string };

/** Bentuk error di sisi klien hasil pemetaan dari `Api_Error` backend. */
export type ApiProblem = {
  /** Status HTTP; 0 untuk kegagalan jaringan. */
  status: number;
  /** Kode stabil, mis. `AUTH_INVALID_CREDENTIALS`, `NETWORK_ERROR`, `UNKNOWN`. */
  code: string;
  /** Pesan bahasa Indonesia yang siap ditampilkan. */
  message: string;
  fields: readonly FieldProblem[];
  retryAfterSeconds?: number;
};

/** Hasil pemanggilan: `{ data }` atau `{ problem }`. */
export type Result<T> =
  { data: T; problem?: undefined } | { data?: undefined; problem: ApiProblem };

/** Pesan umum menurut kelas status HTTP. */
export function genericMessage(status: number): string {
  const m = messages.errors;
  if (status === 0) return m.network;
  if (status === 400) return m.badRequest;
  if (status === 401) return m.unauthorized;
  if (status === 403) return m.forbidden;
  if (status === 404) return m.notFound;
  if (status === 409) return m.conflict;
  if (status === 422) return m.validation;
  if (status === 429) return m.tooManyRequests;
  if (status >= 500) return m.server;
  return m.unknown;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseFields(details: unknown): FieldProblem[] {
  if (!isRecord(details) || !Array.isArray(details.fields)) return [];
  const out: FieldProblem[] = [];
  for (const item of details.fields as unknown[]) {
    if (isRecord(item) && typeof item.field === "string" && typeof item.code === "string") {
      out.push({ field: item.field, code: item.code });
    }
  }
  return out;
}

/**
 * Menguraikan header `Retry-After` (detik bulat). Mengembalikan 1–86.400 atau `undefined`
 * untuk nilai negatif, nol, desimal, teks, kosong, atau terlalu besar.
 */
export function parseRetryAfter(value: string | null | undefined): number | undefined {
  if (typeof value !== "string" || !/^\d{1,9}$/.test(value.trim())) return undefined;
  const seconds = Number(value.trim());
  return seconds >= 1 && seconds <= 86_400 ? seconds : undefined;
}

/**
 * Memetakan status dan badan respons ke `ApiProblem`. Total: tidak pernah melempar untuk
 * masukan apa pun (badan bukan JSON, kosong, atau berbentuk lain).
 */
export function toProblem(status: number, body: unknown, headers?: Headers): ApiProblem {
  const retryAfterSeconds = parseRetryAfter(headers?.get("Retry-After"));
  const extra = retryAfterSeconds === undefined ? {} : { retryAfterSeconds };
  if (
    isRecord(body) &&
    typeof body.code === "string" &&
    body.code &&
    typeof body.message === "string" &&
    body.message
  ) {
    return {
      status,
      code: body.code,
      message: body.message,
      fields: parseFields(body.details),
      ...extra,
    };
  }
  return { status, code: "UNKNOWN", message: genericMessage(status), fields: [], ...extra };
}

/** Problem untuk kegagalan jaringan atau batas waktu. */
export function networkProblem(): ApiProblem {
  return { status: 0, code: "NETWORK_ERROR", message: messages.errors.network, fields: [] };
}

/** Hasil pemetaan `details.fields` ke kolom formulir. */
export type MappedFieldErrors = {
  /** Pesan per kolom yang dikenal. */
  byField: Readonly<Record<string, string>>;
  /** Pesan tingkat formulir untuk kolom yang tidak ada di formulir. */
  form: readonly string[];
};

/** Menerjemahkan kode kesalahan kolom menjadi kalimat. */
export function fieldMessage(code: string): string {
  return messages.fieldErrors[code] ?? messages.errors.fieldInvalid;
}

/**
 * Memisahkan kesalahan kolom backend menjadi kesalahan per kolom (bila kolom ada di formulir)
 * dan pesan tingkat formulir (bila tidak). Setiap entri muncul tepat satu kali.
 */
export function mapFieldErrors(
  problem: ApiProblem,
  knownFields: readonly string[],
): MappedFieldErrors {
  const known = new Set(knownFields);
  const byField: Record<string, string> = {};
  const form: string[] = [];
  for (const entry of problem.fields) {
    const text = fieldMessage(entry.code);
    if (known.has(entry.field)) {
      byField[entry.field] = byField[entry.field] ? `${byField[entry.field] ?? ""}. ${text}` : text;
    } else {
      form.push(text);
    }
  }
  return { byField, form };
}

/** Galat yang membawa `ApiProblem`; dipakai agar pustaka data (TanStack Query) dapat melempar hasil gagal. */
export class ApiProblemError extends Error {
  readonly problem: ApiProblem;

  constructor(problem: ApiProblem) {
    super(problem.message);
    this.name = "ApiProblemError";
    this.problem = problem;
  }
}

/** Mengembalikan `data` dari `Result` atau melempar `ApiProblemError`; untuk fungsi kueri TanStack Query. */
export function unwrap<T>(result: Result<T>): T {
  if (result.problem) throw new ApiProblemError(result.problem);
  return result.data;
}
