import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import { mapFieldErrors, parseRetryAfter, toProblem, type ApiProblem } from "./problem";

describe("toProblem (P4)", () => {
  it("is_total_for_any_status_and_body", async () => {
    await fc.assert(
      fc.property(fc.integer({ min: 100, max: 599 }), fc.anything(), (status, body) => {
        const p = toProblem(status, body);
        expect(p.status).toBe(status);
        expect(p.message.length).toBeGreaterThan(0);
        expect(p.code.length).toBeGreaterThan(0);
        expect(Array.isArray(p.fields)).toBe(true);
      }),
      { numRuns: 500 },
    );
  });

  it("uses_a_valid_api_error_body_verbatim", async () => {
    await fc.assert(
      fc.property(
        fc.integer({ min: 400, max: 599 }),
        fc.string({ minLength: 1 }),
        fc.string({ minLength: 1 }),
        (status, code, message) => {
          const p = toProblem(status, { code, message, details: null });
          expect(p.code).toBe(code);
          expect(p.message).toBe(message);
        },
      ),
    );
  });

  it("falls_back_to_a_generic_indonesian_message_for_html_or_empty_bodies", () => {
    const bad = toProblem(502, "<html>Bad gateway</html>");
    expect(bad.code).toBe("UNKNOWN");
    expect(bad.message).toContain("server");
    expect(toProblem(404, undefined).message).toContain("tidak ditemukan");
    expect(toProblem(401, null).message).toContain("Sesi");
  });

  it("extracts_details_fields_and_ignores_malformed_entries", () => {
    const p = toProblem(422, {
      code: "VALIDATION_FAILED",
      message: "Isian tidak valid",
      details: { fields: [{ field: "email", code: "INVALID_FORMAT" }, { field: 1 }, "x"] },
    });
    expect(p.fields).toEqual([{ field: "email", code: "INVALID_FORMAT" }]);
  });

  it("reads_retry_after_from_headers", () => {
    const p = toProblem(429, null, new Headers({ "Retry-After": "42" }));
    expect(p.retryAfterSeconds).toBe(42);
    expect(toProblem(429, null, new Headers()).retryAfterSeconds).toBeUndefined();
  });
});

describe("parseRetryAfter (P7)", () => {
  it("returns_an_integer_between_1_and_86400_or_undefined", async () => {
    await fc.assert(
      fc.property(
        fc.oneof(fc.string(), fc.integer().map(String), fc.double().map(String), fc.constant("")),
        (value) => {
          const out = parseRetryAfter(value);
          if (out !== undefined) {
            expect(Number.isInteger(out)).toBe(true);
            expect(out).toBeGreaterThanOrEqual(1);
            expect(out).toBeLessThanOrEqual(86_400);
          }
        },
      ),
      { numRuns: 500 },
    );
  });

  it("handles_edge_values", () => {
    expect(parseRetryAfter("30")).toBe(30);
    expect(parseRetryAfter("0")).toBeUndefined();
    expect(parseRetryAfter("-5")).toBeUndefined();
    expect(parseRetryAfter("1.5")).toBeUndefined();
    expect(parseRetryAfter("Wed, 21 Oct 2026 07:28:00 GMT")).toBeUndefined();
    expect(parseRetryAfter("86401")).toBeUndefined();
    expect(parseRetryAfter(null)).toBeUndefined();
  });
});

describe("mapFieldErrors (P6)", () => {
  const known = ["email", "password"];
  const problem = (fields: ApiProblem["fields"]): ApiProblem => ({
    status: 422,
    code: "X",
    message: "m",
    fields,
  });

  it("puts_every_entry_exactly_once_into_a_field_or_the_form", async () => {
    await fc.assert(
      fc.property(
        fc.array(
          fc.record({
            field: fc.constantFrom("email", "password", "name", "x"),
            code: fc.constantFrom("TOO_SHORT", "OTHER"),
          }),
          { maxLength: 8 },
        ),
        (fields) => {
          const mapped = mapFieldErrors(problem(fields), known);
          const knownCount = fields.filter((f) => known.includes(f.field)).length;
          const unknownCount = fields.length - knownCount;
          expect(mapped.form.length).toBe(unknownCount);
          for (const key of Object.keys(mapped.byField)) expect(known).toContain(key);
          const distinctKnown = new Set(
            fields.filter((f) => known.includes(f.field)).map((f) => f.field),
          );
          expect(Object.keys(mapped.byField).length).toBe(distinctKnown.size);
        },
      ),
    );
  });

  it("translates_codes_with_a_generic_fallback", () => {
    const m = mapFieldErrors(
      problem([
        { field: "password", code: "TOO_SHORT" },
        { field: "email", code: "WEIRD" },
      ]),
      known,
    );
    expect(m.byField.password).toBe("Terlalu pendek");
    expect(m.byField.email).toBe("Isian tidak valid");
  });
});
