import * as fc from "fast-check";
import { describe, expect, it } from "vitest";

import { DEFAULT_PRIMARY, contrastRatio } from "./contrast";
import { themeStyle } from "./theme-style";

type Vars = Record<string, string>;
const vars = (hex: string) => themeStyle(hex) as unknown as Vars;

const hex6 = fc
  .tuple(
    fc.integer({ min: 0, max: 255 }),
    fc.integer({ min: 0, max: 255 }),
    fc.integer({ min: 0, max: 255 }),
  )
  .map(([r, g, b]) => `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`);

describe("themeStyle (P1)", () => {
  it("always_meets_4_5_contrast_for_any_valid_hex", async () => {
    await fc.assert(
      fc.property(hex6, (hex) => {
        const v = vars(hex);
        expect(
          contrastRatio(v["--color-primary"] ?? "", v["--color-primary-foreground"] ?? ""),
        ).toBeGreaterThanOrEqual(4.5);
      }),
      { numRuns: 500 },
    );
  });

  it("darkens_the_known_ambiguous_mid_gray", () => {
    const v = vars("#777777");
    expect(v["--color-primary"]).not.toBe("#777777");
    expect(
      contrastRatio(v["--color-primary"] ?? "", v["--color-primary-foreground"] ?? ""),
    ).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps_a_color_that_is_already_readable", () => {
    expect(vars("#2563EB")["--color-primary"]).toBe("#2563eb");
    expect(vars("#2563EB")["--color-primary-foreground"]).toBe("#ffffff");
  });

  it("falls_back_to_default_for_any_other_string_without_throwing", async () => {
    await fc.assert(
      fc.property(
        fc.oneof(
          fc.string(),
          fc.constant(""),
          fc.constant("#abc"),
          fc.constant("2563EB"),
          fc.string({ unit: "binary" }),
        ),
        (input) => {
          fc.pre(!/^#[0-9a-fA-F]{6}$/.test(input));
          expect(vars(input)).toEqual(vars(DEFAULT_PRIMARY));
        },
      ),
    );
  });
});
