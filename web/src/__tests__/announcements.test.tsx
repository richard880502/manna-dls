// 更新公告: what teachers see. The pop-up ones open once on the home page; the bell keeps them all.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Announcement, NotificationItem } from "../api/types";
import { ABOUT_SEEN_KEY } from "../lib/storage";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const LIST = "/api/announcements";
const SEEN = "/api/announcements/seen";
const CONSENT = "/api/me/research-consent";
/** A teacher who has not answered the published 研究說明 (#710). */
const ASKED = {
  [`GET ${CONSENT}`]: {
    status: "pending",
    decided_at: null,
    version_no: null,
    statement: { version_no: 1, body: "研究目的", published_at: "2026-12-20T02:00:00Z" },
  },
};

// Each test uses its own ids: what was closed is remembered for as long as the module lives.
const item = (id: number, extra: Partial<Announcement> = {}): Announcement => ({
  id,
  title: `公告 ${id}`,
  body: `內容 ${id}`,
  popup: true,
  published_at: "2026-12-20T02:00:00Z",
  seen: false,
  ...extra,
});

const line = (announcementId: number): NotificationItem => ({
  id: 90,
  kind: "announcement",
  payload: { announcement_id: announcementId, title: `公告 ${announcementId}` },
  created_at: "2026-12-20T02:00:00Z",
  read_at: null,
});

function open(path: string, items: Announcement[], extra: Record<string, unknown> = {}) {
  signIn();
  const api = mockApi({ ...baseRoutes(), [`GET ${LIST}`]: { items }, [`POST ${SEEN}`]: { ok: true }, ...extra });
  const view = renderApp(path);
  return { ...view, api, user: userEvent.setup() };
}

const dialog = () => screen.queryByRole("dialog", { name: "更新公告" });
const findDialog = async () => within(await screen.findByRole("dialog", { name: "更新公告" }));
const titles = (box: Awaited<ReturnType<typeof findDialog>>) =>
  box.getAllByRole("heading", { level: 3 }).map((h) => h.textContent);

describe("首頁的更新公告", () => {
  it("shows every unseen pop-up in one window, then records them and reads the bell again", async () => {
    const { api, user } = open("/", [item(3), item(2, { popup: false }), item(1), item(4, { seen: true })]);
    const box = await findDialog();
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(titles(box)).toEqual(["公告 3", "公告 1"]);
    // The window opens by itself, so its focus may move a moment after it is there.
    await waitFor(() => expect(box.getByRole("heading", { name: "公告 3" })).toHaveFocus());
    const before = api.callsTo("GET", "/api/notifications").length;
    await user.click(box.getByRole("button", { name: "知道了" }));
    expect(dialog()).not.toBeInTheDocument();
    expect(api.lastBody("POST", SEEN)).toEqual({ ids: [3, 1] });
    await waitFor(() => expect(api.callsTo("GET", "/api/notifications").length).toBeGreaterThan(before));
  });

  it("does not open again in the same visit when recording failed, and says nothing", async () => {
    const { api, user, router } = open("/", [item(11)], {
      [`POST ${SEEN}`]: respond(500, { error: { code: "internal", message: "伺服器發生錯誤" } }),
    });
    await findDialog();
    await user.keyboard("{Escape}");
    expect(api.lastBody("POST", SEEN)).toEqual({ ids: [11] });
    await router.navigate("/classes");
    expect(await screen.findByRole("heading", { name: "班級" })).toBeInTheDocument();
    await router.navigate("/");
    await waitFor(() => expect(api.callsTo("GET", LIST)).toHaveLength(2));
    expect(dialog()).not.toBeInTheDocument();
    expect(screen.queryByText("伺服器發生錯誤")).not.toBeInTheDocument();
  });

  it("leaves bell-only ones to the bell, and keeps them out of the home page's strip", async () => {
    const { api } = open("/", [item(21, { popup: false })], {
      "GET /api/notifications": { items: [line(21)], unread: 1 },
    });
    await waitFor(() => expect(api.callsTo("GET", LIST)).toHaveLength(1));
    expect(await screen.findByRole("button", { name: "通知，1 則未讀" })).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
    expect(screen.queryByText("更新公告：公告 21")).not.toBeInTheDocument();
  });

  it.each(["/prep", "/classes"])("asks for nothing on %s", async (path) => {
    const { api } = open(path, [item(31)]);
    await waitFor(() => expect(api.callsTo("GET", "/api/notifications")).not.toHaveLength(0));
    expect(dialog()).not.toBeInTheDocument();
    expect(api.callsTo("GET", LIST)).toHaveLength(0);
  });

  it("waits until 「關於蔓娜」 is closed", async () => {
    window.localStorage.removeItem(ABOUT_SEEN_KEY);
    const { api, user } = open("/", [item(41)]);
    const about = await screen.findByRole("dialog", { name: "關於蔓娜" });
    await waitFor(() => expect(api.callsTo("GET", LIST)).toHaveLength(1));
    expect(dialog()).not.toBeInTheDocument();
    await user.click(within(about).getByRole("button", { name: "知道了" }));
    await findDialog();
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
  });

  it("waits until the research question is answered or put off, and that waits for 「關於蔓娜」", async () => {
    window.localStorage.removeItem(ABOUT_SEEN_KEY);
    const { api, user } = open("/", [item(45)], ASKED);
    const about = await screen.findByRole("dialog", { name: "關於蔓娜" });
    await waitFor(() => expect(api.callsTo("GET", CONSENT)).toHaveLength(1));
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    await user.click(within(about).getByRole("button", { name: "知道了" }));
    const research = await screen.findByRole("dialog", { name: "研究資料使用" });
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    await user.click(within(research).getByRole("button", { name: "之後再說" }));
    await findDialog();
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(api.callsTo("PUT", CONSENT)).toHaveLength(0);
  });

  it("opened from the bell, asks nothing about research", async () => {
    const { api, user } = open("/?announcement=47", [item(47)], ASKED);
    await user.click((await findDialog()).getByRole("button", { name: "知道了" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(api.callsTo("GET", CONSENT)).toHaveLength(0);
  });

  it("opens the one a bell line names from another page, and nothing else", async () => {
    const { api, user, router } = open("/classes", [item(51), item(52, { popup: false, seen: true })], {
      "GET /api/notifications": { items: [line(52)], unread: 1 },
      "POST /api/notifications/read": { marked: 1, unread: 0 },
    });
    await user.click(await screen.findByRole("button", { name: "通知，1 則未讀" }));
    await user.click(screen.getByRole("link", { name: /更新公告：公告 52/ }));
    const box = await findDialog();
    expect(titles(box)).toEqual(["公告 52"]);
    await user.click(box.getByRole("button", { name: "關閉" }));
    expect(api.lastBody("POST", SEEN)).toEqual({ ids: [52] });
    expect(router.state.location.pathname).toBe("/");
    expect(router.state.location.search).toBe("");
    expect(dialog()).not.toBeInTheDocument();
  });

  it("says so when the one asked for has been withdrawn", async () => {
    const { api, user, router } = open("/?announcement=999", [item(61)]);
    const box = await findDialog();
    expect(box.getByText("找不到這則公告，可能已經收回了。")).toBeInTheDocument();
    expect(box.queryByRole("heading", { level: 3 })).not.toBeInTheDocument();
    await user.click(box.getByRole("button", { name: "知道了" }));
    expect(router.state.location.search).toBe("");
    expect(dialog()).not.toBeInTheDocument();
    expect(api.callsTo("POST", SEEN)).toHaveLength(0);
  });

  it("keeps line breaks and shows markup as text", async () => {
    const body = "第一行\n<b>第二行</b>";
    open("/", [item(71, { body })]);
    const box = await findDialog();
    const text = box.getByText(/第一行/);
    expect(text.textContent).toBe(body);
    expect(text).toHaveClass("announcement-text");
    expect(text.querySelector("b")).toBeNull();
  });

  it("shows nothing when the list cannot be read", async () => {
    const { api } = open("/", [], {
      [`GET ${LIST}`]: respond(500, { error: { code: "internal", message: "伺服器發生錯誤" } }),
    });
    await waitFor(() => expect(api.callsTo("GET", LIST)).toHaveLength(1));
    expect(dialog()).not.toBeInTheDocument();
    expect(screen.queryByText("伺服器發生錯誤")).not.toBeInTheDocument();
  });
});
