import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { NotificationItem, PrepTurn } from "../api/types";
import { expectWorksheet, worksheetDone } from "../lib/notifications";
import { prepConfig } from "../lib/prep";
import { NOTICE_SEEN_KEY } from "../lib/storage";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { baseRoutes, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const LIST = "/api/notifications";

const note = (id: number, extra: Partial<NotificationItem> = {}): NotificationItem => ({
  id,
  kind: "worksheet_ready",
  payload: { worksheet_id: 7, title: "雨傘", prep_session_id: 3 },
  created_at: "2026-12-14T00:00:00Z",
  read_at: null,
  ...extra,
});

let visibility: DocumentVisibilityState = "visible";
function setVisibility(next: DocumentVisibilityState) {
  visibility = next;
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  act(() => void document.dispatchEvent(new Event("visibilitychange")));
}

/** The app on 班級, with a notification list the test changes. */
async function app(initial: NotificationItem[] = []) {
  signIn();
  const server = { items: initial };
  const api = mockApi({
    ...baseRoutes(),
    [`GET ${LIST}`]: () => ({ items: server.items, unread: server.items.filter((n) => !n.read_at).length }),
    "POST /api/notifications/read": (call: MockCall) => {
      const ids = (call.body as { ids?: number[] }).ids ?? [];
      server.items = server.items.map((n) => (ids.includes(n.id) ? { ...n, read_at: "2026-12-14T00:02:00Z" } : n));
      return { marked: ids.length, unread: server.items.filter((n) => !n.read_at).length };
    },
  });
  const view = renderApp("/classes");
  await waitFor(() => expect(api.callsTo("GET", LIST).length).toBeGreaterThan(0));
  await act(async () => {});
  /** The tab is left and looked at again, which reads the list. */
  const comeBack = async (items: NotificationItem[]) => {
    server.items = items;
    setVisibility("hidden");
    setVisibility("visible");
    await act(async () => {});
  };
  return { ...view, api, server, comeBack };
}

const region = () => screen.getByRole("region", { name: "學習單完成通知" });
const popped = () => within(region()).queryAllByRole("link", { name: "打開學習單" });

afterEach(() => {
  setVisibility("visible");
  vi.useRealTimers();
});

describe("學習單做好的彈出通知 (#631)", () => {
  it("says nothing about old news on the first look ever", async () => {
    await app([note(3)]);
    expect(popped()).toHaveLength(0);
    expect(window.localStorage.getItem(NOTICE_SEEN_KEY)).toBe("3");
  });

  it("pops up once for a new worksheet, with a link to it", async () => {
    const { comeBack } = await app();
    await comeBack([note(1)]);
    await waitFor(() => expect(popped()).toHaveLength(1));
    expect(within(region()).getByText("〈雨傘〉做好了")).toBeInTheDocument();
    expect(popped()[0]).toHaveAttribute("href", "/worksheets/7");
    await comeBack([note(1)]);
    expect(popped()).toHaveLength(1);
  });

  it("does not pop up for other kinds, and shows one already read on a later look", async () => {
    const { comeBack } = await app();
    const announcement = note(4, { kind: "announcement", payload: { announcement_id: 5, title: "新功能" } });
    await comeBack([note(1, { kind: "borrowed" }), note(2, { read_at: "2026-12-14T00:01:00Z" }), announcement]);
    await waitFor(() => expect(popped()).toHaveLength(1));
    expect(within(region()).queryByText(/借用/)).toBeNull();
    expect(within(region()).queryByText(/新功能/)).toBeNull();
  });

  it("on a page just opened shows only the unread ones since the last look", async () => {
    window.localStorage.setItem(NOTICE_SEEN_KEY, "1");
    await app([
      note(3, { read_at: "2026-12-14T00:01:00Z", payload: { worksheet_id: 9, title: "別台看過" } }),
      note(2),
      note(1),
    ]);
    await waitFor(() => expect(popped()).toHaveLength(1));
    expect(within(region()).getByText("〈雨傘〉做好了")).toBeInTheDocument();
  });

  it("waits while the tab is hidden", async () => {
    const { server, api } = await app();
    setVisibility("hidden");
    server.items = [note(1)];
    const asked = api.callsTo("GET", LIST).length;
    act(() => worksheetDone());
    act(() => void window.dispatchEvent(new Event("focus")));
    await act(async () => {});
    expect(api.callsTo("GET", LIST)).toHaveLength(asked);
    expect(popped()).toHaveLength(0);
    setVisibility("visible");
    await waitFor(() => expect(popped()).toHaveLength(1));
  });

  it("shows three at most, the newest first, and closes", async () => {
    const user = userEvent.setup();
    const { comeBack } = await app();
    const made = [4, 3, 2, 1].map((id) => note(id, { payload: { worksheet_id: id, title: `單${id}` } }));
    await comeBack(made);
    await waitFor(() => expect(popped()).toHaveLength(3));
    expect(popped().map((l) => l.getAttribute("href"))).toEqual(["/worksheets/4", "/worksheets/3", "/worksheets/2"]);
    await user.click(within(region()).getAllByRole("button", { name: "關閉通知" })[0]!);
    expect(popped().map((l) => l.getAttribute("href"))).toEqual(["/worksheets/3", "/worksheets/2"]);
  });

  it.each([
    ["closed", () => within(region()).getByRole("button", { name: "關閉通知" })],
    ["opened", () => popped()[0]!],
  ])("marks a notice read at once when it is %s", async (_, control) => {
    const user = userEvent.setup();
    const { comeBack, api } = await app();
    await comeBack([note(1)]);
    expect(await screen.findByRole("button", { name: "通知，1 則未讀" })).toBeInTheDocument();
    await user.click(control());
    expect(api.lastBody("POST", "/api/notifications/read")).toEqual({ ids: [1] });
    expect(await screen.findByRole("button", { name: "通知" })).toBeInTheDocument();
    expect(popped()).toHaveLength(0);
  });

  it("goes after 20 seconds, not counting the time the pointer is on it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTimeAsync });
    const { comeBack, api } = await app();
    await comeBack([note(1)]);
    await waitFor(() => expect(popped()).toHaveLength(1));
    await user.hover(within(region()).getByText("〈雨傘〉做好了"));
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(popped()).toHaveLength(1);
    await user.unhover(within(region()).getByText("〈雨傘〉做好了"));
    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(popped()).toHaveLength(1);
    await act(() => vi.advanceTimersByTimeAsync(6_000));
    expect(popped()).toHaveLength(0);
    // Nobody acted on it: it stays unread in the bell.
    expect(api.callsTo("POST", "/api/notifications/read")).toHaveLength(0);
    expect(screen.getByRole("button", { name: "通知，1 則未讀" })).toBeInTheDocument();
  });

  it("is kept back on the in-class console", async () => {
    const { comeBack, router } = await app();
    await comeBack([note(1)]);
    await waitFor(() => expect(popped()).toHaveLength(1));
    await act(() => router.navigate("/runs/1"));
    expect(popped()).toHaveLength(0);
    await act(() => router.navigate("/classes"));
    expect(popped()).toHaveLength(1);
  });

  it("asks every 10 seconds while a worksheet is being made, and at once when it is done", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { api } = await app();
    const asked = () => api.callsTo("GET", LIST).length;
    const before = asked();
    act(() => expectWorksheet());
    await act(() => vi.advanceTimersByTimeAsync(10_500));
    expect(asked()).toBe(before + 1);
    act(() => worksheetDone());
    expect(asked()).toBe(before + 2);
    await act(() => vi.advanceTimersByTimeAsync(30_000));
    expect(asked()).toBe(before + 2);
  });

  it("on the prep page asks at once when a run ends, and opens the sheet there, keeping the typed words", async () => {
    signIn();
    prepConfig.pollMs = 20;
    const user = userEvent.setup();
    const sheetTurn = (seq: number, worksheetId: number, extra: Partial<PrepTurn> = {}) =>
      prepTurn({
        id: 100 + seq,
        seq,
        kind: "worksheet",
        request: "做學習單",
        worksheet: { id: worksheetId, title: `單${worksheetId}`, version_no: 1, running: false },
        ...extra,
      });
    let done = false;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions/7": () =>
        prepSession([sheetTurn(1, 11), sheetTurn(2, 12, done ? {} : { status: "running" })], { running: !done }),
      [`GET ${LIST}`]: () => ({
        items: done ? [note(5, { payload: { worksheet_id: 11, title: "單11" } })] : [],
        unread: 0,
      }),
    });
    const { router } = renderApp("/prep/7");
    const picker = await screen.findByRole("combobox", { name: "學習單" });
    expect(picker).toHaveValue("102");
    const box = document.querySelector<HTMLTextAreaElement>(".prep-split-chat textarea")!;
    await user.type(box, "還沒送出的話");
    expect(popped()).toHaveLength(0);
    done = true;
    await waitFor(() => expect(popped()).toHaveLength(1));
    await user.click(popped()[0]!);
    expect(picker).toHaveValue("101");
    expect(router.state.location.pathname).toBe("/prep/7");
    expect(box).toHaveValue("還沒送出的話");
    expect(api.callsTo("POST", "/api/worksheets/11/prep-session")).toHaveLength(0);
  });
});
