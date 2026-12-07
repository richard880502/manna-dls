// 首頁 (docs/DESIGN.md, "Home"): the greeting, the activity strip, the growth card waiting, the four
// prep cards and the composer they open, the unit she touched last, and the community column; and
// the top bar around it (the settings gear, the account menu, 稱呼).
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, CommunityMine, Home, HomeStep } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { openAccountMenu } from "../test/menus";
import { baseRoutes, homeData, mockApi, piTeacher, renderApp, signIn, teacher, type MockCall } from "../test/mockApi";
import { emptyHomeDraft, saveHomeDraft } from "../lib/longMaterial";
import { hello, greetingText } from "../components/shell/Greeting";
import { lookbackMeta } from "../components/home/ActivityStrip";

const HOME = "今天想準備什麼？";

const steps = (done: string[]): HomeStep[] =>
  (["core", "plan", "record", "reflect", "revise"] as const).map((key) => ({
    key,
    done: done.includes(key),
    at: done.includes(key) ? "2026-11-20T08:00:00Z" : null,
    note: key === "record" && done.includes(key) ? "3 個標記" : null,
  }));

const recentUnit = (): NonNullable<Home["recent_unit"]> => ({
  id: 1,
  title: "倒裝句單元",
  updated_at: "2026-11-21T08:00:00Z",
  done: 3,
  steps: steps(["core", "plan", "record"]),
  next: { key: "reflect", hint: "教完當天補幾句" },
});

const sheet = wsSheet("student", { title: "分享的學習單", level: "standard", version_code: null, blocks: [] });

const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11,
  title: "雨傘架的故事",
  owner_name: "T-2026-007",
  shared_at: "2026-11-30T08:00:00Z",
  saves: 2,
  remixes: 5,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: sheet,
  ...overrides,
});

const mine = (overrides: Partial<CommunityMine> = {}): CommunityMine => ({
  id: 31,
  title: "我的學習單",
  updated_at: "2026-11-21T08:00:00Z",
  shared: true,
  shared_at: "2026-11-21T08:00:00Z",
  name: null,
  allow_remix: true,
  saves: 0,
  stickers: 8,
  remixes: 4,
  output: "worksheet",
  levels: ["standard"],
  cover: sheet,
  hidden: false,
  note: "",
  links: [],
  images: [],
  ...overrides,
});

const page = <T,>(items: T[]) => ({ items, total: items.length, limit: 24, offset: 0 });

const communityRoutes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/community/worksheets": page([card(), card({ id: 12, title: "我自己的", is_mine: true, remixes: 2 })]),
  "GET /api/community/mine": page([mine()]),
  "GET /api/community/mine/summary": { remixes: 9, stickers: 13 },
  ...extra,
});

describe("首頁: greeting", () => {
  it("says 早安, 午安 or 晚安 by the hour, with 稱呼 or 老師", () => {
    expect(hello(8)).toBe("早安");
    expect(hello(12)).toBe("午安");
    expect(hello(17)).toBe("午安");
    expect(hello(18)).toBe("晚安");
    expect(hello(2)).toBe("晚安");
    expect(greetingText(null, new Date(2026, 11, 3, 9))).toBe("早安，老師");
    expect(greetingText("  林老師 ", new Date(2026, 11, 3, 20))).toBe("晚安，林老師");
  });

  it("is on the page itself on a narrow screen, with one h1 and 「今天想準備什麼？」 under it", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "首頁", level: 1 })).toBeInTheDocument();
    expect(document.querySelector(".home-greeting")?.textContent).toMatch(/^(早安|午安|晚安)，老師$/);
  });
});

describe("首頁: the activity strip", () => {
  it("is not there with nothing to show", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.queryByRole("region", { name: "最近動態" })).not.toBeInTheDocument();
  });

  it("shows 回顧 for a unit she started a while ago", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ lookback: { unit_id: 4, title: "被動語態", started_on: "2025-12-03" } }) });
    renderApp("/");
    const strip = within(await screen.findByRole("region", { name: "最近動態" }));
    expect(await strip.findByRole("link", { name: /你開始了〈被動語態〉/ })).toHaveAttribute("href", "/units/4");
  });

  it("shows what colleagues did with her sheets, newest first and at most two, before 回顧", async () => {
    signIn();
    const note = (id: number, title: string, hours: number) => ({
      id, kind: "borrowed", payload: { worksheet_id: id, title },
      created_at: new Date(Date.now() - hours * 3600_000).toISOString(), read_at: null,
    });
    mockApi({
      ...baseRoutes(),
      "GET /api/home": homeData({ lookback: { unit_id: 4, title: "被動語態", started_on: "2025-12-03" } }),
      "GET /api/notifications": {
        items: [note(3, "雨傘", 2), note(2, "蘋果", 5), note(1, "香蕉", 9)],
        unread: 3,
      },
    });
    renderApp("/");
    const strip = within(await screen.findByRole("region", { name: "最近動態" }));
    // The two notification links and the 回顧 link come from two requests: wait for the last one.
    await waitFor(() => expect(strip.getAllByRole("link")).toHaveLength(3));
    const links = strip.getAllByRole("link");
    expect(links.map((l) => l.textContent)).toEqual([
      expect.stringContaining("有老師借用了〈雨傘〉"),
      expect.stringContaining("有老師借用了〈蘋果〉"),
      expect.stringContaining("你開始了〈被動語態〉"),
    ]);
    expect(links[0]).toHaveAttribute("href", "/worksheets/3");
    expect(strip.getByText("2 小時前")).toBeInTheDocument();
  });

  it("stays away when the only notifications are reminders", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/notifications": {
        items: [{ id: 1, kind: "reflection_due", payload: { run_id: 9, unit_title: "單元甲" }, created_at: new Date().toISOString(), read_at: null }],
        unread: 1,
      },
    });
    renderApp("/");
    await screen.findByRole("button", { name: "通知，1 則未讀" });
    expect(screen.queryByRole("region", { name: "最近動態" })).not.toBeInTheDocument();
  });

  it("words how long ago", () => {
    const now = new Date(2026, 11, 3);
    expect(lookbackMeta("2025-12-03", now)).toBe("那年今天");
    expect(lookbackMeta("2026-09-03", now)).toBe("3 個月前");
    expect(lookbackMeta("2026-11-20", now)).toBe("不久前");
  });
});

describe("首頁: the growth card", () => {
  it("waits, and says what it is waiting for, with no score", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    const growth = within(await screen.findByRole("heading", { name: "你多想到了這些", level: 2 }).then((h) => h.closest("section") as HTMLElement));
    expect(growth.getByText("等待中")).toBeInTheDocument();
    expect(growth.getByText("教完後 3–7 天修訂單元想法，這裡就會出現前後對照。")).toBeInTheDocument();
  });
});

describe("首頁: the growth card with a completed revision", () => {
  const growth = {
    unit_id: 4,
    unit_title: "海洋塑膠",
    version_id: 9,
    completed_at: "2026-12-02T03:00:00Z",
    headline: "原來學生會卡在子句",
    headline_written: true,
    question_id: "Q5" as const,
    prompt: "學生可能怎麼想或誤解？",
    before: "學生不太清楚差別。",
    after: [
      { text: "學生不太清楚差別", kind: "same" as const },
      { text: "，常漏逗號", kind: "added" as const },
      { text: "。", kind: "same" as const },
    ],
    link: null,
    other_changes: 1,
  };

  it("shows the most changed question instead of waiting, with no score", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ growth }) });
    renderApp("/");
    const section = within((await screen.findByRole("heading", { name: "你多想到了這些", level: 2 })).closest("section") as HTMLElement);
    // The card shows 「等待中」 until /api/home answers: wait for the revision itself.
    expect(await section.findByText("「原來學生會卡在子句」")).toBeInTheDocument();
    expect(section.queryByText("等待中")).not.toBeInTheDocument();
    expect(section.queryByText(/回到當時課堂/)).not.toBeInTheDocument();
    expect(section.getByText("，常漏逗號").tagName).toBe("MARK");
    expect(section.getByRole("link", { name: "看其他改動 →" })).toHaveAttribute("href", "/units/4/core?changes=1&from=home");
    expect(section.queryByText(/進步|%|分數/)).not.toBeInTheDocument();
  });

  it("links back to the lesson only when a bookmark was ticked", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/home": homeData({ growth: { ...growth, link: { run_id: 31, event_id: 7, run_date: "2026-11-25T02:00:00Z" } } }),
    });
    renderApp("/");
    expect(await screen.findByRole("link", { name: "回到當時課堂 →" })).toHaveAttribute("href", "/runs/31/review");
  });

  it("sends 修訂單元想法 to the revision when it is the next step, and dates it when done", async () => {
    signIn();
    const next = { ...recentUnit(), done: 4, steps: steps(["core", "plan", "record", "reflect"]), next: { key: "revise" as const, hint: "教完後 3–7 天" } };
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ recent_unit: next }) });
    const { unmount } = renderApp("/");
    expect(await screen.findByRole("link", { name: "修訂單元想法" })).toHaveAttribute("href", "/units/1/core?revise=1");
    unmount();
    const done = { ...recentUnit(), done: 5, steps: steps(["core", "plan", "record", "reflect", "revise"]), next: null };
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ recent_unit: done }) });
    renderApp("/");
    const row = (await screen.findByRole("link", { name: "修訂單元想法" })).closest("li") as HTMLElement;
    expect(within(row).getByText("11/20")).toBeInTheDocument();
  });
});

describe("首頁: the four prep cards", () => {
  it("hides the composer until a card is chosen; the first three open it, the fourth links to 檢核", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.queryByRole("textbox", { name: "給 Manna 的要求" })).not.toBeInTheDocument();
    const cards = within(screen.getByRole("radiogroup", { name: "要做什麼" })).getAllByRole("radio");
    expect(cards.map((c) => c.querySelector(".prep-card-title")?.textContent)).toEqual([
      "Manna 幫我設計",
      "照我的範本設計",
      "我想逐步設計",
    ]);
    expect(screen.getByRole("link", { name: /幫我檢核初稿/ })).toHaveAttribute("href", "/draft-reviews");

    await user.click(cards[2]!);
    expect(await screen.findByRole("textbox", { name: "給 Manna 的要求" })).toHaveFocus();
    expect(cards[2]).toHaveAttribute("aria-checked", "true");
  });

  it("opens the composer with the tool chosen when it is sent from 新增備課", async () => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await act(() => router.navigate("/", { state: { startTool: "mimic" } }));
    expect(await screen.findByRole("textbox", { name: "給 Manna 的要求" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "照我的範本設計" })).toHaveAttribute("aria-checked", "true");
  });

  it("opens the composer for a restored draft", async () => {
    signIn();
    saveHomeDraft("default", { ...emptyHomeDraft(), text: "草稿" });
    mockApi(baseRoutes());
    renderApp("/");
    expect(await screen.findByRole("textbox", { name: "給 Manna 的要求" })).toHaveValue("草稿");
  });
});

describe("首頁: 最近備課", () => {
  it("ticks off the five steps and marks the next one", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ recent_unit: recentUnit(), other_units_in_progress: 2 }) });
    renderApp("/");
    const section = within((await screen.findByRole("heading", { name: "最近備課", level: 2 })).closest("section") as HTMLElement);
    expect(section.getByRole("link", { name: "倒裝句單元" })).toHaveAttribute("href", "/units/1");
    expect(section.getAllByRole("listitem").map((li) => li.querySelector(".unit-step-name")?.textContent)).toEqual([
      "寫單元想法",
      "做教案與學習單",
      "課堂紀錄",
      "反思",
      "修訂單元想法",
    ]);
    expect(section.getByText("3 個標記")).toBeInTheDocument();
    expect(section.getByText("下一步・教完當天補幾句")).toBeInTheDocument();
    expect(section.getByRole("link", { name: "反思" }).closest("li")).toHaveAttribute("aria-current", "step");
    expect(section.getByRole("link", { name: "查看更多（另有 2 個單元進行中）" })).toHaveAttribute("href", "/units");
  });

  it("has no 查看更多 when no other unit is in progress", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ recent_unit: recentUnit(), other_units_in_progress: 0 }) });
    renderApp("/");
    await screen.findByRole("link", { name: "倒裝句單元" });
    expect(screen.queryByRole("link", { name: /查看更多/ })).not.toBeInTheDocument();
  });

  it("says so when there is no unit yet", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    expect(await screen.findByRole("link", { name: "建立第一個單元" })).toHaveAttribute("href", "/units");
    // 社群 is off here, so the empty home does not point there (#313 B).
    expect(screen.queryByRole("link", { name: "看看社群上的學習單" })).toBeNull();
  });
});

describe("首頁: the community column", () => {
  it("is not there, and asks nothing of the community, while the switch is off", async () => {
    signIn();
    const api = mockApi(baseRoutes());
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.queryByRole("complementary", { name: "社群動態" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "本週熱門" })).not.toBeInTheDocument();
    expect(api.calls.filter((c) => c.path.startsWith("/api/community"))).toEqual([]);
  });

  it("shows 本週熱門 with her own marked 「你」, and 我的分享 with the borrow total", async () => {
    signIn();
    const api = mockApi(communityRoutes());
    const user = userEvent.setup();
    renderApp("/");
    const side = within(await screen.findByRole("complementary", { name: "社群動態" }));
    const trending = within((await side.findByRole("heading", { name: "本週熱門" })).closest("section") as HTMLElement);
    expect(await trending.findByText("雨傘架的故事")).toBeInTheDocument();
    expect(trending.getByText("你")).toBeInTheDocument();
    expect(trending.getByText("T-2026-007")).toBeInTheDocument();
    const popular = api.callsTo("GET", "/api/community/worksheets")[0];
    expect(popular?.url).toMatch(/sort=remixed/);
    expect(popular?.url).toMatch(/since_days=7/);
    expect(popular?.url).toMatch(/limit=3/);

    await user.click(trending.getByRole("button", { name: "最新" }));
    await waitFor(() => expect(api.callsTo("GET", "/api/community/worksheets").at(-1)?.url).toMatch(/sort=newest/));

    const shares = within((await side.findByRole("heading", { name: "我的分享" })).closest("section") as HTMLElement);
    expect(await shares.findByText("我的學習單")).toBeInTheDocument();
    expect(shares.getByText("9")).toBeInTheDocument();
    expect(shares.getByText("13")).toBeInTheDocument();
    expect(shares.getByText(/收到貼紙/)).toBeInTheDocument();
    expect(shares.getByText("貼紙 8")).toBeInTheDocument();
    // 本週熱門 shows the borrow count only: no sticker text there.
    expect(trending.queryByText(/貼紙/)).toBeNull();
    const mineCall = api.callsTo("GET", "/api/community/mine")[0];
    expect(mineCall?.url).toMatch(/shared_only=true/);
    expect(mineCall?.url).toMatch(/sort=remixed/);
  });

  it("says so when nothing was shared yet", async () => {
    signIn();
    mockApi(
      communityRoutes({
        "GET /api/community/worksheets": page([]),
        "GET /api/community/mine": page([]),
        "GET /api/community/mine/summary": { remixes: 0, stickers: 0 },
      }),
    );
    renderApp("/");
    expect(await screen.findByText("這週還沒有新的分享。")).toBeInTheDocument();
    expect(await screen.findByText(/還沒有分享出去的學習單/)).toBeInTheDocument();
  });
});

describe("the top bar", () => {
  it("has the settings gear to /preferences and the account menu; no 登出 or 備課偏好 in the sidebar", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.getByRole("link", { name: "設定" })).toHaveAttribute("href", "/preferences");
    const sidebar = within(document.getElementById("shell-sidebar") as HTMLElement);
    expect(sidebar.queryByRole("button", { name: "登出" })).not.toBeInTheDocument();
    expect(sidebar.queryByRole("link", { name: /備課偏好/ })).not.toBeInTheDocument();

    const menu = await openAccountMenu(user);
    expect(menu.getByText("T-2026-001")).toBeInTheDocument();
    expect(menu.getByRole("button", { name: "設定稱呼" })).toBeInTheDocument();
    expect(menu.getByRole("button", { name: "登出" })).toBeInTheDocument();
    // A teacher does not see the 管理 links.
    expect(menu.queryByText("管理")).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("button", { name: "登出" })).not.toBeInTheDocument();
  });

  it("gives the project lead the 管理 links; a 知識庫管理員 only the knowledge ones", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/me": piTeacher });
    const user = userEvent.setup();
    renderApp("/");
    const menu = await openAccountMenu(user);
    expect(
      within(menu.getByRole("list", { name: "管理" }))
        .getAllByRole("link")
        .map((a) => [a.textContent, a.getAttribute("href")]),
    ).toEqual([
      ["知識庫", "/knowledge"],
      ["教材與範本管理", "/admin/library"],
      ["後台管理", "/admin"],
      ["研究儀表板", "/dashboard"],
    ]);
  });

  it("saves 姓氏 from the account menu; an empty one clears it", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "PUT /api/me/surname": (call: MockCall) => {
        const raw = (call.body as { surname: string | null }).surname;
        // Strip a trailing 老師 like the server does.
        const cleaned = raw ? raw.replace(/老師$/, "") : null;
        return { surname: cleaned };
      },
    });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });

    // Set surname to 王
    const menu = await openAccountMenu(user);
    await user.click(menu.getByRole("button", { name: "設定姓氏" }));
    await user.type(menu.getByRole("textbox", { name: "姓氏" }), "王");
    await user.click(menu.getByRole("button", { name: "儲存" }));
    await waitFor(() =>
      expect(api.lastBody("PUT", "/api/me/surname")).toEqual({ surname: "王" }),
    );

    // Reopen — button should now say 修改姓氏
    const menu2 = await openAccountMenu(user);
    expect(menu2.getByRole("button", { name: "修改姓氏" })).toBeInTheDocument();

    // Clear and save
    await user.click(menu2.getByRole("button", { name: "修改姓氏" }));
    const input = menu2.getByRole("textbox", { name: "姓氏" });
    await user.clear(input);
    await user.click(menu2.getByRole("button", { name: "儲存" }));
    await waitFor(() =>
      expect(api.lastBody("PUT", "/api/me/surname")).toEqual({ surname: null }),
    );
  });

  it("saves 稱呼 and greets her by it; an empty one clears it", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "PUT /api/me/display-name": (call: MockCall) => ({ display_name: (call.body as { display_name: string | null }).display_name }),
    });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const menu = await openAccountMenu(user);
    await user.click(menu.getByRole("button", { name: "設定稱呼" }));
    await user.type(menu.getByRole("textbox", { name: "稱呼" }), " 林老師 ");
    await user.click(menu.getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(api.lastBody("PUT", "/api/me/display-name")).toEqual({ display_name: "林老師" }));
    await waitFor(() => expect(document.querySelector(".home-greeting")?.textContent).toMatch(/，林老師$/));
    expect(screen.getByRole("button", { name: "帳號選單：林老師" })).toBeInTheDocument();

    const again = await openAccountMenu(user);
    await user.click(again.getByRole("button", { name: "修改稱呼" }));
    await user.clear(again.getByRole("textbox", { name: "稱呼" }));
    await user.click(again.getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(api.lastBody("PUT", "/api/me/display-name")).toEqual({ display_name: null }));
    await waitFor(() => expect(document.querySelector(".home-greeting")?.textContent).toMatch(/，老師$/));
  });

  it("shows the saved 稱呼 from the server at sign-in", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/me": { ...teacher, display_name: "王老師" } });
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await waitFor(() => expect(document.querySelector(".home-greeting")?.textContent).toMatch(/，王老師$/));
  });
});

describe("課程反思 (/record?show=reflection)", () => {
  const run = (id: number, ended: boolean, reviewed: boolean) => ({
    id,
    lesson_id: id,
    lesson_title: `課例 ${id}`,
    unit_id: 1,
    unit_title: "單元",
    class_id: null,
    class_name: null,
    started_at: "2026-11-20T08:00:00Z",
    ended_at: ended ? "2026-11-20T09:00:00Z" : null,
    review_completed_at: reviewed ? "2026-11-21T09:00:00Z" : null,
    good_count: 0,
    stuck_count: 0,
  });

  it("lists only the lessons taught and not yet written up", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/runs": [run(1, true, false), run(2, true, true), run(3, false, false)] });
    renderApp("/record?show=reflection");
    expect(await screen.findByRole("heading", { name: "上課紀錄", level: 1 })).toBeInTheDocument();
    expect((await screen.findAllByRole("link", { name: /課例 1/ })).length).toBeGreaterThan(0);
    expect(screen.queryAllByRole("link", { name: /課例 2/ })).toHaveLength(0);
    expect(screen.queryAllByRole("link", { name: /課例 3/ })).toHaveLength(0);
    expect(screen.getByRole("link", { name: "看全部上課紀錄" })).toHaveAttribute("href", "/record");
  });

  it("lists everything without the filter", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/runs": [run(1, true, false), run(2, true, true), run(3, false, false)] });
    renderApp("/record");
    expect((await screen.findAllByRole("link", { name: /課例 2/ })).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: /課例 3/ }).length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "看全部上課紀錄" })).not.toBeInTheDocument();
  });
});

describe("首頁: other fixes", () => {
  it("the home composer from 新增備課 is not chosen again when Back returns to the entry", async () => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await act(() => router.navigate("/", { state: { startTool: "mimic" } }));
    await screen.findByRole("textbox", { name: "給 Manna 的要求" });
    await waitFor(() => expect(router.state.location.state).toBeNull());
  });

  it("highlights 課程反思, not 課堂紀錄, while a lesson is written up", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/runs": [] });
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await act(() => router.navigate("/runs/9/review"));
    const nav = within(screen.getByRole("navigation", { name: "主要導覽" }));
    await waitFor(() => expect(nav.getByRole("link", { name: /^課程反思/ })).toHaveAttribute("aria-current", "true"));
    expect(nav.getByRole("link", { name: /^課堂紀錄/ })).not.toHaveAttribute("aria-current");
  });

  it("gives focus back to 設定稱呼 after the form closes", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "PUT /api/me/display-name": () => ({ display_name: null }),
    });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const menu = await openAccountMenu(user);
    await user.click(menu.getByRole("button", { name: "設定稱呼" }));
    await user.click(menu.getByRole("button", { name: "取消" }));
    expect(menu.getByRole("button", { name: "設定稱呼" })).toHaveFocus();
  });

  it("counts a 稱呼 in characters, not UTF-16 units", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "PUT /api/me/display-name": (call: MockCall) => ({ display_name: (call.body as { display_name: string }).display_name }),
    });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const menu = await openAccountMenu(user);
    await user.click(menu.getByRole("button", { name: "設定稱呼" }));
    await user.type(menu.getByRole("textbox", { name: "稱呼" }), "😀".repeat(20));
    await user.click(menu.getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/me/display-name")).toHaveLength(1));
  });

  it("Escape closes an open popover first and leaves the drawer open", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(screen.getByRole("button", { name: "選單" }));
    const open = screen.getByRole("button", { name: /新增備課/ });
    await user.click(open);
    expect(open).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Escape}");
    expect(open).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("button", { name: "選單" })).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "選單" })).toHaveAttribute("aria-expanded", "false");
  });
});
