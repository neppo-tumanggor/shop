import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as fc from "fast-check";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Result } from "@/lib/api/problem";
import type { MeResponse } from "@/lib/session/me";
import { checkA11y } from "@/test/render";
import { nav, navigationModule } from "@/test/next-mocks";

import { NAV, visibleNav, type NavItem } from "./nav";

vi.mock("next/navigation", () => navigationModule());
const fetchMe = vi.fn<() => Promise<Result<MeResponse>>>();
vi.mock("@/lib/session/me", () => ({ fetchMe: () => fetchMe() }));
vi.mock("@/lib/api/admin", () => ({ adminLogout: () => Promise.resolve({ data: undefined }) }));

const { AdminShell } = await import("./admin-shell");
const { AdminSessionProvider } = await import("@/lib/session");
const { ToastProvider } = await import("@/components/ui");

const me = (over: Partial<MeResponse>): MeResponse => ({
  id: "1",
  name: "Siti Rahayu",
  email: "siti@toko.example",
  role: "owner",
  permissions: [],
  must_change_password: false,
  csrf_token: "c",
  ...over,
});

function mount(profile: MeResponse) {
  fetchMe.mockResolvedValue({ data: profile });
  return render(
    <AdminSessionProvider>
      <ToastProvider>
        <AdminShell>
          <h1>Isi halaman</h1>
        </AdminShell>
      </ToastProvider>
    </AdminSessionProvider>,
  );
}

beforeEach(() => {
  nav.pathname = "/admin";
  nav.replace.mockClear();
  nav.push.mockClear();
  fetchMe.mockReset();
});

const item = (over: Partial<NavItem>): NavItem => ({
  href: "/x",
  label: "X",
  icon: NAV[0]?.icon as NavItem["icon"],
  permission: "authenticated",
  available: true,
  ...over,
});

describe("visibleNav (P9)", () => {
  it("returns_only_available_items_whose_permission_is_held_or_authenticated", async () => {
    await fc.assert(
      fc.property(
        fc.uniqueArray(
          fc.constantFrom<string[]>(
            "orders.read",
            "products.read",
            "users.manage",
            "settings.store",
          ),
          { maxLength: 4 },
        ),
        fc.array(
          fc.record({
            permission: fc.constantFrom(
              "authenticated",
              "orders.read",
              "products.read",
              "users.manage",
            ),
            available: fc.boolean(),
          }),
          { maxLength: 8 },
        ),
        (held, defs) => {
          const nav = defs.map((d, i) => item({ ...d, href: `/x${String(i)}` }));
          const permissions = new Set(held);
          const out = visibleNav(nav, permissions);
          for (const o of out) {
            expect(o.available).toBe(true);
            expect(o.permission === "authenticated" || permissions.has(o.permission)).toBe(true);
          }
          const expected = nav.filter(
            (n) =>
              n.available && (n.permission === "authenticated" || permissions.has(n.permission)),
          );
          expect(out).toEqual(expected);
        },
      ),
    );
  });

  it("only_shows_the_dashboard_for_every_role_until_other_pages_exist", () => {
    for (const permissions of [
      ["orders.read"],
      ["orders.read", "users.manage", "settings.store"],
      [],
    ]) {
      expect(visibleNav(NAV, new Set(permissions)).map((n) => n.href)).toEqual(["/admin"]);
    }
  });

  it("shows_a_hidden_item_once_it_becomes_available", () => {
    const withOrders = NAV.map((n) =>
      n.href === "/admin/pesanan" ? { ...n, available: true } : n,
    );
    expect(visibleNav(withOrders, new Set(["orders.read"])).map((n) => n.href)).toContain(
      "/admin/pesanan",
    );
    expect(visibleNav(withOrders, new Set()).map((n) => n.href)).not.toContain("/admin/pesanan");
  });
});

describe("AdminShell (TC-104)", () => {
  it.each([
    ["owner", "Pemilik"],
    ["admin", "Admin"],
    ["staff", "Staf"],
  ])("shows_the_principal_name_and_role_for_%s", async (role, label) => {
    mount(me({ role }));
    const trigger = await screen.findByRole("button", { name: /Menu pengguna: Siti Rahayu/ });
    expect(trigger).toHaveTextContent(label);
  });

  it("has_a_skip_link_first_and_header_nav_main_landmarks", async () => {
    mount(me({}));
    await screen.findByRole("heading", { name: "Isi halaman" });
    expect(screen.getByRole("banner")).toBeInTheDocument();
    expect(screen.getAllByRole("navigation").length).toBeGreaterThan(0);
    expect(screen.getByRole("main")).toHaveAttribute("id", "isi");
    await userEvent.setup().tab();
    expect(screen.getByRole("link", { name: "Lewati ke isi" })).toHaveFocus();
    expect(await checkA11y()).toHaveNoViolations();
  });

  it("user_menu_offers_change_password_and_sign_out", async () => {
    const user = userEvent.setup();
    mount(me({}));
    await user.click(await screen.findByRole("button", { name: /Menu pengguna/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Ganti kata sandi" }));
    expect(nav.push).toHaveBeenCalledWith("/admin/ganti-kata-sandi");
    await user.click(screen.getByRole("button", { name: /Menu pengguna/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Keluar" }));
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/login");
    });
  });

  it("opens_the_mobile_drawer_with_navigation", async () => {
    const user = userEvent.setup();
    mount(me({}));
    await user.click(await screen.findByRole("button", { name: "Buka menu" }));
    const dialog = await screen.findByRole("dialog", { name: "Navigasi admin" });
    expect(within(dialog).getByRole("link", { name: "Ringkasan" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("can_expand_and_collapse_the_tablet_sidebar", async () => {
    const user = userEvent.setup();
    mount(me({}));
    const toggle = await screen.findByRole("button", { name: "Bentangkan menu" });
    await user.click(toggle);
    expect(screen.getByRole("button", { name: "Ciutkan menu" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  it("when_password_change_is_required_only_that_page_and_sign_out_are_available", async () => {
    nav.pathname = "/admin/ganti-kata-sandi";
    const user = userEvent.setup();
    mount(me({ must_change_password: true }));
    await screen.findByRole("heading", { name: "Isi halaman" });
    expect(screen.queryByRole("link", { name: "Ringkasan" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Keluar/ }));
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/login");
    });
  });

  it("redirects_other_pages_to_change_password_when_required", async () => {
    nav.pathname = "/admin";
    mount(me({ must_change_password: true }));
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/ganti-kata-sandi");
    });
    expect(screen.queryByRole("heading", { name: "Isi halaman" })).not.toBeInTheDocument();
  });

  it("renders_children_bare_on_the_login_page", () => {
    nav.pathname = "/admin/login";
    mount(me({}));
    expect(screen.getByRole("heading", { name: "Isi halaman" })).toBeInTheDocument();
    expect(screen.queryByRole("banner")).not.toBeInTheDocument();
  });
});
