// 個人設定 (#317): settings only. Each field shows once and says who sees it, each card item has its
// own 「放上名片」, one 儲存 saves what changed (and, after a failure, only what is still missing),
// keyword ticks save at once, and her card opens from 「看看其他老師看到的名片」.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { MyCard, MyCardInput } from "../api/types";
import { baseRoutes, mockApi, preferences, renderApp, respond, signIn, teacher, type MockCall } from "../test/mockApi";

const myCard = (overrides: Partial<MyCard> = {}): MyCard => ({
  research_id: "T-2026-001",
  public_name: "王老師",
  card_key: "card-7",
  avatar: { preset: "leaf" },
  intro: "", show_intro: false, stage: "", show_stage: false, subject: "", show_subject: false, show_years: false,
  years: null,
  tags: [{ id: 101, label: "高二英文", on_card: false }, { id: 102, label: "閱讀", on_card: false }],
  hidden: false, text_shown: true, ...overrides,
});

/** The server answers PUT my-card with the card as now stored, so echo the body back. */
const echoCard = (call: MockCall) => {
  const body = call.body as MyCardInput;
  const { card_tags, ...fields } = body;
  return myCard({ ...fields, tags: myCard().tags.map((tag) => ({ ...tag, on_card: card_tags.includes(tag.id) })) });
};

/** 個人設定 with the community on and a 公開名稱 already saved. */
const settingsRoutes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/me": { ...teacher, public_name: "王老師" },
  "GET /api/me/setup": { dismissed: false, items: [] },
  "GET /api/me/tags": { tags: [{ id: 101, label: "高二英文" }, { id: 102, label: "閱讀" }] },
  "GET /api/community/my-card": myCard(),
  "PUT /api/community/my-card": echoCard,
  ...extra,
});

describe("個人設定 (#317)", () => {
  it("has no card preview: her card opens from 看看其他老師看到的名片, and each field shows once", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    // The card, the tags and the preferences all arrive after the first render.
    await screen.findByRole("textbox", { name: "一句話介紹" });

    expect(screen.getByRole("heading", { name: "個人設定", level: 1 })).toBeInTheDocument();

    // The old card preview is gone: no region and no heading named 你的名片 or 名片上的資訊.
    expect(screen.queryByRole("region", { name: "你的名片" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "你的名片" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "名片上的資訊" })).toBeNull();

    // Her card opens from a link instead of sitting on the page.
    expect(screen.getByRole("link", { name: "看看其他老師看到的名片" })).toHaveAttribute(
      "href",
      "/community/teachers/card-7",
    );

    // Every field appears exactly once.
    for (const name of ["稱呼", "公開名稱", "一句話介紹", "任教學段", "科目"]) {
      expect(screen.getAllByRole("textbox", { name })).toHaveLength(1);
    }
  });

  it("without a 公開名稱 the card button is off and says why", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me": { ...teacher, public_name: "" } }));
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    expect(screen.getByRole("button", { name: "看看其他老師看到的名片" })).toBeDisabled();
    expect(screen.getByText("填了公開名稱，其他老師才看得到你的名片。")).toBeInTheDocument();
  });

  it("says the card is not updated while 個人資料 has unsaved changes", async () => {
    signIn();
    const user = userEvent.setup();
    mockApi(settingsRoutes());
    renderApp("/settings");

    const intro = await screen.findByRole("textbox", { name: "一句話介紹" });
    expect(screen.queryByText("先儲存，名片才會更新。")).toBeNull();

    await user.type(intro, "喜歡用繪本帶閱讀");

    expect(await screen.findByText("先儲存，名片才會更新。")).toBeInTheDocument();
  });

  it("without the community there is no 公開名稱, 大頭貼 or 放上名片", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/me/tags": { tags: [{ id: 101, label: "高二英文" }] } });
    renderApp("/settings");

    // 稱呼 is always there; the keyword list tells us the tags have loaded.
    await screen.findByRole("textbox", { name: "稱呼" });
    await screen.findByRole("list", { name: "我的關鍵字" });

    expect(screen.queryByRole("link", { name: "看看其他老師看到的名片" })).toBeNull();
    expect(screen.queryByRole("button", { name: "看看其他老師看到的名片" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "公開名稱" })).toBeNull();
    expect(screen.queryByRole("button", { name: "太陽" })).toBeNull();
    expect(screen.queryAllByRole("checkbox", { name: /^放上名片/ })).toHaveLength(0);
  });

  it("個人資料 is one form with the page's only 儲存, and each 放上名片 names its item", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    expect(screen.getByRole("heading", { name: "個人資料", level: 2 })).toBeInTheDocument();
    const about = screen.getByRole("region", { name: "個人資料" });
    expect(within(about).getByRole("textbox", { name: "稱呼" })).toBeInTheDocument();
    expect(within(about).getByRole("textbox", { name: "公開名稱" })).toBeInTheDocument();
    expect(within(about).getByRole("button", { name: "太陽" })).toBeInTheDocument();
    expect(within(about).getByRole("textbox", { name: "一句話介紹" })).toBeInTheDocument();
    expect(within(about).getByRole("textbox", { name: "任教學段" })).toBeInTheDocument();
    expect(within(about).getByRole("textbox", { name: "科目" })).toBeInTheDocument();
    expect(within(about).getByRole("spinbutton", { name: "開始任教的學年度" })).toBeInTheDocument();
    expect(within(about).getByRole("spinbutton", { name: "中間離開教職的年數" })).toBeInTheDocument();

    // One 儲存 for the whole page, in the same form as the fields it saves.
    expect(screen.getAllByRole("button", { name: "儲存" })).toHaveLength(1);
    const save = screen.getByRole("button", { name: "儲存" });
    expect(save.closest("form")).toBe(screen.getByRole("textbox", { name: "科目" }).closest("form"));

    // Every 「放上名片」 names its item for screen readers.
    for (const what of ["一句話介紹", "任教學段", "科目", "年資", "高二英文"]) {
      expect(screen.getByRole("checkbox", { name: `放上名片：${what}` })).toBeInTheDocument();
    }

    // The question code itself is not shown.
    expect(screen.queryByText("P1")).toBeNull();
  });

  it("年資 cannot go on the card without a start year", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    expect(screen.getByRole("checkbox", { name: "放上名片：年資" })).toBeDisabled();
    expect(screen.getByText(/填了開始任教學年度，才能把年資放上名片。/)).toBeInTheDocument();
  });

  it("with a start year, 年資 can go on the card and the band is named", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me/preferences": preferences({ teaching_start_year: 110 }) }));
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    // From 110 to 115 is 5 years, which the card shows as the band 「4–7 年」.
    expect(screen.getByText(/其他老師會看到年資「4–7 年」/)).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "放上名片：年資" })).toBeEnabled();
  });

  it("one 儲存 sends only what changed", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes());
    renderApp("/settings");

    const intro = await screen.findByRole("textbox", { name: "一句話介紹" });
    await user.type(intro, "喜歡用繪本帶閱讀");
    await user.click(screen.getByRole("checkbox", { name: "放上名片：一句話介紹" }));
    await user.click(screen.getByRole("button", { name: "儲存" }));

    expect(await screen.findByText("已儲存。")).toBeInTheDocument();

    expect(mock.callsTo("PUT", "/api/community/my-card")).toHaveLength(1);
    expect(mock.lastBody("PUT", "/api/community/my-card")).toEqual({
      intro: "喜歡用繪本帶閱讀",
      show_intro: true,
      stage: "",
      show_stage: false,
      subject: "",
      show_subject: false,
      show_years: false,
      card_tags: [],
    });
    // Nothing else changed, so nothing else is sent.
    expect(mock.callsTo("PUT", "/api/me/display-name")).toHaveLength(0);
    expect(mock.callsTo("PUT", "/api/me/public-name")).toHaveLength(0);
    expect(mock.callsTo("PUT", "/api/me/preferences")).toHaveLength(0);
  });

  it("after a part fails, 儲存 again resends only that part", async () => {
    signIn();
    const user = userEvent.setup();
    let fail = true;
    const mock = mockApi(
      settingsRoutes({
        "PUT /api/me/display-name": () => {
          if (fail) return respond(500, { error: { code: "internal", message: "伺服器出錯了" } });
          return { display_name: "小林" };
        },
      }),
    );
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });
    await user.type(screen.getByRole("textbox", { name: "稱呼" }), "小林");
    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "你好");
    await user.click(screen.getByRole("button", { name: "儲存" }));

    const message = await screen.findByText(/沒有存到：稱呼（/);
    expect(message).toHaveTextContent("其他的已經儲存。");
    expect(mock.callsTo("PUT", "/api/me/display-name")).toHaveLength(1);
    expect(mock.callsTo("PUT", "/api/community/my-card")).toHaveLength(1);

    // The saved part must not be sent again.
    fail = false;
    await user.click(screen.getByRole("button", { name: "儲存" }));

    await waitFor(() => {
      expect(mock.callsTo("PUT", "/api/me/display-name")).toHaveLength(2);
    });
    expect(mock.callsTo("PUT", "/api/community/my-card")).toHaveLength(1);
    expect(await screen.findByText("已儲存。")).toBeInTheDocument();
  });

  it("ticking a keyword saves at once without what 個人資料 has not saved", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });
    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "還沒存");

    await user.click(screen.getByRole("checkbox", { name: "放上名片：高二英文" }));

    await waitFor(() => {
      expect(screen.getByRole("checkbox", { name: "放上名片：高二英文" })).toBeChecked();
    });

    expect(mock.callsTo("PUT", "/api/community/my-card")).toHaveLength(1);
    // The card is sent as stored, so the unsaved 一句話介紹 is not included.
    expect(mock.lastBody("PUT", "/api/community/my-card")).toEqual({
      intro: "",
      show_intro: false,
      stage: "",
      show_stage: false,
      subject: "",
      show_subject: false,
      show_years: false,
      card_tags: [101],
    });
  });

  it("the old /community/my-card link lands on 個人設定#about", async () => {
    signIn();
    mockApi(settingsRoutes());
    const { router } = renderApp("/community/my-card");

    expect(await screen.findByRole("heading", { name: "個人設定", level: 1 })).toBeInTheDocument();
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/settings");
      expect(router.state.location.hash).toBe("#about");
    });
  });
});
