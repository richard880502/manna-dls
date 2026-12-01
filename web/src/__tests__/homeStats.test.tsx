import { act, renderHook, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { baseRoutes, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const STATS = "/api/home-stats";
const ACTIVITY = `${STATS}/worksheet-activity`;

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("shows personal metrics and lets the teacher switch to the cumulative view", async () => {
  signIn();
  let answerCumulative = () => {};
  const cumulative = new Promise<void>((resolve) => { answerCumulative = resolve; });
  mockApi({
    ...baseRoutes(),
    [`GET ${STATS}`]: async (call: MockCall) => {
      const all = call.url.endsWith("period=all");
      if (all) await cumulative;
      return {
        prompt_tokens: 4100, completion_tokens: 2000, reported_calls: 2, total_calls: 3,
        worksheet_count: all ? 12 : 3, active_seconds: 4021,
        features: [{ kind: "block_revise", count: 8 }, { kind: "mimic", count: 4 }],
      };
    },
  });
  renderApp("/");
  const section = await screen.findByRole("region", { name: "我的備課統計" });
  const quickStart = screen.getByRole("region", { name: "快速開始" });
  expect(section.compareDocumentPosition(quickStart)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  const stats = within(section);
  expect(await stats.findByText("1 小時 7 分")).toBeInTheDocument();
  expect(stats.queryByText("統計怎麼算")).not.toBeInTheDocument();
  expect(stats.getByText("6,100")).toBeInTheDocument();
  expect(stats.getByText("2 / 3 次有回報")).toBeInTheDocument();
  expect(within(stats.getByRole("list", { name: "使用次數排名" })).getAllByRole("listitem")[0])
    .toHaveTextContent("改這一區8 次");
  expect(stats.getByRole("button", { name: "近 30 天" })).toHaveAttribute("aria-pressed", "true");
  await userEvent.click(stats.getByRole("button", { name: "累計" }));
  // While the other period loads, the last figures stay where they were instead of a loading line.
  expect(stats.getByRole("button", { name: "累計" })).toHaveAttribute("aria-pressed", "true");
  expect(section).toHaveAttribute("aria-busy", "true");
  expect(stats.queryByText("讀取備課統計…")).not.toBeInTheDocument();
  expect(stats.getByText("3")).toBeInTheDocument();
  answerCumulative();
  expect(await stats.findByText("12")).toBeInTheDocument();
  expect(section).toHaveAttribute("aria-busy", "false");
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
