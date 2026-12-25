import { beforeEach, describe, expect, it, vi } from "vitest";

const revalidateTag = vi.fn();
vi.mock("next/cache", () => ({
  revalidateTag: (...args: unknown[]) => {
    revalidateTag(...args);
  },
}));

const SECRET = "uji-".repeat(8);

beforeEach(() => {
  revalidateTag.mockReset();
  vi.stubEnv("PUBLIC_ORIGIN", "https://toko.example");
  vi.stubEnv("REVALIDATE_SECRET", SECRET);
});

const call = async (authorization?: string, body?: string) => {
  const { POST } = await import("./route");
  const headers = new Headers();
  if (authorization !== undefined) headers.set("authorization", authorization);
  return POST(
    new Request("http://127.0.0.1:3000/internal/revalidate", {
      method: "POST",
      headers,
      ...(body === undefined ? {} : { body }),
    }),
  );
};

describe("POST /internal/revalidate (TC-173, P9)", () => {
  it("expires_the_catalog_tag_for_the_right_secret_and_ignores_the_body", async () => {
    const response = await call(`Bearer ${SECRET}`, '{"tag":"lain"}');
    expect(response.status).toBe(204);
    expect(revalidateTag).toHaveBeenCalledExactlyOnceWith("catalog", { expire: 0 });
  });

  it("rejects_every_other_header_with_401_and_never_touches_the_cache", async () => {
    for (const header of [
      undefined,
      "",
      "Bearer",
      "Bearer ",
      `bearer ${SECRET}`,
      `Basic ${SECRET}`,
      SECRET,
      `Bearer ${SECRET}x`,
      `Bearer ${SECRET.slice(1)}`,
      "Bearer salah",
    ]) {
      const response = await call(header);
      expect(response.status, String(header)).toBe(401);
    }
    expect(revalidateTag).not.toHaveBeenCalled();
  });
});
