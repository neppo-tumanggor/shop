import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import QrCode from "./qr-code";

describe("QrCode", () => {
  it("renders_a_labelled_svg_with_modules", () => {
    const { container } = render(<QrCode value="otpauth://totp/Toko:a?secret=ABCD" />);
    const svg = screen.getByRole("img", { name: "Kode QR untuk aplikasi autentikator" });
    expect(svg.tagName.toLowerCase()).toBe("svg");
    expect(container.querySelector("path")?.getAttribute("d")?.length).toBeGreaterThan(100);
  });

  it("is_deterministic_for_the_same_input", () => {
    const a = render(<QrCode value="x" />).container.innerHTML;
    const b = render(<QrCode value="x" />).container.innerHTML;
    expect(a).toBe(b);
  });
});
