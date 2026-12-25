import { afterEach, describe, expect, it, vi } from "vitest";

import { apiGet } from "./server";

afterEach(() => {
  vi.unstubAllEnvs();
});

function setup() {
  vi.stubEnv("API_INTERNAL_URL", "http://127.0.0.1:8080");
  vi.stubEnv("PUBLIC_ORIGIN", "https://toko.example");
  vi.stubEnv("REVALIDATE_SECRET", "uji-".repeat(8));
}

describe("apiGet", () => {
  it("calls_the_internal_url_with_timeout_request_id_and_cache_options", async () => {
    setup();
    let init: RequestInit | undefined;
    let url = "";
    const fetchImpl = vi.fn((input: URL, options?: RequestInit) => {
      url = input.toString();
      init = options;
      return Promise.resolve(new Response(JSON.stringify({ ok: true }), { status: 200 }));
    }) as unknown as typeof fetch;
    const result = await apiGet<{ ok: boolean }>("/health", {
      revalidate: 60,
      tags: ["a"],
      requestId: "req-1",
      fetchImpl,
    });
    expect(result.data).toEqual({ ok: true });
    expect(url).toBe("http://127.0.0.1:8080/api/v1/health");
    expect((init?.headers as Headers).get("X-Request-Id")).toBe("req-1");
    expect(init?.signal).toBeInstanceOf(AbortSignal);
    expect((init as { next?: unknown }).next).toEqual({ revalidate: 60, tags: ["a"] });
  });

  it("maps_errors_and_network_failures_to_problems", async () => {
    setup();
    const bad = vi.fn(() =>
      Promise.resolve(new Response("oops", { status: 503 })),
    ) as unknown as typeof fetch;
    expect((await apiGet("/x", { fetchImpl: bad })).problem).toMatchObject({
      status: 503,
      code: "UNKNOWN",
    });
    const down = vi.fn(() => Promise.reject(new Error("boom"))) as unknown as typeof fetch;
    expect((await apiGet("/x", { fetchImpl: down })).problem).toMatchObject({
      status: 0,
      code: "NETWORK_ERROR",
    });
  });
});
