// 老師名片 (#313): the name on a shared work links to that name's own card, the card lists only the
// works shared under that one 公開名稱, a teacher can report the personal part of a card, and
// 個人設定 (/settings) is where she decides what her card shows. The preview at the top of 個人設定
// is the real card header, so the form and the preview are checked together through the app.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, MyCard, MyCardInput, TeacherCard, WsSheet } from "../api/types";
import { previewProfile } from "../components/community/MyCardEditor";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn, teacher, type MockCall } from "../test/mockApi";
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

const myCard = (overrides: Partial<MyCard> = {}): MyCard => ({
  research_id: "T-2026-001",
  public_name: "王老師",
  card_key: "card-7",
  avatar: { preset: "leaf" },
  intro: "", show_intro: false, stage: "", show_stage: false, subject: "", show_subject: false, show_years: false,
  years: "4–7 年",
  tags: [{ id: 101, label: "高二英文", on_card: false }, { id: 102, label: "閱讀", on_card: false }],
  hidden: false, text_shown: true, ...overrides,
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

/** The form as 名片上的資訊 sends it; only the fields a test cares about are overridden. */
const formInput = (overrides: Partial<MyCardInput> = {}): MyCardInput => ({
  intro: "", show_intro: false, stage: "", show_stage: false, subject: "", show_subject: false, show_years: false,
  card_tags: [], ...overrides,
});

/** The routes of one card page: the card itself and the works shared under that name. */
const cardRoutes = (extra: Record<string, unknown> = {}) =>
  on({
    "GET /api/community/teachers/card-7": teacherCard(),
    "GET /api/community/teachers/card-7/worksheets": page([card()]),
    ...extra,
  });

/** 個人設定 with the community on: the checklist state, her account and her card. */
const settingsRoutes = (extra: Record<string, unknown> = {}) =>
  on({
    "GET /api/me": { ...teacher, public_name: "王老師" },
    "GET /api/me/setup": { dismissed: false, items: [] },
    "GET /api/community/my-card": myCard(),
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
    expect(screen.getByText("4–7 年")).toBeTruthy();
    expect(screen.getByText("高二英文")).toBeTruthy();
    // She did not turn 任教學段 on, so the row is not drawn at all.
    expect(screen.queryByText("任教學段")).toBeNull();

    const list = await screen.findByRole("list", { name: "這個名字分享的學習單" });
    expect(within(list).queryByRole("heading", { name: "雨傘架的故事" })).not.toBeNull();
    expect(screen.getByText("這裡只列出用「王老師」分享的作品，匿名分享的不會列在這裡。")).toBeTruthy();
    expect(
      api.calls.some((call) => call.method === "GET" && call.path === "/api/community/teachers/card-7/worksheets"),
    ).toBe(true);

    const back = screen.getByRole("link", { name: "← 回到社群" });
    expect(back.getAttribute("href")).toBe("/community");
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
    expect(link.getAttribute("href")).toBe("/settings#card");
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
    const back = screen.getByRole("link", { name: "← 回到社群" });
    expect(back.getAttribute("href")).toBe("/community");
  });
});

describe("個人設定: 名片上的資訊", () => {
  it("off by default, the 你的名片 preview follows the form, and 儲存 sends the whole card", async () => {
    signIn();
    const api = mockApi(settingsRoutes({
      // The server answers with the card as it is now stored, so echo the body back.
      "PUT /api/community/my-card": (call: MockCall) => {
        const body = call.body as MyCardInput;
        return myCard({
          intro: body.intro,
          show_intro: body.show_intro,
          stage: body.stage,
          show_stage: body.show_stage,
          subject: body.subject,
          show_subject: body.show_subject,
          show_years: body.show_years,
          tags: myCard().tags.map((tag) => ({ ...tag, on_card: body.card_tags.includes(tag.id) })),
        });
      },
    }));
    const user = userEvent.setup();
    renderApp("/settings");

    expect(await screen.findByRole("heading", { name: "個人設定", level: 1 })).toBeTruthy();
    // The preview is the real card header, so it carries her 公開名稱 and nothing else yet.
    const preview = await screen.findByRole("region", { name: "你的名片" });
    expect(within(preview).getByRole("heading", { name: "王老師", level: 3 })).toBeTruthy();
    // The form waits for the card to load.
    await screen.findByLabelText("一句話介紹");

    await user.type(screen.getByLabelText("一句話介紹"), "喜歡用繪本帶閱讀");
    // Typing alone changes nothing: the item is public only once 「放上名片」 is ticked.
    expect(within(preview).queryByText("喜歡用繪本帶閱讀")).toBeNull();
    const [introOnCard] = screen.getAllByRole("checkbox", { name: "放上名片" });
    if (!introOnCard) throw new Error("no 放上名片 checkbox");
    await user.click(introOnCard);
    expect(within(preview).queryByText("喜歡用繪本帶閱讀")).not.toBeNull();

    await user.click(screen.getByRole("checkbox", { name: "高二英文" }));
    // 個人資料 has its own 儲存 above: this one belongs to 名片上的資訊.
    const cardForm = screen.getByRole("region", { name: "名片上的資訊" });
    await user.click(within(cardForm).getByRole("button", { name: "儲存" }));

    expect(await screen.findByText("已儲存。")).toBeTruthy();
    expect(api.lastBody("PUT", "/api/community/my-card")).toEqual({
      intro: "喜歡用繪本帶閱讀",
      show_intro: true,
      stage: "",
      show_stage: false,
      subject: "",
      show_subject: false,
      show_years: false,
      card_tags: [101],
    });
  });

  it("年資 cannot be ticked without a start year", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/community/my-card": myCard({ years: null }) }));
    renderApp("/settings");

    await screen.findByRole("heading", { name: "個人設定", level: 1 });
    const row = (await screen.findByText("年資")).closest(".mycard-row");
    expect(row).not.toBeNull();
    const years = within(row as HTMLElement).getByRole("checkbox", { name: "放上名片" });
    expect((years as HTMLInputElement).disabled).toBe(true);

    const link = screen.getByRole("link", { name: "先到「我的備課偏好」填開始任教學年度" });
    expect(link.getAttribute("href")).toBe("/preferences");
  });

  it("/community/my-card lands on 個人設定", async () => {
    signIn();
    mockApi(settingsRoutes());
    const { router } = renderApp("/community/my-card");

    expect(await screen.findByRole("heading", { name: "個人設定", level: 1 })).toBeTruthy();
    await waitFor(() => expect(router.state.location.pathname).toBe("/settings"));
    // The card form is the section the old /community/my-card page was.
    expect(screen.getByRole("heading", { name: "名片上的資訊", level: 2 })).toBeTruthy();
  });
});

describe("previewProfile", () => {
  const filled = formInput({
    intro: "喜歡用繪本帶閱讀", show_intro: true,
    stage: "高中", show_stage: true,
    subject: "英文", show_subject: true,
    show_years: true,
    card_tags: [101],
  });

  it("shows nothing when the PI hid the card", () => {
    expect(previewProfile(filled, myCard({ hidden: true }))).toBeNull();
  });

  it("keeps only 年資 while the community's 說明文字與資源 switch is off", () => {
    expect(previewProfile(filled, myCard({ text_shown: false }))).toEqual({
      intro: null,
      stage: null,
      subject: null,
      years: "4–7 年",
      tags: [],
    });
  });

  it("shows nothing for a form she has not touched", () => {
    expect(previewProfile(formInput(), myCard())).toBeNull();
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
