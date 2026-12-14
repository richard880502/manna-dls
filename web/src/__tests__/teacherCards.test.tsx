// 老師名片 (#313): the name on a shared work links to that name's own card, the card lists only the
// works shared under that one 公開名稱, a teacher can report the personal part of a card, and the
// account menu shows her own small card. What her card shows is set in 個人設定 (settingsPage.test).
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, TeacherCard, WsSheet } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn, teacher } from "../test/mockApi";
import { openAccountMenu } from "../test/menus";

const sheet = (title = "The Umbrella Stand"): WsSheet => wsSheet("student", {
  title,
  level: "standard",
  version_code: null,
  blocks: [
    {
      id: "b1",
      kind: "activity",
      label: "A",
      title: "Paragraph 1: Find",
      instructions: "Read paragraph 1.",
      steps: [],
      steps_lead: "",
      vocabulary: [],
      supports: [],
      items: [{ id: "i-1", no: 1, answer_format: "簡答題", prompt: "Who put the stand outside?", options: [], lines: 2 }],
    },
  ],
});

const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11,
  title: "雨傘架的故事",
  owner_name: "T-2026-007",
  owner_key: "card-7",
  shared_at: "2026-11-20T08:00:00Z",
  saves: 2,
  remixes: 1,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: sheet(),
  ...overrides,
});

const page = (items: CommunityCard[]) => ({ items, total: items.length, limit: 24, offset: 0 });

const on = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/community/worksheets": page([card()]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": { items: [], total: 0, limit: 24, offset: 0 },
  ...extra,
});

/** 王老師's card: the profile is what she turned on, so 任教學段 stays null here. */
const teacherCard = (overrides: Partial<TeacherCard> = {}): TeacherCard => ({
  key: "card-7",
  name: "王老師",
  avatar: { preset: "leaf" },
  is_mine: false,
  profile: { intro: "喜歡用繪本帶閱讀", stage: null, subject: "英文", years: "4–7 年", tags: ["高二英文"] },
  worksheets: 1,
  resources: 0,
  ...overrides,
});

/** The routes of one card page: the card itself and the works shared under that name. */
const cardRoutes = (extra: Record<string, unknown> = {}) =>
  on({
    "GET /api/community/teachers/card-7": teacherCard(),
    "GET /api/community/teachers/card-7/worksheets": page([card()]),
    ...extra,
  });

describe("社群: the owner's name", () => {
  it("a named owner opens her card", async () => {
    signIn();
    mockApi(on({
      "GET /api/community/worksheets": page([
        card({ owner_key: "card-7" }),
        card({ id: 12, owner_name: "一位老師", owner_key: null }),
      ]),
    }));
    renderApp("/community");
    const link = await screen.findByRole("link", { name: "T-2026-007" });
    expect(link.getAttribute("href")).toBe("/community/teachers/card-7");
    // 「一位老師」 has no key, so it stays plain text and leads nowhere.
    expect(screen.queryByRole("link", { name: "一位老師" })).toBeNull();
  });
});

describe("老師名片", () => {
  it("the card page shows the name, the public profile and only that name's worksheets", async () => {
    signIn();
    const api = mockApi(cardRoutes());
    renderApp("/community/teachers/card-7");

    expect(await screen.findByRole("heading", { name: "王老師", level: 1 })).toBeTruthy();
    // A card is shared under one 公開名稱 now, so there is no 「用姓氏分享」 line any more.
    expect(screen.queryByText("用姓氏分享")).toBeNull();
    expect(screen.getByText("喜歡用繪本帶閱讀")).toBeTruthy();
    expect(screen.getByText("英文")).toBeTruthy();
    expect(screen.getByText("年資 4–7 年")).toBeTruthy();
    expect(screen.getByText("高二英文")).toBeTruthy();
    // She did not turn 任教學段 on, so the row is not drawn at all.
    expect(screen.queryByText("任教學段")).toBeNull();

    const list = await screen.findByRole("list", { name: "這個名字分享的學習單" });
    expect(within(list).queryByRole("heading", { name: "雨傘架的故事" })).not.toBeNull();
    expect(screen.getByText("這裡只列出用「王老師」分享的作品，匿名分享的不會列在這裡。")).toBeTruthy();
    expect(
      api.calls.some((call) => call.method === "GET" && call.path === "/api/community/teachers/card-7/worksheets"),
    ).toBe(true);

    const back = screen.getByRole("link", { name: "← 回到社群分享" });
    expect(back.getAttribute("href")).toBe("/community");
  });

  it("the card page uses 個人設定's header without the camera, the steps or 看看我的名片 (#341)", async () => {
    signIn();
    mockApi(cardRoutes({ "GET /api/community/teachers/card-7": teacherCard({ is_mine: true }) }));
    renderApp("/community/teachers/card-7");

    const heading = await screen.findByRole("heading", { name: /王老師/, level: 1 });
    const header = heading.closest(".tcard-head");
    expect(header?.firstElementChild?.classList.contains("tcard-cover")).toBe(true);
    // Name, then 學段 · 科目 · 年資 on one line, then the intro and the keywords.
    const facts = header?.querySelector(".tcard-facts");
    expect(facts?.textContent).toBe("英文 · 年資 4–7 年");
    expect(heading.compareDocumentPosition(facts as Node) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect((facts as Node).compareDocumentPosition(screen.getByText("喜歡用繪本帶閱讀")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // Even on her own card, the camera, the next steps and the way to the card page stay in 個人設定.
    expect(screen.queryByRole("button", { name: "換大頭貼" })).toBeNull();
    expect(header?.querySelector(".tcard-camera")).toBeNull();
    expect(screen.queryByRole("list", { name: "名片還可以加上" })).toBeNull();
    expect(screen.queryByRole("link", { name: "看看我的名片" })).toBeNull();
  });

  it("reports the personal part of a card with a note only", async () => {
    signIn();
    const api = mockApi(cardRoutes({
      "POST /api/community/teachers/card-7/report": { reported: true, already: false },
    }));
    const user = userEvent.setup();
    renderApp("/community/teachers/card-7");
    await screen.findByRole("heading", { name: "王老師", level: 1 });

    await user.click(screen.getByRole("button", { name: "回報" }));
    // A card report has no reason list: the note is the whole report.
    expect(screen.queryAllByRole("radio")).toEqual([]);
    await user.type(screen.getByLabelText("哪裡不適合？（可以不填）"), "名片上寫了學生的名字");
    await user.click(screen.getByRole("button", { name: "送出回報" }));

    expect(await screen.findByText(/已經送給主持人/)).toBeTruthy();
    expect(api.lastBody("POST", "/api/community/teachers/card-7/report")).toEqual({ note: "名片上寫了學生的名字" });
  });

  it("her own card says so and links to 個人設定", async () => {
    signIn();
    mockApi(cardRoutes({ "GET /api/community/teachers/card-7": teacherCard({ is_mine: true }) }));
    renderApp("/community/teachers/card-7");

    expect(await screen.findByText("這是你的名片，其他老師看到的就是這樣。")).toBeTruthy();
    const link = screen.getByRole("link", { name: "在個人設定修改" });
    expect(link.getAttribute("href")).toBe("/settings#about");
    // She cannot report her own card.
    expect(screen.queryByRole("button", { name: "回報" })).toBeNull();
  });

  it("an unknown card says it is not found", async () => {
    signIn();
    mockApi(cardRoutes({
      "GET /api/community/teachers/card-7": respond(404, { error: { code: "not_found", message: "找不到這張名片。" } }),
    }));
    renderApp("/community/teachers/card-7");

    expect(await screen.findByText("找不到這張名片。")).toBeTruthy();
    const back = screen.getByRole("link", { name: "← 回到社群分享" });
    expect(back.getAttribute("href")).toBe("/community");
  });
});

describe("帳號選單", () => {
  it("shows her card at the top and one 個人設定 link, and no 我的名片", async () => {
    signIn();
    mockApi(on({ "GET /api/me": { ...teacher, public_name: "王老師" } }));
    renderApp("/");
    const user = userEvent.setup();
    await screen.findByRole("navigation", { name: "主要導覽" });
    const menu = await openAccountMenu(user);

    const name = menu.getByText("王老師");
    expect(name.tagName.toLowerCase()).toBe("strong");
    expect(name.className).toContain("account-card-name");
    expect(menu.getByText("T-2026-001")).toBeTruthy();
    const link = menu.getByRole("link", { name: "個人設定" });
    expect(link.getAttribute("href")).toBe("/settings");
    // The 我的名片 link and the inline 稱呼／姓氏 forms are gone from the menu.
    expect(menu.queryByRole("link", { name: "我的名片" })).toBeNull();
    expect(menu.queryByRole("button", { name: "設定稱呼" })).toBeNull();
  });

  it("says 還沒有公開名稱 while she has not set one", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    const user = userEvent.setup();
    await screen.findByRole("navigation", { name: "主要導覽" });
    const menu = await openAccountMenu(user);

    expect(menu.getByText("還沒有公開名稱")).toBeTruthy();
    expect(menu.getByRole("link", { name: "個人設定" }).getAttribute("href")).toBe("/settings");
    expect(menu.queryByRole("link", { name: "我的名片" })).toBeNull();
  });
});
