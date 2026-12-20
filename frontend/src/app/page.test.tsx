import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import HomePage from "@/app/page";

describe("HomePage", () => {
  it("shows_the_placeholder_heading_in_indonesian", () => {
    const html = renderToStaticMarkup(<HomePage />);

    expect(html).toContain("Toko sedang disiapkan");
  });
});
