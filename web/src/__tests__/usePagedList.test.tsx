import { act, renderHook, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { usePagedList } from "../lib/usePagedList";

it("keeps the previous rows while changing filters and ignores a stale next page", async () => {
  type Page = { items: string[]; next: number | null };
  let finishOld!: (page: Page) => void;
  let finishNew!: (page: Page) => void;
  const oldPage = new Promise<Page>((resolve) => { finishOld = resolve; });
  const newPage = new Promise<Page>((resolve) => { finishNew = resolve; });
  const fetch = vi.fn((key: string, offset: number): Promise<Page> => {
    if (key === "new") return newPage;
    if (offset > 0) return oldPage;
    return Promise.resolve({ items: ["first"], next: 1 });
  });

  const { result, rerender } = renderHook(
    ({ key }) => usePagedList({ key, first: 0, keepPrevious: true, fetchPage: (offset) => fetch(key, offset) }),
    { initialProps: { key: "old" } },
  );
  await waitFor(() => expect(result.current.items).toEqual(["first"]));
  act(() => {
    result.current.more();
    result.current.more();
  });
  await waitFor(() => expect(fetch).toHaveBeenCalledWith("old", 1));
  expect(fetch.mock.calls.filter(([key, offset]) => key === "old" && offset === 1)).toHaveLength(1);

  rerender({ key: "new" });
  expect(result.current.items).toEqual(["first"]);
  expect(result.current.loading).toBe(true);
  await act(async () => finishNew({ items: ["new filter row"], next: null }));
  await act(async () => finishOld({ items: ["stale next row"], next: 2 }));
  expect(result.current.items).toEqual(["new filter row"]);
  expect(result.current.hasMore).toBe(false);
});
