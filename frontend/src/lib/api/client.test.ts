import * as fc from "fast-check";
import { afterEach, describe, expect, it, vi } from "vitest";

import { call, createApiClient, onProblem } from "./client";
import { setCsrfRefresher, setCsrfToken } from "./csrf";

function recorder(respond: (request: Request) => Response | Promise<Response>) {
  const seen: Request[] = [];
  const fetchImpl = vi.fn((input: Request) => {
    seen.push(input.clone());
    return Promise.resolve(respond(input));
  }) as unknown as typeof fetch;
  return { seen, fetchImpl };
}

const json = (status: number, body?: unknown, headers?: Record<string, string>) =>
  new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", ...headers },
  });

afterEach(() => {
  setCsrfToken(null);
  setCsrfRefresher(null);
});

describe("CSRF header (P5)", () => {
  it("is_sent_exactly_when_method_is_mutating_and_a_token_is_set", async () => {
    await fc.assert(
      fc.property(
        fc.constantFrom("GET", "HEAD", "POST", "PATCH", "DELETE"),
        fc.option(
          fc.string({ minLength: 1, maxLength: 30 }).filter((s) => /^[\x21-\x7e]+$/.test(s)),
          { nil: null },
        ),
        async (method, token) => {
          setCsrfToken(token);
          const { seen, fetchImpl } = recorder(() => json(200, {}));
          const client = createApiClient({ baseUrl: "http://t/api/v1", fetchImpl });
          if (method === "GET") await client.GET("/admin/me");
          else if (method === "HEAD") await client.HEAD("/admin/me" as never);
          else if (method === "POST") await client.POST("/admin/auth/logout");
          else if (method === "PATCH")
            await client.PATCH("/admin/users/{id}", { params: { path: { id: "1" } }, body: {} });
          else await client.DELETE("/admin/users/{id}", { params: { path: { id: "1" } } });
          const sent = seen[0]?.headers.get("X-CSRF-Token") ?? null;
          const mutating = method !== "GET" && method !== "HEAD";
          expect(sent).toBe(mutating ? token : null);
          expect(seen[0]?.credentials).toBe("same-origin");
        },
      ),
      { numRuns: 60 },
    );
  });

  it("never_writes_the_token_to_browser_storage_or_cookie_or_url", async () => {
    const sentinel = `sentinel-${crypto.randomUUID()}`;
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const cookie = vi.spyOn(document, "cookie", "set");
    setCsrfToken(sentinel);
    const { seen, fetchImpl } = recorder(() => json(204));
    await createApiClient({ baseUrl: "http://t/api/v1", fetchImpl }).POST("/admin/auth/logout");
    expect(setItem).not.toHaveBeenCalled();
    expect(cookie).not.toHaveBeenCalled();
    expect(seen[0]?.url).not.toContain(sentinel);
    setItem.mockRestore();
    cookie.mockRestore();
  });
});

describe("call", () => {
  const api = (respond: Parameters<typeof recorder>[0]) =>
    createApiClient({ baseUrl: "http://t/api/v1", fetchImpl: recorder(respond).fetchImpl });

  it("returns_data_on_success_and_204", async () => {
    const ok = await call(() => api(() => json(200, { a: 1 })).GET("/admin/me"));
    expect(ok.data).toEqual({ a: 1 });
    const none = await call(() => api(() => json(204)).POST("/admin/auth/logout"));
    expect(none.problem).toBeUndefined();
  });

  it("maps_known_errors_to_problems_without_throwing", async () => {
    const result = await call(() =>
      api(() =>
        json(
          429,
          { code: "AUTH_TOO_MANY_ATTEMPTS", message: "Terlalu banyak" },
          { "Retry-After": "9" },
        ),
      ).POST("/admin/auth/logout"),
    );
    expect(result.problem).toMatchObject({
      status: 429,
      code: "AUTH_TOO_MANY_ATTEMPTS",
      retryAfterSeconds: 9,
    });
  });

  it("turns_network_failures_into_NETWORK_ERROR", async () => {
    const result = await call(() =>
      api(() => Promise.reject(new TypeError("down"))).GET("/admin/me"),
    );
    expect(result.problem).toMatchObject({ status: 0, code: "NETWORK_ERROR" });
  });

  it("notifies_problem_listeners", async () => {
    const listener = vi.fn();
    const off = onProblem(listener);
    await call(() =>
      api(() => json(401, { code: "AUTH_REQUIRED", message: "x" })).GET("/admin/me"),
    );
    off();
    expect(listener).toHaveBeenCalledWith(expect.objectContaining({ code: "AUTH_REQUIRED" }));
  });

  it("refreshes_the_csrf_token_once_and_retries_on_CSRF_INVALID", async () => {
    setCsrfToken("old");
    const refresher = vi.fn(() => {
      setCsrfToken("new");
      return Promise.resolve(true);
    });
    setCsrfRefresher(refresher);
    const { seen, fetchImpl } = recorder((request) =>
      request.headers.get("X-CSRF-Token") === "new"
        ? json(204)
        : json(403, { code: "CSRF_INVALID", message: "x" }),
    );
    const client = createApiClient({ baseUrl: "http://t/api/v1", fetchImpl });
    const result = await call(() => client.POST("/admin/auth/logout"));
    expect(result.problem).toBeUndefined();
    expect(refresher).toHaveBeenCalledTimes(1);
    expect(seen.map((r) => r.headers.get("X-CSRF-Token"))).toEqual(["old", "new"]);
  });

  it("gives_up_after_one_retry", async () => {
    setCsrfRefresher(() => Promise.resolve(true));
    const { seen, fetchImpl } = recorder(() => json(403, { code: "CSRF_INVALID", message: "x" }));
    const client = createApiClient({ baseUrl: "http://t/api/v1", fetchImpl });
    const result = await call(() => client.POST("/admin/auth/logout"));
    expect(result.problem?.code).toBe("CSRF_INVALID");
    expect(seen).toHaveLength(2);
  });
});
