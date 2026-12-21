import { act, render, screen, waitFor } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getCsrfToken, setCsrfToken } from "@/lib/api/csrf";
import type { Result } from "@/lib/api/problem";
import { nav, navigationModule } from "@/test/next-mocks";

import type { MeResponse } from "./me";

vi.mock("next/navigation", () => navigationModule());
const fetchMe = vi.fn<() => Promise<Result<MeResponse>>>();
vi.mock("./me", () => ({ fetchMe: () => fetchMe() }));
const adminLogout = vi.fn<() => Promise<Result<unknown>>>();
vi.mock("@/lib/api/admin", () => ({ adminLogout: () => adminLogout() }));

const { AdminSessionProvider, useAdminSession } = await import("./admin-session");
const { call, onProblem } = await import("@/lib/api/client");

const me = (over: Partial<MeResponse> = {}): MeResponse => ({
  id: "1",
  name: "Siti",
  email: "siti@toko.example",
  role: "admin",
  permissions: ["orders.read", "products.read"],
  must_change_password: false,
  csrf_token: "csrf-1",
  ...over,
});

function Probe() {
  const s = useAdminSession();
  return (
    <div>
      <span data-testid="status">{s.status}</span>
      <span data-testid="read">{String(s.can("orders.read"))}</span>
      <span data-testid="write">{String(s.can("orders.process"))}</span>
      <span data-testid="must">{s.status === "ready" ? String(s.mustChangePassword) : "-"}</span>
      <button
        onClick={() => {
          void s.signOut();
        }}
      >
        keluar
      </button>
    </div>
  );
}

beforeEach(() => {
  nav.pathname = "/admin/pesanan";
  nav.replace.mockClear();
  fetchMe.mockReset();
  adminLogout.mockReset();
  setCsrfToken(null);
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("AdminSessionProvider (P9)", () => {
  it("loads_the_profile_and_exposes_permissions_via_can", async () => {
    fetchMe.mockResolvedValue({ data: me() });
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(screen.getByTestId("status")).toHaveTextContent("ready");
    });
    expect(screen.getByTestId("read")).toHaveTextContent("true");
    expect(screen.getByTestId("write")).toHaveTextContent("false");
    expect(getCsrfToken()).toBe("csrf-1");
  });

  it("calls_GET_me_exactly_once_even_with_StrictMode_and_several_providers", async () => {
    let resolve: (r: Result<MeResponse>) => void = () => undefined;
    fetchMe.mockImplementation(() => new Promise((r) => (resolve = r)));
    render(
      <StrictMode>
        <AdminSessionProvider>
          <Probe />
        </AdminSessionProvider>
        <AdminSessionProvider>
          <Probe />
        </AdminSessionProvider>
        <AdminSessionProvider>
          <Probe />
        </AdminSessionProvider>
      </StrictMode>,
    );
    expect(fetchMe).toHaveBeenCalledTimes(1);
    await act(async () => {
      resolve({ data: me() });
      await Promise.resolve();
    });
    expect(fetchMe).toHaveBeenCalledTimes(1);
  });

  it("skips_the_profile_call_on_the_login_page", () => {
    nav.pathname = "/admin/login";
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    expect(screen.getByTestId("status")).toHaveTextContent("anonymous");
    expect(fetchMe).not.toHaveBeenCalled();
  });

  it("redirects_to_login_with_safe_next_and_expired_reason_on_401", async () => {
    fetchMe.mockImplementation(() =>
      call(() =>
        Promise.resolve({
          error: { code: "AUTH_REQUIRED", message: "Sesi berakhir" },
          response: new Response(null, { status: 401 }),
        }),
      ),
    );
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith(
        `/admin/login?next=${encodeURIComponent("/admin/pesanan")}&reason=expired`,
      );
    });
    expect(screen.getByTestId("status")).toHaveTextContent("anonymous");
    expect(getCsrfToken()).toBeNull();
  });

  it("redirects_to_change_password_on_PASSWORD_CHANGE_REQUIRED_from_any_call", async () => {
    fetchMe.mockResolvedValue({ data: me() });
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(screen.getByTestId("status")).toHaveTextContent("ready");
    });
    await act(async () => {
      await call(() =>
        Promise.resolve({
          error: { code: "PASSWORD_CHANGE_REQUIRED", message: "x" },
          response: new Response(null, { status: 403 }),
        }),
      );
    });
    expect(nav.replace).toHaveBeenCalledWith("/admin/ganti-kata-sandi");
  });

  it("clears_state_and_redirects_on_sign_out_even_if_the_network_fails", async () => {
    fetchMe.mockResolvedValue({ data: me() });
    adminLogout.mockResolvedValue({
      problem: { status: 0, code: "NETWORK_ERROR", message: "x", fields: [] },
    });
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(screen.getByTestId("status")).toHaveTextContent("ready");
    });
    await act(async () => {
      screen.getByRole("button", { name: "keluar" }).click();
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(nav.replace).toHaveBeenCalledWith("/admin/login");
    });
    expect(screen.getByTestId("status")).toHaveTextContent("anonymous");
    expect(getCsrfToken()).toBeNull();
  });

  it("also_redirects_when_logout_throws", async () => {
    fetchMe.mockResolvedValue({ data: me() });
    adminLogout.mockRejectedValue(new Error("boom"));
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(screen.getByTestId("status")).toHaveTextContent("ready");
    });
    const unhandled = vi.fn();
    process.on("unhandledRejection", unhandled);
    await act(async () => {
      screen.getByRole("button", { name: "keluar" }).click();
      await new Promise((r) => setTimeout(r, 0));
    });
    process.off("unhandledRejection", unhandled);
    expect(nav.replace).toHaveBeenCalledWith("/admin/login");
  });

  it("tracks_must_change_password", async () => {
    fetchMe.mockResolvedValue({ data: me({ must_change_password: true }) });
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(screen.getByTestId("must")).toHaveTextContent("true");
    });
  });

  it("never_touches_browser_storage_or_cookies_and_ignores_unrelated_problems", async () => {
    const sentinel = "sentinel-csrf-token";
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const cookie = vi.spyOn(document, "cookie", "set");
    fetchMe.mockResolvedValue({ data: me({ csrf_token: sentinel }) });
    const seen = vi.fn();
    const off = onProblem(seen);
    render(
      <AdminSessionProvider>
        <Probe />
      </AdminSessionProvider>,
    );
    await waitFor(() => {
      expect(getCsrfToken()).toBe(sentinel);
    });
    off();
    expect(setItem).not.toHaveBeenCalled();
    expect(cookie).not.toHaveBeenCalled();
    expect(window.location.href).not.toContain(sentinel);
  });
});
