// #313 B (onboarding setup): the home 「完成設定」 checklist and its 不用了, the welcome flow with
// and without the community, 個人設定 as the one place that gathers everything, the KeywordsEditor
// limits, and the links (account menu, empty 我的分享) that point a new teacher to the rest.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { openAccountMenu } from "../test/menus";
import {
  baseRoutes,
  mockApi,
  preferences,
  renderApp,
  signIn,
  type MockCall,
} from "../test/mockApi";

/** The four items in the order the home page lists them; only 「我的關鍵字」 is finished. */
const setupItems = [
  { id: "about", done: false },
  { id: "tags", done: true },
  { id: "preferences", done: false },
  { id: "habits", done: false },
];

const allDoneItems = [
  { id: "about", done: true },
  { id: "tags", done: true },
  { id: "preferences", done: true },
  { id: "habits", done: true },
];

/** Four keywords, i.e. MAX_TAGS, so the editor has to stop accepting new ones. */
const fourTags = [
  { id: 1, label: "高二英文" },
  { id: 2, label: "技高" },
  { id: 3, label: "閱讀理解" },
  { id: 4, label: "學測作文" },
];

/** A card with nothing turned on: the welcome step must render without asking for anything else. */
const myCard = {
  research_id: "T-2026-001",
  public_name: null,
  card_key: "c1",
  avatar: null,
  intro: "",
  show_intro: false,
  stage: "",
  show_stage: false,
  subject: "",
  show_subject: false,
  show_years: false,
  years: null,
  tags: [],
  hidden: false,
  text_shown: true,
};

/** One unshared worksheet, so 我的分享 shows its empty hint instead of a list. */
const mineItem = {
  id: 31,
  title: "我的學習單",
  updated_at: "2026-11-21T08:00:00Z",
  shared: false,
  shared_at: null,
  name: null,
  allow_remix: true,
  saves: 0,
  remixes: 0,
  output: "worksheet",
  levels: ["standard"],
  cover: null,
  hidden: false,
  note: "",
  links: [],
  images: [],
};

/** Tags come back renumbered from the labels we sent, like the real endpoint does. */
const saveTags = (call: MockCall) => ({
  tags: (call.body as { tags: string[] }).tags.map((label, i) => ({ id: i + 1, label })),
});

describe("onboarding setup (#313 B)", () => {
  it("首頁 shows 完成設定 with what is left, links each item, and 不用了 hides it for good", async () => {
    const user = userEvent.setup();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/setup": () => ({ dismissed: false, items: setupItems }),
      "PUT /api/me/setup": (call: MockCall) => ({
        dismissed: (call.body as { dismissed: boolean }).dismissed,
        items: setupItems,
      }),
    });
    signIn();
    const { unmount } = renderApp("/");

    const region = await screen.findByRole("region", { name: "完成設定" });
    expect(within(region).getByText("已完成 1／4")).toBeTruthy();
    await user.click(within(region).getByRole("button", { name: "展開" }));

    expect(
      within(region).getByRole("link", { name: "關於你：稱呼、開始任教學年度" }).getAttribute("href"),
    ).toBe("/settings#about");
    // A finished item is still readable but is no longer a link: there is nothing left to do.
    expect(within(region).queryByRole("link", { name: "我的關鍵字" })).toBeNull();
    expect(within(region).getByText("我的關鍵字")).toBeTruthy();
    expect(within(region).getByRole("link", { name: "我的備課偏好" }).getAttribute("href")).toBe(
      "/settings/preferences",
    );

    await user.click(within(region).getByRole("button", { name: "不用了" }));
    expect(api.lastBody("PUT", "/api/me/setup")).toEqual({ dismissed: true });
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "完成設定" })).toBeNull(),
    );
    unmount();
  });

  it("首頁 shows 完成設定 closed on a first visit, and its items after 展開 (#566)", async () => {
    const user = userEvent.setup();
    mockApi({
      ...baseRoutes(),
      "GET /api/me/setup": () => ({ dismissed: false, items: setupItems }),
    });
    signIn();
    renderApp("/");

    const region = within(await screen.findByRole("region", { name: "完成設定" }));
    expect(region.getByText("已完成 1／4")).toBeTruthy();
    expect(region.getByRole("button", { name: "展開" })).toBeTruthy();
    expect(region.queryByText("我的備課偏好")).toBeNull();
    expect(region.queryByRole("button", { name: "不用了" })).toBeNull();

    await user.click(region.getByRole("button", { name: "展開" }));
    expect(region.getByRole("link", { name: "我的備課偏好" })).toBeTruthy();
    expect(region.getByRole("button", { name: "收起" })).toBeTruthy();
  });

  it("首頁 shows no checklist once everything is done or it was put away", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/me/setup": () => ({ dismissed: false, items: allDoneItems }),
    });
    signIn();
    const allDone = renderApp("/");
    await screen.findByRole("heading", { level: 2, name: "今天想準備什麼？" });
    expect(screen.queryByRole("region", { name: "完成設定" })).toBeNull();
    allDone.unmount();

    mockApi({
      ...baseRoutes(),
      "GET /api/me/setup": () => ({ dismissed: true, items: [] }),
    });
    signIn();
    const putAway = renderApp("/");
    await screen.findByRole("heading", { level: 2, name: "今天想準備什麼？" });
    expect(screen.queryByRole("region", { name: "完成設定" })).toBeNull();
    putAway.unmount();
  });

  it("a new account walks through the welcome steps", async () => {
    const user = userEvent.setup();
    const api = mockApi({
      ...baseRoutes({ community_enabled: true }),
      "PUT /api/me/display-name": (call: MockCall) => ({
        display_name: (call.body as { display_name: string | null }).display_name,
      }),
      "PUT /api/me/preferences": (call: MockCall) => ({
        ...preferences(),
        answers: { ...preferences().answers, ...(call.body as { answers: object }).answers },
        version_no: 2,
      }),
      "PUT /api/me/tags": saveTags,
      "GET /api/community/my-card": () => myCard,
    });
    signIn();
    const { router, unmount } = renderApp("/welcome");

    await screen.findByRole("heading", { level: 1, name: "歡迎來到 Manna" });
    expect(screen.getByText("第 1 步，共 3 步：關於你")).toBeTruthy();

    await user.type(screen.getByRole("textbox", { name: "稱呼" }), "小林");
    await user.click(screen.getByRole("button", { name: "儲存，下一步" }));

    expect(api.lastBody("PUT", "/api/me/display-name")).toEqual({ display_name: "小林" });
    // Only the name changed here, so P1 must not be sent: her saved preferences stay untouched.
    expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(0);

    await screen.findByText("第 2 步，共 3 步：我的關鍵字");
    // The examples show once the current keywords are read.
    await user.click(await screen.findByRole("button", { name: "高二英文" }));
    expect(api.lastBody("PUT", "/api/me/tags")).toEqual({ tags: ["高二英文"] });
    const list = await screen.findByRole("list", { name: "我的關鍵字" });
    expect(within(list).getByText("高二英文")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "下一步" }));
    await screen.findByText("第 3 步，共 3 步：社群名片");
    // 略過 sits beside the card form's 儲存, which waits for the card to load.
    await user.click(await screen.findByRole("button", { name: "略過" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    unmount();
  });

  it("the welcome's card step fills in rows and finishes", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/community/my-card": () => myCard,
      "PUT /api/community/my-card": (call: MockCall) => ({ ...myCard, ...(call.body as object) }),
    });
    const { router, unmount } = renderApp("/welcome");

    await user.click(await screen.findByRole("button", { name: "略過" }));
    await user.click(await screen.findByRole("button", { name: "下一步" }));

    expect(await screen.findByText("第 3 步，共 3 步：社群名片")).toBeInTheDocument();

    await user.type(await screen.findByRole("textbox", { name: "科目" }), "英文");
    await user.click(
      within(screen.getByRole("group", { name: "誰看得到：科目" })).getByRole("radio", { name: "其他老師" }),
    );
    await user.click(screen.getByRole("button", { name: "儲存，完成" }));

    await waitFor(() => expect(mock.callsTo("PUT", "/api/community/my-card")).toHaveLength(1));
    expect(mock.lastBody("PUT", "/api/community/my-card")).toMatchObject({
      subject: "英文",
      show_subject: true,
    });
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/");
    });
    unmount();
  });

  it("without the community the welcome has two steps and 稍後再說 goes home", async () => {
    const user = userEvent.setup();
    mockApi(baseRoutes());
    signIn();
    const { unmount } = renderApp("/welcome");

    await screen.findByRole("heading", { level: 1, name: "歡迎來到 Manna" });
    expect(screen.getByText("第 1 步，共 2 步：關於你")).toBeTruthy();
    expect(screen.getByRole("link", { name: "稍後再說" }).getAttribute("href")).toBe("/");

    await user.click(screen.getByRole("button", { name: "略過" }));
    await screen.findByText("第 2 步，共 2 步：我的關鍵字");
    // The last step says 完成 instead of 下一步, and there is no card step at all.
    expect(screen.getByRole("button", { name: "完成" })).toBeTruthy();
    expect(screen.queryByText("第 3 步，共 2 步：社群名片")).toBeNull();
    unmount();
  });

  it("KeywordsEditor refuses a repeat and stops at four", async () => {
    const user = userEvent.setup();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/tags": () => ({ tags: [{ id: 1, label: "高二英文" }] }),
      "PUT /api/me/tags": saveTags,
    });
    signIn();
    const one = renderApp("/settings");

    // The box is there but disabled until her keywords are read; typing before that does nothing.
    const box = await screen.findByRole("textbox", { name: "新的關鍵字" });
    await waitFor(() => expect(box).toBeEnabled());
    await user.type(box, "高二英文{Enter}");
    expect(await screen.findByText("這個關鍵字已經有了。")).toBeTruthy();
    // A repeat is caught in the browser, so nothing is written over her real tags.
    expect(api.callsTo("PUT", "/api/me/tags")).toHaveLength(0);
    one.unmount();

    const full4 = mockApi({
      ...baseRoutes(),
      "GET /api/me/tags": () => ({ tags: fourTags }),
      "PUT /api/me/tags": saveTags,
    });
    signIn();
    const full = renderApp("/settings");

    const input = await screen.findByRole("textbox", { name: "新的關鍵字" });
    // The sidebar's 我的關鍵字 says the same, so look inside the editor only; the hint shows once
    // the four keywords are read (the box is disabled while loading too, so it proves nothing alone).
    const editor = input.closest("section");
    if (!editor) throw new Error("the keywords editor is not a section");
    expect(await within(editor).findByText("最多 4 個，先移除一個再新增。")).toBeTruthy();
    expect(input).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "移除「高二英文」" }));
    await waitFor(() =>
      expect(full4.lastBody("PUT", "/api/me/tags")).toEqual({
        tags: ["技高", "閱讀理解", "學測作文"],
      }),
    );
    full.unmount();
  });

  it("個人設定 gathers the profile, keywords and links, and brings the checklist back", async () => {
    const user = userEvent.setup();
    const api = mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/me/setup": () => ({ dismissed: true, items: [] }),
      "PUT /api/me/setup": () => ({ dismissed: false, items: [] }),
      "GET /api/community/my-card": myCard,
    });
    signIn();
    const { unmount } = renderApp("/settings");

    await screen.findByRole("heading", { level: 1, name: "個人設定" });
    for (const title of ["個人檔案", "我的關鍵字", "首頁的完成設定"]) {
      // 首頁的完成設定 waits for /api/me/setup.
      expect(await screen.findByRole("heading", { level: 2, name: title })).toBeTruthy();
    }
    // Without a 公開名稱 the card at the top says so and has no way to a card page yet; the fields
    // that used to be in a second card form are part of 個人檔案, whose 儲存 shows only once something changed.
    expect(await screen.findByRole("heading", { level: 2, name: "還沒有公開名稱" })).toBeTruthy();
    expect(screen.queryByRole("link", { name: "看看我的名片" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "你的名片" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "名片上的資訊" })).toBeNull();
    expect(await screen.findByRole("textbox", { name: "一句話介紹" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "儲存" })).toBeNull();
    // 備課偏好 is its own tab of 個人設定 now, reached from the 「個人設定的分頁」 nav.
    const tabs = screen.getByRole("navigation", { name: "個人設定的分頁" });
    expect(within(tabs).getByRole("link", { name: "備課偏好" }).getAttribute("href")).toBe(
      "/settings/preferences",
    );

    await user.click(screen.getByRole("button", { name: "在首頁再顯示" }));
    expect(await screen.findByText("首頁會再顯示「完成設定」。")).toBeTruthy();
    expect(api.lastBody("PUT", "/api/me/setup")).toEqual({ dismissed: false });
    unmount();
  });

  it("the account menu and the empty 我的分享 point the way", async () => {
    const user = userEvent.setup();
    mockApi(baseRoutes());
    signIn();
    const home = renderApp("/");
    await screen.findByRole("heading", { level: 2, name: "今天想準備什麼？" });
    await openAccountMenu(user);
    expect(screen.getByRole("link", { name: "個人設定" }).getAttribute("href")).toBe("/settings");
    home.unmount();

    mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/community/worksheets": () => ({ items: [], total: 0, limit: 24, offset: 0 }),
      "GET /api/community/saves": () => ({ items: [], total: 0, limit: 24, offset: 0 }),
      "GET /api/community/mine": () => ({ items: [mineItem], total: 1, limit: 24, offset: 0 }),
    });
    signIn();
    const mine = renderApp("/community?tab=mine");

    const empty = await screen.findByText(/你還沒有分享學習單/);
    expect(within(empty).getByRole("link", { name: "我的備課" }).getAttribute("href")).toBe("/prep");
    mine.unmount();
  });
});
