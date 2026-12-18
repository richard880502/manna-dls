// 個人設定 (#317, #339, #341): the settings page is a profile page — a header card that only shows what is
// saved, tabs that follow the scroll, one row per field with a 「誰看得到」 switch, and a save bar that
// appears once something has changed.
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

describe("個人設定 (#317, #339, #341)", () => {
  it("the 大頭貼 is one button with a camera that opens the picker", async () => {
    signIn();
    const user = userEvent.setup();
    mockApi(settingsRoutes());
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    const button = within(region).getByRole("button", { name: "換大頭貼" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    const camera = button.querySelector(".tcard-camera");
    expect(camera).not.toBeNull();
    // The name is the button's aria-label: no 「換大頭貼」 text under the picture any more.
    expect(within(region).queryByText("換大頭貼")).toBeNull();

    // The camera is part of the button, so clicking it opens the picker too.
    await user.click(camera as Element);
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(within(region).getByRole("group", { name: "選一個圖案" })).toBeInTheDocument();
    await user.click(button);
    expect(button).toHaveAttribute("aria-expanded", "false");
    expect(within(region).queryByRole("group", { name: "選一個圖案" })).toBeNull();
  });

  it("the camera is always shown and works from the keyboard", async () => {
    signIn();
    const user = userEvent.setup();
    mockApi(settingsRoutes());
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    const button = within(region).getByRole("button", { name: "換大頭貼" });
    // There before any pointer comes near: a finger cannot hover.
    expect(button.querySelector(".tcard-camera")).not.toBeNull();

    button.focus();
    expect(button).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(button).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Enter}");
    expect(button).toHaveAttribute("aria-expanded", "false");
  });

  it("a band of colour runs across the top with 其他老師看到的你 on it", async () => {
    signIn();
    mockApi(settingsRoutes());
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    const head = region.querySelector(".tcard-head");
    const cover = head?.firstElementChild;
    expect(cover?.classList.contains("tcard-cover")).toBe(true);
    expect(cover).toHaveTextContent("其他老師看到的你");
  });

  it("the card reads top to bottom and shows only what is saved and public", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(
      settingsRoutes({
        "GET /api/community/teachers/card-7": teacherCard({
          profile: { intro: "喜歡用繪本帶閱讀", stage: "國中", subject: "英文", years: "4–7 年", tags: ["高二英文"] },
        }),
      }),
    );
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    // The counts come with the card page's answer; until then only her name is drawn.
    const counts = await within(region).findByRole("link", { name: "3 份分享的學習單" });
    const heading = within(region).getByRole("heading", { level: 2, name: /王老師/ });
    const facts = region.querySelector(".tcard-facts") as Element;
    expect(facts.textContent).toBe("國中 · 英文 · 年資 4–7 年");
    const intro = within(region).getByText("喜歡用繪本帶閱讀");
    const tag = within(region).getByText("高二英文");
    const follows = (a: Element, b: Element) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(follows(heading, facts)).toBe(true);
    expect(follows(facts, intro)).toBe(true);
    expect(follows(intro, tag)).toBe(true);
    expect(follows(tag, counts)).toBe(true);

    // The card is a preview of what is saved, so typing does not reach it.
    await user.type(screen.getByRole("textbox", { name: "一句話介紹" }), "還沒存");
    expect(region).not.toHaveTextContent("還沒存");

    const reads = mock.callsTo("GET", "/api/community/teachers/card-7");
    expect(reads.length).toBeGreaterThan(0);
    for (const call of reads) {
      expect(queryOf(call).preview).toBe("true");
    }
  });

  it("看看我的名片 shows only with a 公開名稱", async () => {
    signIn();
    mockApi(settingsRoutes());
    const first = renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    expect(await within(region).findByRole("link", { name: "看看我的名片" })).toHaveAttribute(
      "href",
      "/community/teachers/card-7",
    );
    first.unmount();

    mockApi(settingsRoutes({ "GET /api/me": { ...teacher, public_name: "" } }));
    renderApp("/settings");

    await screen.findByRole("heading", { level: 2, name: "還沒有公開名稱" });
    expect(screen.queryByRole("link", { name: "看看我的名片" })).toBeNull();
    expect(screen.queryByRole("button", { name: "看看我的名片" })).toBeNull();
  });

  it("without a 公開名稱 the card says so and its steps lead to the fields", async () => {
    signIn();
    const user = userEvent.setup();
    const mock = mockApi(settingsRoutes({ "GET /api/me": { ...teacher, public_name: "" } }));
    renderApp("/settings");

    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    expect(within(region).getByRole("heading", { level: 2, name: "還沒有公開名稱" })).toBeInTheDocument();
    expect(within(region).getByText("其他老師現在看不到你。取了公開名稱，分享作品時才會顯示名字和這張名片。")).toBeInTheDocument();
    // The form loads its card first; the intro and keyword steps wait for it.
    const introBox = await screen.findByRole("textbox", { name: "一句話介紹" });
    const steps = await within(region).findByRole("list", { name: "名片還可以加上" });
    expect(within(steps).getAllByRole("button").map((step) => step.textContent)).toEqual([
      "取一個公開名稱",
      "寫一句話介紹",
      "加上關鍵字",
    ]);
    expect(mock.callsTo("GET", "/api/community/teachers/card-7")).toHaveLength(0);

    await user.click(within(steps).getByRole("button", { name: "取一個公開名稱" }));
    expect(screen.getByRole("textbox", { name: "公開名稱" })).toHaveFocus();
    await user.click(within(steps).getByRole("button", { name: "寫一句話介紹" }));
    expect(introBox).toHaveFocus();
  });

  it("with a 公開名稱 the steps list only what is still missing", async () => {
    signIn();
    mockApi(settingsRoutes());
    const first = renderApp("/settings");

    // myCard() shows no intro and puts no keyword on the card.
    const region = await screen.findByRole("region", { name: "其他老師看到的你" });
    const steps = await within(region).findByRole("list", { name: "名片還可以加上" });
    expect(within(steps).getAllByRole("button").map((step) => step.textContent)).toEqual(["寫一句話介紹", "加上關鍵字"]);
    first.unmount();

    mockApi(
      settingsRoutes({
        "GET /api/community/my-card": myCard({
          intro: "喜歡用繪本",
          show_intro: true,
          tags: [{ id: 101, label: "高二英文", on_card: true }],
        }),
      }),
    );
    renderApp("/settings");

    await screen.findByRole("link", { name: "看看我的名片" });
    expect(screen.queryByRole("list", { name: "名片還可以加上" })).toBeNull();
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

  it("the tabs mark the section in view", async () => {
    signIn();
    const user = userEvent.setup();
    mockApi(settingsRoutes());
    renderApp("/settings");

    const nav = await screen.findByRole("navigation", { name: "跳到" });
    const about = within(nav).getByRole("link", { name: "個人檔案" });
    const keywords = within(nav).getByRole("link", { name: "我的關鍵字" });
    expect(about).toHaveAttribute("href", "#about");
    expect(keywords).toHaveAttribute("href", "#keywords");
    // 備課偏好 is its own tab of 個人設定 now, so the 跳到 nav has no such link.
    expect(within(nav).queryByRole("link", { name: "備課偏好" })).toBeNull();
    // The checklist tab only appears once GET /api/me/setup has answered.
    const checklist = await within(nav).findByRole("link", { name: "首頁的完成設定" });
    expect(checklist).toHaveAttribute("href", "#checklist");
    expect(about).toHaveAttribute("aria-current", "location");
    expect(keywords).not.toHaveAttribute("aria-current");

    // A click marks its tab at once.
    await user.click(keywords);
    expect(keywords).toHaveAttribute("aria-current", "location");
    expect(about).not.toHaveAttribute("aria-current");

    // Scrolling moves the mark to the last section whose top passed a third of the window.
    const original = Element.prototype.getBoundingClientRect;
    const tops: Record<string, number> = { about: -900, keywords: -400, checklist: 100 };
    Element.prototype.getBoundingClientRect = function (this: Element) {
      const top = tops[this.id] ?? 0;
      return { top, bottom: top + 100, left: 0, right: 200, width: 200, height: 100, x: 0, y: top, toJSON: () => ({}) };
    };
    try {
      window.dispatchEvent(new Event("scroll"));
      await waitFor(() => {
        expect(checklist).toHaveAttribute("aria-current", "location");
      });
      expect(keywords).not.toHaveAttribute("aria-current");
    } finally {
      Element.prototype.getBoundingClientRect = original;
    }
  });

  it("the tabs mark the current section, and 備課偏好 shows the panel without P1", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me/preferences": preferences() }));
    const first = renderApp("/settings");

    expect(await screen.findByRole("heading", { level: 1, name: "個人設定" })).toBeInTheDocument();
    const tabs = screen.getByRole("navigation", { name: "個人設定的分頁" });
    const profileTab = within(tabs).getByRole("link", { name: "個人檔案" });
    expect(profileTab).toHaveAttribute("href", "/settings");
    expect(profileTab).toHaveAttribute("aria-current", "page");
    first.unmount();

    const second = renderApp("/settings/preferences");
    expect(await screen.findByRole("heading", { level: 2, name: "我的備課偏好" })).toBeInTheDocument();
    const prefsTab = within(screen.getByRole("navigation", { name: "個人設定的分頁" })).getByRole("link", {
      name: "備課偏好",
    });
    expect(prefsTab).toHaveAttribute("href", "/settings/preferences");
    expect(prefsTab).toHaveAttribute("aria-current", "page");
    // P1 is asked in 個人檔案, so the 備課偏好 panel shows no 開始任教學年度 field.
    expect(screen.queryByRole("spinbutton", { name: "開始任教的學年度" })).not.toBeInTheDocument();
    second.unmount();
  });

  it("/preferences lands on the 備課偏好 tab of 個人設定", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me/preferences": preferences() }));
    const { router } = renderApp("/preferences");

    expect(await screen.findByRole("heading", { level: 2, name: "我的備課偏好" })).toBeInTheDocument();
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/settings/preferences");
    });
  });

  it("the 備課偏好 save bar floats only while an answer is unsaved", async () => {
    signIn();
    mockApi(settingsRoutes({ "GET /api/me/preferences": preferences() }));
    const user = userEvent.setup();
    renderApp("/settings/preferences");

    const bar = (await screen.findByText("偏好和確認好的習慣一起儲存。")).closest(".prefs-save-bar")!;
    expect(bar).not.toHaveClass("is-floating");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    expect(bar).toHaveClass("is-floating");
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
