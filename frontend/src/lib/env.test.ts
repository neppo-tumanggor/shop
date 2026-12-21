import { describe, expect, it } from "vitest";

import { ConfigError, parseServerEnv } from "./env";

const ok = { PUBLIC_ORIGIN: "https://toko.example" };

describe("parseServerEnv (TC-110)", () => {
  it("uses_the_loopback_default_for_the_api", () => {
    const env = parseServerEnv(ok);
    expect(env.apiInternalUrl.href).toBe("http://127.0.0.1:8080/");
    expect(env.publicOrigin.origin).toBe("https://toko.example");
  });

  it("accepts_loopback_hosts_and_localhost_http_origin", () => {
    for (const host of ["http://127.0.0.1:9000", "http://[::1]:9000", "http://localhost:8080"]) {
      expect(() => parseServerEnv({ ...ok, API_INTERNAL_URL: host })).not.toThrow();
    }
    expect(() => parseServerEnv({ PUBLIC_ORIGIN: "http://localhost:3000" })).not.toThrow();
  });

  it("rejects_public_api_urls_unless_explicitly_allowed", () => {
    const bad = { ...ok, API_INTERNAL_URL: "http://api.internal.example:8080" };
    expect(() => parseServerEnv(bad)).toThrow(ConfigError);
    expect(() => parseServerEnv({ ...bad, API_ALLOW_PUBLIC_URL: "1" })).not.toThrow();
  });

  it("rejects_bad_origins", () => {
    for (const origin of [
      undefined,
      "",
      "http://toko.example",
      "https://toko.example/path",
      "ftp://x",
      "not a url",
      "https://user:pw@toko.example",
    ]) {
      expect(() => parseServerEnv({ PUBLIC_ORIGIN: origin })).toThrow(ConfigError);
    }
  });

  it("never_leaks_the_offending_value_in_the_message", () => {
    const secret = "https://user:topsecret@evil.example/pw";
    for (const source of [
      { PUBLIC_ORIGIN: secret },
      { ...ok, API_INTERNAL_URL: "http://tokenvalue123@api.example" },
      { ...ok, API_INTERNAL_URL: "http://nope.example/secretpath" },
    ]) {
      try {
        parseServerEnv(source);
        expect.unreachable();
      } catch (error) {
        const message = (error as Error).message;
        expect(message).not.toMatch(
          /topsecret|tokenvalue123|secretpath|evil\.example|nope\.example/,
        );
      }
    }
  });
});
