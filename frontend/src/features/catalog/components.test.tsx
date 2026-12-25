import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { nav, navigationModule } from "@/test/next-mocks";
import { checkA11y } from "@/test/render";

import { FilterForm } from "./filter-form";
import { Gallery } from "./gallery";
import { parseListParams } from "./list-params";
import { ProductView } from "./product-view";
import { SearchBox, SUGGEST_DELAY_MS } from "./search-box";
import type { ProductDetail } from "./types";

vi.mock("next/navigation", () => navigationModule());
vi.mock("next/image", () => ({
  // eslint-disable-next-line @next/next/no-img-element
  default: ({ src, alt }: { src: string; alt: string }) => <img src={src} alt={alt} />,
}));
const get = vi.hoisted(() => vi.fn());
vi.mock("@/lib/api/client", () => ({ api: { GET: get } }));

const images = [
  { url: "/api/v1/media/images/1", alt: null, width: 800, height: 800 },
  { url: "/api/v1/media/images/2", alt: "Samping", width: 800, height: 800 },
];

describe("Gallery", () => {
  it("shows_a_placeholder_without_images", () => {
    render(<Gallery images={[]} name="Kaos" />);
    expect(screen.getByRole("img", { name: "Gambar belum tersedia" })).toBeInTheDocument();
  });

  it("moves_between_images_with_buttons_thumbnails_and_arrow_keys", async () => {
    const user = userEvent.setup();
    render(<Gallery images={images} name="Kaos" />);
    expect(screen.getByRole("button", { name: "Gambar sebelumnya" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Gambar berikutnya" }));
    expect(screen.getByRole("button", { name: "Gambar 2 dari 2" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(screen.getByRole("button", { name: "Gambar berikutnya" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Gambar 1 dari 2" }));
    screen.getByRole("region", { name: "Galeri gambar produk" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("button", { name: "Gambar 2 dari 2" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    await user.keyboard("{ArrowLeft}");
    expect(screen.getByRole("button", { name: "Gambar 1 dari 2" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(await checkA11y()).toHaveNoViolations();
  });
});

describe("FilterForm", () => {
  it("is_a_plain_get_form_with_sort_and_price_fields_and_passes_axe", async () => {
    const params = parseListParams({ min: "10000", urut: "termurah" }, "category");
    const { container } = render(<FilterForm base="/c/kaos" params={params} idPrefix="f" />);
    const form = container.querySelector("form");
    expect(form).toHaveAttribute("method", "get");
    expect(form).toHaveAttribute("action", "/c/kaos");
    expect(screen.getByLabelText("Harga terendah")).toHaveValue("10000");
    expect(screen.getByRole("link", { name: "Hapus filter" })).toBeInTheDocument();
    expect(await checkA11y()).toHaveNoViolations();
  });
});

const detail = {
  id: "p1",
  name: "Kaos",
  slug: "kaos",
  description: "Bahan katun",
  price_min: 50000,
  price_max: 60000,
  category: { name: "Kaos", slug: "kaos" },
  ancestors: [],
  images: [],
  options: [{ name: "Ukuran", values: ["M", "L"] }],
  variants: [
    { id: "v1", label: "M", price: 50000, available: 3, options: [{ name: "Ukuran", value: "M" }] },
    { id: "v2", label: "L", price: 60000, available: 0, options: [{ name: "Ukuran", value: "L" }] },
  ],
} as unknown as ProductDetail;

describe("ProductView", () => {
  it("updates_price_and_stock_when_a_variant_is_chosen_and_renders_the_actions_slot", async () => {
    const user = userEvent.setup();
    render(<ProductView product={detail} actions={<button type="button">Beli</button>} />);
    expect(screen.getAllByText(/50\.000/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Sisa 3").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("radio", { name: /L/ }));
    expect(screen.getAllByText(/60\.000/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Habis").length).toBeGreaterThan(0);
    expect(screen.getAllByRole("button", { name: "Beli" }).length).toBeGreaterThan(0);
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("renders_no_action_area_by_default", () => {
    render(<ProductView product={detail} />);
    expect(screen.queryByRole("button", { name: "Beli" })).toBeNull();
  });
});

describe("SearchBox", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    get.mockReset();
    nav.push.mockReset();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("is_a_get_form_to_cari_that_works_without_javascript", () => {
    const { container } = render(<SearchBox idPrefix="t" />);
    const form = container.querySelector("form");
    expect(form).toHaveAttribute("action", "/cari");
    expect(form).toHaveAttribute("method", "get");
    expect(screen.getByRole("combobox")).toHaveAttribute("name", "q");
  });

  it("does_not_ask_for_suggestions_below_two_characters", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    render(<SearchBox idPrefix="t" />);
    await user.type(screen.getByRole("combobox"), "a");
    await act(() => vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS + 50));
    expect(get).not.toHaveBeenCalled();
  });

  it("debounces_shows_suggestions_navigates_with_keyboard_and_closes_with_escape", async () => {
    get.mockResolvedValue({
      data: {
        products: [{ name: "Kaos Polos", slug: "kaos-polos" }],
        categories: [{ name: "Kaos", slug: "kaos" }],
      },
    });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    render(<SearchBox idPrefix="t" />);
    const box = screen.getByRole("combobox");
    await user.type(box, "kao");
    await act(() => vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS + 50));
    await waitFor(() => {
      expect(screen.getAllByRole("option")).toHaveLength(2);
    });
    expect(get).toHaveBeenCalledTimes(1);
    expect(box).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(nav.push).toHaveBeenCalledWith("/p/kaos-polos");
  });

  it("escape_closes_the_list_and_a_failed_request_is_silent", async () => {
    get.mockResolvedValueOnce({ data: { products: [{ name: "A", slug: "a" }], categories: [] } });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    render(<SearchBox idPrefix="t" />);
    const box = screen.getByRole("combobox");
    await user.type(box, "ab");
    await act(() => vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS + 50));
    await waitFor(() => {
      expect(box).toHaveAttribute("aria-expanded", "true");
    });
    await user.keyboard("{Escape}");
    expect(box).toHaveAttribute("aria-expanded", "false");
    get.mockRejectedValueOnce(new Error("jaringan"));
    await user.type(box, "c");
    await act(() => vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS + 50));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("CategoryDrawer", () => {
  it("opens_a_native_dialog_lists_categories_and_closes_on_link_click", async () => {
    const { CategoryDrawer } = await import("@/features/store-shell/category-drawer");
    const showModal = vi.fn();
    const close = vi.fn();
    HTMLDialogElement.prototype.showModal = showModal;
    HTMLDialogElement.prototype.close = close;
    const user = userEvent.setup();
    render(
      <CategoryDrawer
        categories={[{ name: "Kaos", slug: "kaos", children: [{ name: "Polo", slug: "polo" }] }]}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Buka daftar kategori" }));
    expect(showModal).toHaveBeenCalled();
    const polo = screen.getByRole("link", { name: "Polo", hidden: true });
    expect(polo).toHaveAttribute("href", "/c/polo");
    await user.click(polo);
    expect(close).toHaveBeenCalled();
    expect(screen.getByRole("link", { name: "Semua kategori", hidden: true })).toHaveAttribute(
      "href",
      "/kategori",
    );
  });
});
