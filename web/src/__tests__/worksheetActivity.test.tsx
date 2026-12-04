import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { mockApi, signIn } from "../test/mockApi";

const ACTIVITY = "/api/home-stats/worksheet-activity";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("records intervals only after foreground activity and stops at idle or blur", async () => {
  signIn();
  vi.useFakeTimers();
  const start = new Date("2026-11-28T01:00:00.000Z");
  vi.setSystemTime(start);
  let focused = false;
  vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const api = mockApi({ [`POST ${ACTIVITY}`]: null });
  const tracker = renderHook(() => useWorksheetActivity());
  act(() => {
    document.dispatchEvent(new Event("pointerdown"));
    vi.advanceTimersByTime(20_000);
  });
  expect(api.callsTo("POST", ACTIVITY)).toHaveLength(0);
  focused = true;
  act(() => {
    document.dispatchEvent(new Event("pointerdown"));
    vi.advanceTimersByTime(100_000);
  });
  const calls = () => api.callsTo("POST", ACTIVITY);
  expect(calls()[0]?.body).toEqual({
    started_at: "2026-11-28T01:00:20.000Z", ended_at: "2026-11-28T01:00:30.000Z",
  });
  expect(calls().at(-1)?.body).toMatchObject({ ended_at: "2026-11-28T01:01:20.000Z" });
  const before = calls().length;
  act(() => {
    document.dispatchEvent(new Event("keydown"));
    vi.advanceTimersByTime(2_000);
    window.dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(25_000);
  });
  expect(calls()).toHaveLength(before + 1);
  expect(calls().at(-1)?.body).toEqual({
    started_at: "2026-11-28T01:02:00.000Z", ended_at: "2026-11-28T01:02:02.000Z",
  });
  tracker.unmount();
});
