import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import { formatRupiah, parseRupiah } from "./rupiah";
import { formatTanggal, formatWaktu } from "./tanggal";

describe("formatRupiah (P2)", () => {
  it("formats_known_values", () => {
    expect(formatRupiah(125000)).toBe("Rp 125.000");
    expect(formatRupiah(0)).toBe("Rp 0");
    expect(formatRupiah(999)).toBe("Rp 999");
    expect(formatRupiah(1000000)).toBe("Rp 1.000.000");
    expect(formatRupiah(-1500)).toBe("-Rp 1.500");
  });

  it("round_trips_for_every_safe_integer", async () => {
    await fc.assert(
      fc.property(
        fc.integer({ min: Number.MIN_SAFE_INTEGER, max: Number.MAX_SAFE_INTEGER }),
        (n) => {
          const text = formatRupiah(n);
          expect(parseRupiah(text)).toBe(n);
          expect(text).toMatch(/^-?Rp \d{1,3}(\.\d{3})*$/);
          expect(text).not.toMatch(/NaN|undefined|,/);
        },
      ),
      { numRuns: 500 },
    );
  });

  it("throws_RangeError_for_non_integers", () => {
    expect(() => formatRupiah(1.5)).toThrow(RangeError);
    expect(() => formatRupiah(Number.NaN)).toThrow(RangeError);
    expect(() => formatRupiah(Number.MAX_SAFE_INTEGER + 2)).toThrow(RangeError);
  });

  it("parse_tolerates_prefix_spaces_and_dots_and_rejects_garbage", () => {
    expect(parseRupiah("Rp125.000")).toBe(125000);
    expect(parseRupiah("  rp 1.000 ")).toBe(1000);
    expect(parseRupiah("12000")).toBe(12000);
    expect(parseRupiah("abc")).toBeNull();
    expect(parseRupiah("")).toBeNull();
    expect(parseRupiah("1.2.3")).toBeNull();
    expect(parseRupiah("99999999999999999999")).toBeNull();
  });
});

describe("formatTanggal dan formatWaktu", () => {
  it("uses_short_indonesian_month_in_jakarta_time", () => {
    expect(formatTanggal("2026-12-21T03:41:00Z")).toBe("21 Des 2026");
    expect(formatWaktu("2026-12-21T07:05:00Z")).toBe("21 Des 2026, 14.05");
  });

  it("respects_the_time_zone_argument", () => {
    expect(formatTanggal("2026-12-21T20:00:00Z")).toBe("22 Des 2026");
    expect(formatTanggal("2026-12-21T20:00:00Z", "UTC")).toBe("21 Des 2026");
    expect(formatWaktu("2026-12-21T20:00:00Z", "Asia/Jayapura")).toBe("22 Des 2026, 05.00");
  });
});
