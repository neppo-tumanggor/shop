import { act, renderHook } from "@testing-library/react";
import * as fc from "fast-check";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ApiProblem, Result } from "@/lib/api/problem";

import { useApiForm } from "./use-api-form";
import { useCountdown } from "./use-countdown";

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("useCountdown (P7)", () => {
  it("reaches_zero_after_exactly_n_seconds_and_never_goes_negative", async () => {
    await fc.assert(
      fc.property(fc.integer({ min: 1, max: 40 }), (n) => {
        const { result, unmount } = renderHook(() => useCountdown());
        act(() => {
          result.current.start(n);
        });
        expect(result.current.remaining).toBe(n);
        for (let i = 1; i < n; i += 1) {
          act(() => {
            vi.advanceTimersByTime(1000);
          });
          expect(result.current.remaining).toBe(n - i);
        }
        act(() => {
          vi.advanceTimersByTime(1000);
        });
        expect(result.current.remaining).toBe(0);
        act(() => {
          vi.advanceTimersByTime(5000);
        });
        expect(result.current.remaining).toBe(0);
        unmount();
      }),
      { numRuns: 20 },
    );
  });
});

const problem = (over: Partial<ApiProblem>): ApiProblem => ({
  status: 422,
  code: "VALIDATION_FAILED",
  message: "Isian tidak valid",
  fields: [],
  ...over,
});

describe("useApiForm (P12)", () => {
  it("rejects_a_second_submit_while_the_first_is_running", async () => {
    const { result } = renderHook(() => useApiForm(["email"]));
    let release: (r: Result<number>) => void = () => undefined;
    const slow = vi.fn(() => new Promise<Result<number>>((resolve) => (release = resolve)));
    let first: Promise<unknown> = Promise.resolve();
    act(() => {
      first = result.current.run(slow);
    });
    expect(result.current.submitting).toBe(true);
    expect(result.current.blocked).toBe(true);
    let second: unknown = "pending";
    await act(async () => {
      second = await result.current.run(slow);
    });
    expect(second).toBeUndefined();
    expect(slow).toHaveBeenCalledTimes(1);
    await act(async () => {
      release({ data: 1 });
      await first;
    });
    expect(result.current.submitting).toBe(false);
  });

  it("maps_field_errors_and_form_level_messages", async () => {
    const { result } = renderHook(() => useApiForm(["email"]));
    await act(async () => {
      await result.current.run(() =>
        Promise.resolve({
          problem: problem({
            fields: [
              { field: "email", code: "INVALID_FORMAT" },
              { field: "ghost", code: "TOO_LONG" },
            ],
          }),
        } as Result<unknown>),
      );
    });
    expect(result.current.fieldErrors).toEqual({ email: "Format tidak sesuai" });
    expect(result.current.formErrors).toEqual(["Terlalu panjang"]);
  });

  it("shows_the_problem_message_when_there_are_no_field_details", async () => {
    const { result } = renderHook(() => useApiForm(["email"]));
    await act(async () => {
      await result.current.run(() =>
        Promise.resolve({
          problem: problem({ status: 500, message: "Kendala server" }),
        } as Result<unknown>),
      );
    });
    expect(result.current.formErrors).toEqual(["Kendala server"]);
  });

  it("starts_a_countdown_on_429_and_blocks_until_it_ends", async () => {
    const { result } = renderHook(() => useApiForm([]));
    await act(async () => {
      await result.current.run(() =>
        Promise.resolve({
          problem: problem({ status: 429, code: "AUTH_TOO_MANY_ATTEMPTS", retryAfterSeconds: 3 }),
        } as Result<unknown>),
      );
    });
    expect(result.current.retryIn).toBe(3);
    expect(result.current.blocked).toBe(true);
    for (let i = 0; i < 3; i += 1) {
      act(() => {
        vi.advanceTimersByTime(1000);
      });
    }
    expect(result.current.retryIn).toBe(0);
    expect(result.current.blocked).toBe(false);
  });

  it("clears_errors_before_the_next_attempt", async () => {
    const { result } = renderHook(() => useApiForm([]));
    await act(async () => {
      await result.current.run(() =>
        Promise.resolve({ problem: problem({ status: 500, message: "x" }) } as Result<unknown>),
      );
    });
    expect(result.current.formErrors).not.toEqual([]);
    await act(async () => {
      await result.current.run(() => Promise.resolve({ data: 1 } as Result<unknown>));
    });
    expect(result.current.formErrors).toEqual([]);
  });
});
