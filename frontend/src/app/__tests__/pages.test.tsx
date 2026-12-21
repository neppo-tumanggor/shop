import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

import { nav, navigationModule } from "@/test/next-mocks";
import { checkA11y } from "@/test/render";

vi.mock("next/navigation", () => navigationModule());
vi.mock("next/font/google", () => ({
  Plus_Jakarta_Sans: () => ({ variable: "font-plus-jakarta", className: "font-plus-jakarta" }),
}));

const { default: HomePage } = await import("@/app/(store)/page");
const { default: StoreLayout } = await import("@/app/(store)/layout");
const { default: NotFound } = await import("@/app/not-found");
const { default: SegmentError } = await import("@/app/error");
const { default: GlobalError } = await import("@/app/global-error");
const { default: RootLayout, metadata, viewport } = await import("@/app/layout");

describe("beranda toko (statis)", () => {
  it("renders_with_ui_kit_and_the_indonesian_placeholder", () => {
    const html = renderToStaticMarkup(<HomePage />);
    expect(html).toContain("Toko sedang disiapkan");
    expect(html).toContain("Produk segera hadir");
  });

  it("passes_axe_inside_the_store_shell", async () => {
    nav.pathname = "/";
    render(
      <StoreLayout>
        <HomePage />
      </StoreLayout>,
    );
    expect(screen.getByRole("banner")).toBeInTheDocument();
    expect(screen.getByRole("main")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Cari", hidden: true }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: "Keranjang", hidden: true }).length).toBeGreaterThan(
      0,
    );
    const bottom = screen.getByRole("navigation", { name: "Menu bawah", hidden: true });
    expect(bottom.querySelectorAll("a")).toHaveLength(5);
    expect(screen.getByRole("link", { name: "Beranda", hidden: true })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(await checkA11y()).toHaveNoViolations();
  });
});

describe("halaman galat dan 404", () => {
  it("not_found_is_friendly_with_a_link_home", () => {
    render(<NotFound />);
    expect(screen.getByRole("heading", { name: "Halaman tidak ditemukan" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Kembali ke beranda" })).toHaveAttribute("href", "/");
  });

  it("segment_error_shows_error_state_without_leaking_the_message_and_can_retry", async () => {
    const reset = vi.fn();
    render(<SegmentError error={new Error("rahasia-stack at /srv/app.js:1")} reset={reset} />);
    expect(screen.getByRole("alert")).not.toHaveTextContent(/rahasia-stack|srv/);
    await userEvent.setup().click(screen.getByRole("button", { name: "Coba lagi" }));
    expect(reset).toHaveBeenCalled();
  });

  it("global_error_renders_a_standalone_document_with_retry", () => {
    const html = renderToStaticMarkup(<GlobalError error={new Error("x")} reset={vi.fn()} />);
    expect(html).toContain('lang="id"');
    expect(html).toContain("Coba lagi");
    expect(html).not.toContain("Error: x");
  });
});

describe("layout akar", () => {
  it("sets_lang_id_viewport_and_neutral_metadata", () => {
    const html = renderToStaticMarkup(<RootLayout>isi</RootLayout>);
    expect(html).toContain('lang="id"');
    expect(html).toContain("--color-primary:#2563eb");
    expect(viewport).toMatchObject({ width: "device-width", initialScale: 1 });
    const meta = JSON.stringify(metadata).toLowerCase();
    expect(meta).not.toMatch(/next\.?js|react|vercel|rust|axum/);
  });
});

describe("globals.css (token desain)", () => {
  const css = readFileSync(resolve(process.cwd(), "src/styles/globals.css"), "utf8");

  it("defines_every_token_of_ui_ux_design_3", () => {
    expect(css).toMatch(/@theme\s*\{/);
    for (const token of [
      "primary",
      "primary-foreground",
      "bg",
      "surface",
      "border",
      "text",
      "text-muted",
      "success",
      "warning",
      "danger",
    ]) {
      expect(css).toContain(`--color-${token}:`);
    }
    for (const size of ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl"])
      expect(css).toContain(`--text-${size}:`);
    expect(css).toMatch(/--radius-field:\s*8px/);
    expect(css).toMatch(/--radius-card:\s*12px/);
    expect(css).toMatch(/--shadow-sm:/);
    expect(css).toMatch(/--shadow-lg:/);
    expect(css).toMatch(/--duration-fast:\s*150ms/);
  });

  it("disables_motion_for_prefers_reduced_motion", () => {
    expect(css).toMatch(
      /@media \(prefers-reduced-motion: reduce\)[\s\S]*transition-duration:\s*0\.01ms/,
    );
    expect(css).toMatch(/animation-duration:\s*0\.01ms/);
  });
});
