import { useQuery } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { ApiProblemError, unwrap, type ApiProblem } from "@/lib/api/problem";

import { AdminQueryProvider } from "./provider";
import { createQueryClient, shouldRetry } from "./query-client";

const problem = (status: number): ApiProblem => ({ status, code: "X", message: "m", fields: [] });

describe("unwrap", () => {
  it("returns_data_and_throws_ApiProblemError_for_problems", () => {
    expect(unwrap({ data: 5 })).toBe(5);
    expect(() => unwrap({ problem: problem(500) })).toThrow(ApiProblemError);
    try {
      unwrap({ problem: problem(422) });
    } catch (error) {
      expect((error as ApiProblemError).problem.status).toBe(422);
    }
  });
});

describe("shouldRetry", () => {
  it("retries_network_and_5xx_up_to_the_limit_only", () => {
    expect(shouldRetry(0, new ApiProblemError(problem(0)))).toBe(true);
    expect(shouldRetry(1, new ApiProblemError(problem(503)))).toBe(true);
    expect(shouldRetry(2, new ApiProblemError(problem(503)))).toBe(false);
    expect(shouldRetry(0, new ApiProblemError(problem(404)))).toBe(false);
    expect(shouldRetry(0, new ApiProblemError(problem(401)))).toBe(false);
    expect(shouldRetry(0, new Error("boom"))).toBe(false);
  });

  it("is_wired_into_the_default_options", () => {
    const client = createQueryClient();
    expect(client.getDefaultOptions().queries?.refetchOnWindowFocus).toBe(false);
    expect(client.getDefaultOptions().mutations?.retry).toBe(false);
  });
});

describe("AdminQueryProvider", () => {
  it("lets_components_run_queries", async () => {
    function Probe() {
      const query = useQuery({
        queryKey: ["x"],
        queryFn: () => Promise.resolve(unwrap({ data: "halo" })),
      });
      return <p>{query.data ?? "memuat"}</p>;
    }
    render(
      <AdminQueryProvider>
        <Probe />
      </AdminQueryProvider>,
    );
    await waitFor(() => {
      expect(screen.getByText("halo")).toBeInTheDocument();
    });
  });
});
