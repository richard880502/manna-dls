// 首頁 (docs/DESIGN.md, "Home"): the greeting, the activity strip, her latest preps, the
// growth card waiting, then the chat window that asks 「今天想準備什麼？」 and the questions that
// follow (#321), and the community column; and the top bar around it (the settings gear, the account
// menu, 稱呼).
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, CommunityMine, PrepSessionSummary, StepwiseLesson, WorksheetSummary } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { openAccountMenu } from "../test/menus";
import { baseRoutes, homeData, mockApi, piTeacher, renderApp, signIn, teacher, type MockCall } from "../test/mockApi";
import { hello, greetingText } from "../components/shell/Greeting";
import { lookbackMeta } from "../components/home/ActivityStrip";
import { emptyHomeDraft, saveHomeDraft } from "../lib/longMaterial";

const HOME = "今天想準備什麼？";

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
});

describe("首頁: the chat window", () => {
  const REQUEST = "還有要交代 Manna 的嗎？（可以不寫）";

  it.each([
    ["Manna 幫我設計", "這次要用哪一篇文章？"],
    ["照我的範本設計", "要照哪一份學習單的樣式？"],
    ["我想逐步設計", "這節課要讀哪一篇文章？"],
    ["幫我檢核初稿", "要檢核的初稿在哪裡？"],
  ])("asks %s's first question in place, and names it in 要做什麼", async (name, question) => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    const { router } = renderApp("/");
    const group = within(await screen.findByRole("group", { name: HOME }));
    // The first question has only the four tiles: no textbox.
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    await user.click(group.getByRole("button", { name: new RegExp(`^${name}`) }));
    // The question is asked in the same window: the path never leaves /.
    expect(router.state.location.pathname).toBe("/");
    expect(await screen.findByRole("region", { name: question })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "已經決定的" })).toHaveTextContent(name);
  });

  it("改 on 要做什麼 goes back to the first question, keeping the words typed", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await user.click(
      within(await screen.findByRole("group", { name: HOME })).getByRole("button", { name: /^Manna 幫我設計/ }),
    );
    expect(await screen.findByRole("region", { name: "這次要用哪一篇文章？" })).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: REQUEST }), "多一點需要推論的題目");
    await user.click(screen.getByRole("button", { name: "改要做什麼" }));
    // Back at the first question, which is only the four tiles.
    expect(await screen.findByRole("group", { name: HOME })).toBeInTheDocument();
    await user.click(within(screen.getByRole("group", { name: HOME })).getByRole("button", { name: /^照我的範本設計/ }));
    expect(await screen.findByRole("region", { name: "要照哪一份學習單的樣式？" })).toBeInTheDocument();
    // The words go along to the tool chosen next.
    expect(screen.getByRole("textbox", { name: REQUEST })).toHaveValue("多一點需要推論的題目");
  });

  it("a draft left with nothing chosen beats the tool the entry was opened with", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    saveHomeDraft("k1", { ...emptyHomeDraft(), text: "多一點需要推論的題目", clicked: null });
    renderApp({ pathname: "/", state: { startTool: "mimic" }, key: "k1" });
    // The first question is only the four tiles: the tool the entry was opened with stays closed.
    const group = within(await screen.findByRole("group", { name: HOME }));
    await user.click(group.getByRole("button", { name: /^照我的範本設計/ }));
    expect(await screen.findByRole("region", { name: "要照哪一份學習單的樣式？" })).toBeInTheDocument();
    // The words go along to the tool chosen next.
    expect(screen.getByRole("textbox", { name: REQUEST })).toHaveValue("多一點需要推論的題目");
  });

  it("opens the window on a tool from ＋新增備課", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("group", { name: HOME });
    await user.click(screen.getByRole("button", { name: "選單" }));
    await user.click(screen.getByRole("button", { name: /新增備課/ }));
    // The menu items are links to / with the tool in the router state: what a click does is the window.
    await user.click(screen.getByRole("link", { name: /^照我的範本設計/ }));
    expect(await screen.findByRole("region", { name: "要照哪一份學習單的樣式？" })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "已經決定的" })).toHaveTextContent("照我的範本設計");
  });
});

const prepSession = (overrides: Partial<PrepSessionSummary> = {}): PrepSessionSummary => ({
  id: 7,
  title: "The Umbrella Stand",
  material: { id: 5, title: "The Umbrella Stand" },
  topic: null,
  class: null,
  template: null,
  turn_count: 1,
  last_kind: "worksheet",
  kinds: ["worksheet"],
  preview_worksheet: null,
  preview_text: null,
  source_worksheet_id: null,
  updated_at: "2026-11-15T09:00:00Z",
  created_at: "2026-11-15T08:00:00Z",
  ...overrides,
});

const worksheetRow = (overrides: Partial<WorksheetSummary> = {}): WorksheetSummary => ({
  id: 21,
  title: "獨立的學習單",
  filename: "x",
  lesson: null,
  class_id: null,
  generated: true,
  levels: ["standard"],
  version_no: 1,
  created_at: "2026-11-10T08:00:00Z",
  updated_at: "2026-11-10T09:00:00Z",
  prep_session_id: null,
  ...overrides,
});

const stepwiseLesson = (overrides: Partial<StepwiseLesson> = {}): StepwiseLesson => ({
  id: 41,
  title: "逐步設計的課",
  unit_id: 1,
  unit_title: "單元",
  updated_at: "2026-11-12T09:00:00Z",
  steps_done: 2,
  next_step: 3,
  ...overrides,
});

describe("首頁: 最近備課", () => {
  it("comes first in the main column, then 你多想到了這些, then the chat window", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/prep-sessions": { sessions: [prepSession()] } });
    renderApp("/");
    const recent = await screen.findByRole("heading", { name: "最近備課", level: 2 });
    const growth = screen.getByRole("heading", { name: "你多想到了這些", level: 2 });
    const chat = screen.getByRole("heading", { name: HOME, level: 2 });
    expect(recent.compareDocumentPosition(growth) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(growth.compareDocumentPosition(chat) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("lists the three newest preps with their links, and leads to all of them", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions": {
        sessions: [
          prepSession({ id: 7, title: "較新的備課", updated_at: "2026-11-15T09:00:00Z" }),
          prepSession({ id: 8, title: "最舊的備課", updated_at: "2026-11-01T09:00:00Z" }),
        ],
      },
      "GET /api/worksheets": [
        worksheetRow({ id: 21, title: "獨立的學習單", updated_at: "2026-11-17T09:00:00Z" }),
        // Made in a prep session: that session's row, not listed on its own.
        worksheetRow({ id: 22, title: "屬於備課的學習單", prep_session_id: 7, updated_at: "2026-11-20T09:00:00Z" }),
      ],
      "GET /api/stepwise-lessons": [stepwiseLesson({ id: 41, title: "逐步設計的課", updated_at: "2026-11-12T09:00:00Z" })],
    });
    renderApp("/");
    const section = within((await screen.findByRole("heading", { name: "最近備課", level: 2 })).closest("section") as HTMLElement);
    const links = await section.findAllByRole("link", { name: /^(?!查看全部)/ });
    expect(links.map((a) => [a.textContent, a.getAttribute("href")])).toEqual([
      ["獨立的學習單", "/worksheets/21"],
      ["較新的備課", "/prep/7"],
      ["逐步設計的課", "/lessons/41"],
    ]);
    expect(section.queryByText("屬於備課的學習單")).toBeNull();
    expect(section.queryByText("最舊的備課")).toBeNull();
    expect(section.getByRole("link", { name: "查看全部（共 4 份）" })).toHaveAttribute("href", "/prep");
  });

  it("says so when there is no prep yet", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    expect(await screen.findByText("還沒有備課。")).toBeInTheDocument();
    // 社群 is off here, so the empty home does not point there (#313 B).
    expect(screen.queryByRole("link", { name: "看看社群分享的學習單" })).toBeNull();
    expect(screen.queryByRole("link", { name: /查看全部/ })).toBeNull();
  });
});

describe("首頁: the community column", () => {
  it("is not there, and asks nothing of the community, while the switch is off", async () => {
    signIn();
    const api = mockApi(baseRoutes());
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.queryByRole("complementary", { name: "社群動態" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "社群動態" })).not.toBeInTheDocument();
    expect(api.calls.filter((c) => c.path.startsWith("/api/community"))).toEqual([]);
  });

  it("shows 社群動態 with her own marked 「你」, and 我的分享 with the borrow total", async () => {
    signIn();
    const api = mockApi(communityRoutes());
    const user = userEvent.setup();
    renderApp("/");
    const side = within(await screen.findByRole("complementary", { name: "社群動態" }));
    const trending = within((await side.findByRole("heading", { name: "社群動態" })).closest("section") as HTMLElement);
    expect(await trending.findByText("雨傘架的故事")).toBeInTheDocument();
    expect(trending.getByText("你")).toBeInTheDocument();
    expect(trending.getByText("T-2026-007")).toBeInTheDocument();
    const popular = api.callsTo("GET", "/api/community/worksheets")[0];
    expect(popular?.url).toMatch(/sort=remixed/);
    expect(popular?.url).not.toMatch(/since_days/);
    expect(popular?.url).toMatch(/limit=3/);

    await user.click(trending.getByRole("button", { name: "最新" }));
    await waitFor(() => expect(api.callsTo("GET", "/api/community/worksheets").at(-1)?.url).toMatch(/sort=newest/));
    expect(api.callsTo("GET", "/api/community/worksheets").at(-1)?.url).toMatch(/since_days=7/);
    expect(api.callsTo("GET", "/api/community/worksheets").at(-1)?.url).toMatch(/limit=3/);
    expect(api.callsTo("GET", "/api/community/worksheets")).toHaveLength(2);

    const shares = within((await side.findByRole("heading", { name: "我的分享" })).closest("section") as HTMLElement);
    expect(await shares.findByText("我的學習單")).toBeInTheDocument();
    expect(shares.getByText("9")).toBeInTheDocument();
    expect(shares.getByText("13")).toBeInTheDocument();
    expect(shares.getByText(/收到貼紙/)).toBeInTheDocument();
    expect(shares.getByText("貼紙 8")).toBeInTheDocument();
    // 社群動態 shows the borrow count only: no sticker text there.
    expect(trending.queryByText(/貼紙/)).toBeNull();
    const mineCall = api.callsTo("GET", "/api/community/mine")[0];
    expect(mineCall?.url).toMatch(/shared_only=true/);
    expect(mineCall?.url).toMatch(/sort=remixed/);
  });

  it("opens the share it shows on the wall, and leaves it closed after a reload of the wall", async () => {
    signIn();
    mockApi(communityRoutes());
    const user = userEvent.setup();
    const { router } = renderApp("/");
    const trending = within((await screen.findByRole("heading", { name: "社群動態" })).closest("section") as HTMLElement);
    await user.click(await trending.findByRole("link", { name: /雨傘架的故事/ }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    expect(router.state.location.pathname).toBe("/community");
    await user.click(within(dialog).getByRole("button", { name: /關閉/ }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(router.state.location.state).toBeNull();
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
    expect(await screen.findByText("還沒有分享。")).toBeInTheDocument();
    expect(await screen.findByText(/還沒有分享出去的學習單/)).toBeInTheDocument();
  });

  const trendingCard = async () =>
    within((await screen.findByRole("heading", { name: "社群動態" })).closest("section") as HTMLElement);

  it("puts an old, much borrowed share first under 最受歡迎, and only the new one under 最新", async () => {
    signIn();
    const old = card({ id: 21, title: "舊的熱門", shared_at: "2025-01-01T08:00:00Z", remixes: 9 });
    const fresh = card({ id: 22, title: "新的分享", shared_at: new Date().toISOString(), remixes: 1 });
    // Answers as the server does, so a wrong query shows the wrong list.
    const api = mockApi(
      communityRoutes({
        "GET /api/community/worksheets": (call: MockCall) => {
          const query = new URL(call.url, "http://test").searchParams;
          const days = query.get("since_days");
          const items = [fresh, old].filter((c) => !days || Date.now() - Date.parse(c.shared_at ?? "") < Number(days) * 86_400_000);
          if (query.get("sort") === "remixed") items.sort((x, y) => y.remixes - x.remixes);
          return page(items);
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/");
    const trending = await trendingCard();
    await trending.findByText("舊的熱門");
    const titles = () => trending.getAllByRole("link").map((l) => l.querySelector(".share-title")?.textContent);
    expect(titles()).toEqual(["舊的熱門", "新的分享"]);
    await user.click(trending.getByRole("button", { name: "最新" }));
    await waitFor(() => expect(titles()).toEqual(["新的分享"]));
    expect(api.callsTo("GET", "/api/community/worksheets")).toHaveLength(2);
  });

  it("words an empty list by the mode that was loaded, not by the button just pressed", async () => {
    signIn();
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    const api = mockApi(
      communityRoutes({
        "GET /api/community/worksheets": async (call: MockCall) => {
          if (!call.url.includes("sort=newest")) return page([]);
          await waiting;
          return page([]);
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/");
    const trending = await trendingCard();
    expect(await trending.findByText("還沒有分享。")).toBeInTheDocument();
    await user.click(trending.getByRole("button", { name: "最新" }));
    await waitFor(() => expect(api.callsTo("GET", "/api/community/worksheets")).toHaveLength(2));
    expect(trending.getByText("還沒有分享。")).toBeInTheDocument();
    expect(trending.queryByText("最近 7 天沒有新的分享。")).not.toBeInTheDocument();
    await act(async () => answer());
    expect(await trending.findByText("最近 7 天沒有新的分享。")).toBeInTheDocument();
  });

  it("keeps the previous list, with no empty text, while the other mode loads", async () => {
    signIn();
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    const api = mockApi(
      communityRoutes({
        "GET /api/community/worksheets": async (call: MockCall) => {
          if (!call.url.includes("sort=newest")) return page([card()]);
          await waiting;
          return page([]);
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/");
    const trending = await trendingCard();
    await trending.findByText("雨傘架的故事");
    await user.click(trending.getByRole("button", { name: "最新" }));
    await waitFor(() => expect(api.callsTo("GET", "/api/community/worksheets")).toHaveLength(2));
    expect(trending.getByText("雨傘架的故事")).toBeInTheDocument();
    expect(trending.queryByText(/沒有/)).not.toBeInTheDocument();
    await act(async () => answer());
    expect(await trending.findByText("最近 7 天沒有新的分享。")).toBeInTheDocument();
    expect(trending.queryByText("雨傘架的故事")).not.toBeInTheDocument();
  });
});

describe("the top bar", () => {
  it("has the settings gear to /settings/preferences and the account menu; no 登出 or 備課偏好 in the sidebar", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.getByRole("link", { name: "我的備課偏好" })).toHaveAttribute("href", "/settings/preferences");
    const sidebar = within(document.getElementById("shell-sidebar") as HTMLElement);
    expect(sidebar.queryByRole("button", { name: "登出" })).not.toBeInTheDocument();
    expect(sidebar.queryByRole("link", { name: /備課偏好/ })).not.toBeInTheDocument();

    const menu = await openAccountMenu(user);
    expect(menu.getByText("T-2026-001")).toBeInTheDocument();
    expect(menu.getByRole("link", { name: "個人設定" })).toHaveAttribute("href", "/settings");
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

  it("the account menu shows her card and leads to 個人設定", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/me": { ...teacher, public_name: "王老師" } });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });

    const menu = await openAccountMenu(user);
    expect(menu.getByText("王老師")).toBeInTheDocument();
    expect(menu.getByText("T-2026-001")).toBeInTheDocument();
    expect(menu.getByRole("link", { name: "個人設定" })).toHaveAttribute("href", "/settings");
    // The inline 稱呼／姓氏 forms and the 我的名片 link are gone; 稱呼 is edited in 個人設定.
    expect(menu.queryByRole("button", { name: "設定稱呼" })).not.toBeInTheDocument();
    expect(menu.queryByRole("link", { name: "我的名片" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("link", { name: "個人設定" })).not.toBeInTheDocument();
  });

  it("saves 稱呼 in 個人設定 and greets her by it", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/setup": { dismissed: false, items: [] },
      "PUT /api/me/display-name": (call: MockCall) => ({ display_name: (call.body as { display_name: string | null }).display_name }),
    });
    const user = userEvent.setup();
    renderApp("/settings");
    const about = await screen.findByRole("region", { name: "個人檔案" });

    await user.type(within(about).getByLabelText("稱呼"), "林老師");
    await user.click(within(about).getByRole("button", { name: "儲存" }));

    await waitFor(() => expect(api.lastBody("PUT", "/api/me/display-name")).toEqual({ display_name: "林老師" }));
    // The top bar follows the new 稱呼 right away.
    await waitFor(() => expect(screen.getByRole("button", { name: "帳號選單：林老師" })).toBeInTheDocument());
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
    expect(await screen.findByRole("heading", { name: "課程反思", level: 1 })).toBeInTheDocument();
    expect((await screen.findAllByRole("link", { name: /課例 1/ })).length).toBeGreaterThan(0);
    expect(screen.queryAllByRole("link", { name: /課例 2/ })).toHaveLength(0);
    expect(screen.queryAllByRole("link", { name: /課例 3/ })).toHaveLength(0);
    expect(screen.getByRole("link", { name: "看全部課堂紀錄" })).toHaveAttribute("href", "/record");
  });

  it("lists everything without the filter", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/runs": [run(1, true, false), run(2, true, true), run(3, false, false)] });
    renderApp("/record");
    expect((await screen.findAllByRole("link", { name: /課例 2/ })).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: /課例 3/ }).length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "看全部課堂紀錄" })).not.toBeInTheDocument();
  });
});

describe("首頁: other fixes", () => {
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
