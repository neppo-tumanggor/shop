import { vi } from "vitest";

/** Tiruan `next/navigation` yang dapat diatur per uji. */
export const nav = {
  replace: vi.fn(),
  push: vi.fn(),
  pathname: "/admin",
};

/** Pabrik modul untuk `vi.mock("next/navigation", ...)`. */
export function navigationModule() {
  return {
    useRouter: () => ({
      replace: nav.replace,
      push: nav.push,
      back: vi.fn(),
      refresh: vi.fn(),
      prefetch: vi.fn(),
    }),
    usePathname: () => nav.pathname,
    useSearchParams: () => new URLSearchParams(),
  };
}
