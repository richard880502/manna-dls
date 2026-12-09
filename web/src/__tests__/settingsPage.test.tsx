// 個人設定 (#317, #339): the settings page is a profile page — one row per field with a 「誰看得到」 switch,
// a header card that only shows what is saved, and a save bar that appears once something has changed.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { MyCard, MyCardInput, TeacherCard } from "../api/types";
import {
  baseRoutes,
  config,
  mockApi,
  preferences,
  queryOf,
  renderApp,
  respond,
  signIn,
  teacher,
  type MockCall,
} from "../test/mockApi";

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

/** What the card page answers for her own card, which the header card shows. */
const teacherCard = (overrides: Partial<TeacherCard> = {}): TeacherCard => ({
  key: "card-7",
  name: "王老師",
  avatar: null,
  is_mine: true,
  profile: null,
  worksheets: 3,
  resources: 1,
  ...overrides,
});

/** 個人設定 with the community on and a 公開名稱 already saved. */
const settingsRoutes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/me": { ...teacher, public_name: "王老師" },
  "GET /api/me/setup": { dismissed: false, items: [] },
  "GET /api/me/tags": { tags: [{ id: 101, label: "高二英文" }, { id: 102, label: "閱讀" }] },
  "GET /api/community/my-card": myCard(),
  "GET /api/community/teachers/card-7": teacherCard(),
  "PUT /api/community/my-card": echoCard,
  ...extra,
});

describe("個人設定 (#317, #339)", () => {
  it("the header card shows only what the card page shows", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(
      settingsRoutes({
        "GET /api/community/teachers/card-7": teacherCard({
          profile: { intro: "喜歡用繪本帶閱讀", stage: null, subject: "英文", years: null, tags: ["高二英文"] },
        }),
      }),
    );
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    expect(await within(region).findByRole("heading", { name: /王老師/, level: 2 })).toBeInTheDocument();
    expect(within(region).getByText("喜歡用繪本帶閱讀")).toBeInTheDocument();
    expect(within(region).getByText("英文")).toBeInTheDocument();
    expect(within(region).getByText("高二英文")).toBeInTheDocument();

    // The card is a preview of what is saved, so typing does not reach it.
    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "還沒存");
    expect(within(region).queryByText(/還沒存/)).toBeNull();

    const reads = mock.callsTo("GET", "/api/community/teachers/card-7");
    expect(reads.length).toBeGreaterThan(0);
    for (const call of reads) {
      expect(queryOf(call).preview).toBe("true");
    }
  });

  it("the counts link to her card page", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/config": config({ community_enabled: true, community_resources_enabled: true }) }));
    const first = renderApp("/settings");

    expect(await screen.findByRole("link", { name: "3 份分享的學習單" })).toHaveAttribute("href", "/community/teachers/card-7");
    expect(screen.getByRole("link", { name: "1 份分享的資源" })).toHaveAttribute("href", "/community/teachers/card-7");
    first.unmount();

    mockApi(settingsRoutes());
    renderApp("/settings");

    expect(await screen.findByRole("link", { name: "3 份分享的學習單" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /份分享的資源/ })).toBeNull();
  });

  it("without a 公開名稱 the card is not read and says why", async () => {
    signIn();
    const mock = mockApi(settingsRoutes({ "GET /api/me": { ...teacher, public_name: "" } }));
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    expect(screen.getByText("填了公開名稱，其他老師才看得到你。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "看看其他老師看到的名片" })).toBeDisabled();
    expect(screen.queryByRole("link", { name: /份分享的學習單/ })).toBeNull();
    expect(mock.callsTo("GET", "/api/community/teachers/card-7")).toHaveLength(0);
  });

  it("without the community there is no header card and no 誰看得到", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/me/tags": { tags: [{ id: 101, label: "高二英文" }] } });
    renderApp("/settings");

    // 稱呼 is always there; the keyword list tells us the tags have loaded.
    await screen.findByRole("textbox", { name: "稱呼" });
    await screen.findByRole("list", { name: "我的關鍵字" });

    expect(screen.queryByRole("region", { name: "其他老師看到的你" })).toBeNull();
    expect(screen.queryByRole("group", { name: /^誰看得到/ })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "公開名稱" })).toBeNull();
  });

  it("each field is one row with who sees it", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    for (const name of ["稱呼", "公開名稱", "一句話介紹", "任教學段", "科目"]) {
      expect(screen.getAllByRole("textbox", { name })).toHaveLength(1);
    }

    for (const what of ["一句話介紹", "任教學段", "科目", "年資"]) {
      const group = screen.getByRole("group", { name: `誰看得到：${what}` });
      expect(within(group).getByRole("radio", { name: "只有我" })).toBeChecked();
      expect(within(group).getByRole("radio", { name: "其他老師" })).toBeInTheDocument();
    }

    // These rows are always only for her, so they get a fixed label instead of a switch.
    for (const what of ["稱呼", "公開名稱", "開始任教學年度"]) {
      expect(screen.queryByRole("group", { name: `誰看得到：${what}` })).toBeNull();
    }

    expect(screen.queryAllByRole("checkbox", { name: /放上名片/ })).toHaveLength(0);
    expect(screen.queryByText(/放上名片/)).toBeNull();
  });

  it("年資 cannot be shown to others without a start year", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    const group = screen.getByRole("group", { name: "誰看得到：年資" });
    expect(within(group).getByRole("radio", { name: "只有我" })).toBeDisabled();
    expect(within(group).getByRole("radio", { name: "其他老師" })).toBeDisabled();
    expect(screen.getByText("填了開始任教學年度，才能讓其他老師看到年資。")).toBeInTheDocument();
  });

  it("with a start year 年資 shows its band and can be shown to others", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me/preferences": preferences({ teaching_start_year: 110 }) }));
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    // From 110 to 115 is 5 years, which the card shows as the band 「4–7 年」.
    expect(screen.getByText("4–7 年")).toBeInTheDocument();
    expect(screen.getByText("由學年度換算，其他老師只會看到這個區間。")).toBeInTheDocument();
    const group = screen.getByRole("group", { name: "誰看得到：年資" });
    expect(within(group).getByRole("radio", { name: "只有我" })).toBeEnabled();
    expect(within(group).getByRole("radio", { name: "其他老師" })).toBeEnabled();
  });

  it("there is no 儲存 until something changes, and 放棄修改 puts it back", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });
    expect(screen.queryByRole("button", { name: "儲存" })).toBeNull();

    await user.type(screen.getByRole("textbox", { name: "科目" }), "英文");

    expect(screen.getByText("有還沒儲存的修改")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "儲存" })).toHaveLength(1);
    const save = screen.getByRole("button", { name: "儲存" });
    expect(save.closest("form")).toBe(screen.getByRole("textbox", { name: "科目" }).closest("form"));

    await user.click(screen.getByRole("button", { name: "放棄修改" }));

    expect(screen.getByRole("textbox", { name: "科目" })).toHaveValue("");
    expect(screen.queryByRole("button", { name: "儲存" })).toBeNull();
    expect(screen.getByText("已放棄修改，回到儲存的內容。")).toBeInTheDocument();
    for (const path of ["/api/community/my-card", "/api/me/display-name", "/api/me/public-name", "/api/me/preferences"]) {
      expect(mock.callsTo("PUT", path)).toHaveLength(0);
    }
  });

  it("one 儲存 sends only what changed", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });
    const readsBefore = mock.callsTo("GET", "/api/community/teachers/card-7").length;

    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "喜歡用繪本帶閱讀");
    await user.click(
      within(screen.getByRole("group", { name: "誰看得到：一句話介紹" })).getByRole("radio", { name: "其他老師" }),
    );
    await user.click(screen.getByRole("button", { name: "儲存" }));

    expect(await screen.findByText("已儲存。")).toBeInTheDocument();
    expect(screen.queryByText("有還沒儲存的修改")).toBeNull();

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

    // Her card changed, so the header card is read again.
    expect(mock.callsTo("GET", "/api/community/teachers/card-7").length).toBeGreaterThan(readsBefore);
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
    // The error stays inside the bar, next to the buttons that act on it.
    expect(message.parentElement).toContainElement(screen.getByRole("button", { name: "放棄修改" }));
    expect(screen.getByRole("button", { name: "儲存" })).toBeInTheDocument();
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

  it("a keyword's who-sees switch saves at once without unsaved edits", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });
    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "還沒存");

    await user.click(
      within(screen.getByRole("group", { name: "誰看得到：高二英文" })).getByRole("radio", { name: "其他老師" }),
    );

    await waitFor(() => {
      expect(
        within(screen.getByRole("group", { name: "誰看得到：高二英文" })).getByRole("radio", { name: "其他老師" }),
      ).toBeChecked();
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

  it("the shortcuts link to each section", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    await screen.findByRole("textbox", { name: "一句話介紹" });

    const nav = screen.getByRole("navigation", { name: "跳到" });
    expect(within(nav).getByRole("link", { name: "個人檔案" })).toHaveAttribute("href", "#about");
    expect(within(nav).getByRole("link", { name: "我的關鍵字" })).toHaveAttribute("href", "#keywords");
    expect(within(nav).getByRole("link", { name: "備課偏好" })).toHaveAttribute("href", "#preferences");
    // The checklist shortcut only appears once GET /api/me/setup has answered.
    expect(await within(nav).findByRole("link", { name: "首頁的完成設定" })).toHaveAttribute("href", "#checklist");
  });

  it("the hash scrolls to its section, and #card means 個人檔案", async () => {
    signIn();
    mockApi(settingsRoutes());

    const ids: string[] = [];
    // jsdom has no scrollIntoView, so record what the page asks to scroll to.
    Element.prototype.scrollIntoView = vi.fn(function (this: Element) {
      ids.push(this.id);
    });
    try {
      const first = renderApp("/settings#card");
      await waitFor(() => {
        expect(ids).toContain("about");
      });
      first.unmount();
      ids.length = 0;

      renderApp("/settings#keywords");
      await waitFor(() => {
        expect(ids).toContain("keywords");
      });
    } finally {
      delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    }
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
