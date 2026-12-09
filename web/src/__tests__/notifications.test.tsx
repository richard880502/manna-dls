import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, expect, it, vi } from "vitest";
import type { NotificationItem } from "../api/types";
import { NotificationBell } from "../components/shell/NotificationBell";
import { relativeTime } from "../lib/time";
import { mockApi } from "../test/mockApi";
import type { MockCall } from "../test/mockApi";

const hoursAgo = (h: number) => new Date(Date.now() - h * 3600_000).toISOString();

const items: NotificationItem[] = [
  { id: 4, kind: "core_revision_due", payload: { unit_id: 7, unit_title: "單元乙" }, created_at: hoursAgo(50), read_at: null },
  { id: 3, kind: "reflection_due", payload: { run_id: 9, unit_id: 1, unit_title: "單元甲", lesson_title: "第一課" }, created_at: hoursAgo(26), read_at: null },
  { id: 2, kind: "sticker", payload: { worksheet_id: 5, title: "雨傘", sticker: "thank_you" }, created_at: hoursAgo(5), read_at: null },
  { id: 1, kind: "borrowed", payload: { worksheet_id: 5, title: "雨傘" }, created_at: hoursAgo(2), read_at: "2026-12-01T00:00:00Z" },
];

function bell(list: NotificationItem[]) {
  // The server keeps the marks, so the GET after a mark-read answers the read list.
  let stored = list;
  const mock = mockApi({
    "GET /api/notifications": () => ({ items: stored, unread: stored.filter((n) => n.read_at === null).length }),
    "POST /api/notifications/read": (call: MockCall) => {
      const upToId = (call.body as { up_to_id?: number } | undefined)?.up_to_id ?? 0;
      const stamp = new Date().toISOString();
      const marked = stored.filter((n) => n.read_at === null && n.id <= upToId).length;
      stored = stored.map((n) => (n.read_at === null && n.id <= upToId ? { ...n, read_at: stamp } : n));
      return { marked, unread: 0 };
    },
  });
  render(<MemoryRouter><NotificationBell /></MemoryRouter>);
  return mock;
}

afterEach(() => vi.restoreAllMocks());

it("shows the unread count on the bell", async () => {
  bell(items);
  expect(await screen.findByRole("button", { name: "通知，3 則未讀" })).toBeInTheDocument();
  expect(screen.getByText("3")).toBeInTheDocument();
});

it("opens a list with a plain line and relative time per kind, and marks the shown ones read", async () => {
  const user = userEvent.setup();
  const mock = bell(items);
  await user.click(await screen.findByRole("button", { name: "通知，3 則未讀" }));
  const panel = screen.getByRole("region", { name: "通知" });
  const list = within(panel);
  expect(list.getByText("有老師借用了〈雨傘〉")).toBeInTheDocument();
  expect(list.getByText("〈單元甲・第一課〉的課上完了，來補寫課後反思吧")).toBeInTheDocument();
  expect(list.getByText("〈單元乙〉教完一陣子了，來修訂單元想法吧")).toBeInTheDocument();
  expect(list.getByText("2 小時前")).toBeInTheDocument();
  expect(list.getByText("2 天前")).toBeInTheDocument();
  expect(list.getByRole("link", { name: /課後反思/ })).toHaveAttribute("href", "/runs/9/review");
  expect(list.getByRole("link", { name: /修訂單元想法/ })).toHaveAttribute("href", "/units/7/core?revise=1");
  expect(list.getByRole("link", { name: /借用了/ })).toHaveAttribute("href", "/worksheets/5");
  expect(list.getByRole("link", { name: /送了/ })).toHaveAttribute("href", "/community?tab=mine&worksheet=5");
  expect(mock.lastBody("POST", "/api/notifications/read")).toEqual({ up_to_id: 4 });
  // The badge is gone at once, the new lines stay marked while the list is open.
  expect(list.getAllByRole("listitem")[0]).toHaveClass("bell-item-new");
  expect(await screen.findByRole("button", { name: "通知" })).toBeInTheDocument();
});

it.each([
  { note: "with the sticker", payload: { worksheet_id: 5, title: "雨傘", sticker: "thank_you" }, words: /有老師送了/, label: "謝謝分享" },
  { note: "an older one without it", payload: { worksheet_id: 5, title: "雨傘" }, words: /有老師送了貼紙給〈雨傘〉/, label: null },
])("words a sticker line ($note)", async ({ payload, words, label }) => {
  const user = userEvent.setup();
  bell([{ id: 2, kind: "sticker", payload, created_at: hoursAgo(5), read_at: null }]);
  await user.click(await screen.findByRole("button", { name: "通知，1 則未讀" }));
  const list = within(screen.getByRole("region", { name: "通知" }));
  expect(list.getByText(words)).toBeInTheDocument();
  if (label !== null) expect(list.getByText(label)).toBeInTheDocument();
  expect(list.getByRole("link", { name: /送了/ })).toHaveAttribute("href", "/community?tab=mine&worksheet=5");
});

it("says so when there is nothing", async () => {
  const user = userEvent.setup();
  const mock = bell([]);
  await user.click(await screen.findByRole("button", { name: "通知" }));
  expect(screen.getByText("目前沒有新通知")).toBeInTheDocument();
  expect(mock.callsTo("POST", "/api/notifications/read")).toHaveLength(0);
});

it("words relative times", () => {
  const now = Date.parse("2026-12-10T12:00:00Z");
  const ago = (ms: number) => new Date(now - ms).toISOString();
  expect(relativeTime(ago(10_000), now)).toBe("剛剛");
  expect(relativeTime(ago(5 * 60_000), now)).toBe("5 分鐘前");
  expect(relativeTime(ago(3 * 3600_000), now)).toBe("3 小時前");
  expect(relativeTime(ago(3 * 86400_000), now)).toBe("3 天前");
});
