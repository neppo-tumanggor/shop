import { render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ProductCard, ProductDetail } from "@/features/catalog/types";
import { nav, navigationModule } from "@/test/next-mocks";
import { checkA11y } from "@/test/render";

vi.mock("next/navigation", () => ({
  ...navigationModule(),
  notFound: () => {
    throw new Error("NEXT_NOT_FOUND");
  },
  redirect: (to: string) => {
    throw new Error(`REDIRECT:${to}`);
  },
}));
vi.mock("next/server", () => ({ connection: () => Promise.resolve() }));
vi.mock("next/image", () => ({
  // eslint-disable-next-line @next/next/no-img-element
  default: ({ src, alt }: { src: string; alt: string }) => <img src={src} alt={alt} />,
}));
vi.mock("@/lib/api/client", () => ({
  api: { GET: () => Promise.resolve({ data: { products: [], categories: [] } }) },
}));

const data = vi.hoisted(() => ({
  getCategoryTree: vi.fn(),
  getCategory: vi.fn(),
  getProduct: vi.fn(),
  listLatest: vi.fn(),
  listProducts: vi.fn(),
  searchProducts: vi.fn(),
  getSitemapSlugs: vi.fn(),
}));
vi.mock("@/features/catalog/data", () => data);

const card = (n: number): ProductCard =>
  ({
    id: `id-${String(n)}`,
    name: `Kaos ${String(n)}`,
    slug: `kaos-${String(n)}`,
    price_min: 50000,
    price_max: 50000,
    available: 5,
    image: null,
  }) as unknown as ProductCard;

const product = {
  id: "p1",
  name: "Kaos Polos",
  slug: "kaos-polos",
  description: "Bahan katun",
  price_min: 50000,
  price_max: 60000,
  category: { name: "Kaos", slug: "kaos" },
  ancestors: [{ name: "Pakaian", slug: "pakaian" }],
  images: [],
  options: [{ name: "Ukuran", values: ["M", "L"] }],
  variants: [
    { id: "v1", label: "M", price: 50000, available: 3, options: [{ name: "Ukuran", value: "M" }] },
    { id: "v2", label: "L", price: 60000, available: 0, options: [{ name: "Ukuran", value: "L" }] },
  ],
} as unknown as ProductDetail;

const tree = { items: [{ id: "c1", name: "Kaos", slug: "kaos", description: null, children: [] }] };

async function renderPage(node: Promise<ReactNode> | ReactNode) {
  render(<>{await node}</>);
}

beforeEach(() => {
  vi.clearAllMocks();
  nav.pathname = "/";
  data.getCategoryTree.mockResolvedValue(tree);
});

describe("layout toko", () => {
  it("renders_header_search_and_only_available_bottom_links_and_survives_api_failure", async () => {
    data.getCategoryTree.mockRejectedValue(new Error("down"));
    const { default: StoreLayout } = await import("@/app/(store)/layout");
    await renderPage(StoreLayout({ children: <main id="isi">isi</main> }));
    expect(screen.getByRole("banner")).toBeInTheDocument();
    const bottom = screen.getByRole("navigation", { name: "Menu bawah", hidden: true });
    expect(bottom.querySelectorAll("a")).toHaveLength(3);
    expect(screen.queryByRole("link", { name: "Keranjang", hidden: true })).toBeNull();
  });
});

describe("beranda", () => {
  it("shows_the_preparing_state_when_there_is_nothing_yet", async () => {
    data.listLatest.mockResolvedValue({ items: [], nextCursor: null });
    data.getCategoryTree.mockResolvedValue({ items: [] });
    const { default: HomePage } = await import("@/app/(store)/page");
    await renderPage(HomePage());
    expect(screen.getByRole("heading", { level: 1, name: "Toko" })).toBeInTheDocument();
    expect(screen.getByText("Toko sedang disiapkan")).toBeInTheDocument();
  });

  it("lists_categories_and_latest_products_and_passes_axe", async () => {
    data.listLatest.mockResolvedValue({ items: [card(1), card(2)], nextCursor: null });
    const { default: HomePage } = await import("@/app/(store)/page");
    await renderPage(HomePage());
    expect(screen.getByRole("link", { name: "Kaos" })).toHaveAttribute("href", "/c/kaos");
    expect(screen.getByRole("heading", { level: 2, name: "Produk terbaru" })).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
  });
});

describe("kategori", () => {
  it("renders_every_category_with_links", async () => {
    const { default: Page } = await import("@/app/(store)/kategori/page");
    await renderPage(Page());
    expect(screen.getByRole("heading", { level: 1, name: "Semua kategori" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Kaos" })).toHaveAttribute("href", "/c/kaos");
  });

  it("category_page_shows_breadcrumb_products_and_empty_state", async () => {
    data.getCategory.mockResolvedValue({
      category: { name: "Kaos", slug: "kaos", description: "Semua kaos" },
      ancestors: [{ name: "Pakaian", slug: "pakaian" }],
      children: [{ name: "Polo", slug: "polo" }],
    });
    data.listProducts.mockResolvedValue({ items: [], nextCursor: null });
    const { default: Page } = await import("@/app/(store)/c/[slug]/page");
    await renderPage(
      Page({ params: Promise.resolve({ slug: "kaos" }), searchParams: Promise.resolve({}) }),
    );
    expect(screen.getByRole("heading", { level: 1, name: "Kaos" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Polo" })).toHaveAttribute("href", "/c/polo");
    expect(screen.getByText("Belum ada produk di kategori ini")).toBeInTheDocument();
    expect(document.querySelectorAll('script[type="application/ld+json"]')).toHaveLength(1);
  });

  it("unknown_category_is_a_404_and_a_bad_cursor_goes_back_to_the_first_page", async () => {
    const { default: Page } = await import("@/app/(store)/c/[slug]/page");
    data.getCategory.mockResolvedValue(null);
    await expect(
      Page({ params: Promise.resolve({ slug: "x" }), searchParams: Promise.resolve({}) }),
    ).rejects.toThrow("NEXT_NOT_FOUND");
    data.getCategory.mockResolvedValue({
      category: { name: "Kaos", slug: "kaos" },
      ancestors: [],
      children: [],
    });
    data.listProducts.mockResolvedValue({ badCursor: true });
    await expect(
      Page({
        params: Promise.resolve({ slug: "kaos" }),
        searchParams: Promise.resolve({ lanjut: "rusak", urut: "termurah" }),
      }),
    ).rejects.toThrow("REDIRECT:/c/kaos?urut=termurah");
  });
});

describe("detail produk", () => {
  it("renders_name_price_stock_variants_and_two_json_ld_blocks", async () => {
    data.getProduct.mockResolvedValue(product);
    const { default: Page } = await import("@/app/(store)/p/[slug]/page");
    await renderPage(Page({ params: Promise.resolve({ slug: "kaos-polos" }) }));
    expect(screen.getByRole("heading", { level: 1, name: "Kaos Polos" })).toBeInTheDocument();
    expect(screen.getAllByText(/50\.000/).length).toBeGreaterThan(0);
    expect(screen.getByRole("radio", { name: /L/ })).toBeInTheDocument();
    expect(document.querySelectorAll('script[type="application/ld+json"]')).toHaveLength(2);
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("unknown_product_is_a_404", async () => {
    data.getProduct.mockResolvedValue(null);
    const { default: Page } = await import("@/app/(store)/p/[slug]/page");
    await expect(Page({ params: Promise.resolve({ slug: "x" }) })).rejects.toThrow(
      "NEXT_NOT_FOUND",
    );
  });

  it("metadata_has_canonical_open_graph_and_noindex_when_missing", async () => {
    const { generateMetadata, generateStaticParams } = await import("@/app/(store)/p/[slug]/page");
    data.getProduct.mockResolvedValue({
      ...product,
      images: [{ url: "/api/v1/media/images/1", alt: null }],
    });
    const meta = await generateMetadata({ params: Promise.resolve({ slug: "kaos-polos" }) });
    expect(meta.alternates?.canonical).toBe("/p/kaos-polos");
    expect(JSON.stringify(meta.openGraph)).toContain("/api/v1/media/images/1");
    data.getProduct.mockResolvedValue(null);
    const missing = await generateMetadata({ params: Promise.resolve({ slug: "x" }) });
    expect(missing.robots).toMatchObject({ index: false });
    expect(generateStaticParams()).toEqual([]);
  });
});

describe("cari", () => {
  it("does_not_call_the_api_for_a_short_or_missing_query", async () => {
    const { default: Page } = await import("@/app/(store)/cari/page");
    await renderPage(Page({ searchParams: Promise.resolve({ q: "a" }) }));
    expect(data.searchProducts).not.toHaveBeenCalled();
    expect(screen.getByText(/minimal 2 huruf/)).toBeInTheDocument();
  });

  it("shows_results_and_the_no_result_message", async () => {
    const { default: Page, metadata } = await import("@/app/(store)/cari/page");
    expect(metadata.robots).toMatchObject({ index: false });
    data.searchProducts.mockResolvedValue({ items: [card(1)], nextCursor: null });
    await renderPage(Page({ searchParams: Promise.resolve({ q: "kaos" }) }));
    expect(screen.getByRole("link", { name: /Kaos 1/ })).toBeInTheDocument();
  });

  it("empty_results_show_a_friendly_message", async () => {
    const { default: Page } = await import("@/app/(store)/cari/page");
    data.searchProducts.mockResolvedValue({ items: [], nextCursor: null });
    await renderPage(Page({ searchParams: Promise.resolve({ q: "zzz" }) }));
    expect(screen.getByText('Tidak ada hasil untuk "zzz"')).toBeInTheDocument();
  });
});

describe("sitemap dan robots", () => {
  it("sitemap_lists_home_categories_and_products_and_falls_back_when_the_api_fails", async () => {
    const { default: sitemap } = await import("@/app/sitemap");
    data.getSitemapSlugs.mockResolvedValue({ categories: ["kaos"], products: ["kaos-polos"] });
    const urls = (await sitemap()).map((e) => new URL(e.url).pathname);
    expect(urls).toEqual(["/", "/kategori", "/c/kaos", "/p/kaos-polos"]);
    data.getSitemapSlugs.mockRejectedValue(new Error("down"));
    expect((await sitemap()).length).toBe(2);
  });

  it("robots_blocks_admin_api_and_internal", async () => {
    const { default: robots } = await import("@/app/robots");
    const r = robots();
    expect(JSON.stringify(r.rules)).toMatch(/\/admin.*\/api.*\/internal/);
    expect(r.sitemap).toMatch(/\/sitemap\.xml$/);
  });
});
