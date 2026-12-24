import { act, renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useAction } from "../lib/useAction";

function deferred() {
  let resolve!: (value: string) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<string>((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
}

it("is busy while the work runs, drops a second call and keeps the error", async () => {
  const work = deferred();
  const second = vi.fn(async () => "second");
  const onStart = vi.fn();
  const { result } = renderHook(() => useAction());
  act(() => result.current.setError("old"));
  let first!: Promise<unknown>;
  act(() => {
    first = result.current.run(() => work.promise, { onStart });
  });
  expect(result.current.busy).toBe(true);
  expect(result.current.error).toBeNull();
  expect(onStart).toHaveBeenCalledOnce();

  await expect(result.current.run(second, { onStart })).resolves.toEqual({ ok: false, error: null });
  expect(second).not.toHaveBeenCalled();
  expect(onStart).toHaveBeenCalledOnce();

  await act(async () => work.reject(new Error("boom")));
  expect(result.current.busy).toBe(false);
  expect(result.current.error).not.toBeNull();
  await expect(first).resolves.toEqual({ ok: false, error: result.current.error });
});

it("stays busy after a success with keepBusyOnSuccess", async () => {
  const { result } = renderHook(() => useAction());
  await act(async () => {
    await expect(result.current.run(async () => "made", { keepBusyOnSuccess: true })).resolves.toEqual({ ok: true, value: "made" });
  });
  expect(result.current.busy).toBe(true);
});

it("reports nothing after unmount", async () => {
  const work = deferred();
  const { result, unmount } = renderHook(() => useAction());
  let pending!: Promise<unknown>;
  act(() => {
    pending = result.current.run(() => work.promise);
  });
  unmount();
  work.reject(new Error("late"));
  await expect(pending).resolves.toEqual({ ok: false, error: null });
  const after = vi.fn(async () => "after");
  await expect(result.current.run(after)).resolves.toEqual({ ok: false, error: null });
  expect(after).not.toHaveBeenCalled();
});
