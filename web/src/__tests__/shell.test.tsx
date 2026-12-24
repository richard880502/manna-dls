// The app shell (docs/DESIGN.md, "Shell"): a left sidebar — 新增備課, 首頁, 我的備課, 課堂紀錄,
// 課程反思, 班級, 社群分享 (only while the switch is on), a folded 更多 (教材與範本) — that folds to
// icons on a wide screen and is a drawer behind ☰ on a phone; a top bar with the greeting, the
// 我的備課偏好 gear and the account menu. Every page renders inside it, and old addresses keep working.
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  baseRoutes,
  classRef,
  emptyLibrary,
  homeData,
  lessonDetail,
  mockApi,
  renderApp,
  schoolClass,
  signIn,
  unitWith,
} from "../test/mockApi";
import { communityPage } from "../test/fixtures/community";

const HOME = "今天想準備什麼？";

const nav = () => within(screen.getByRole("navigation", { name: "主要導覽" }));

/** The sidebar links marked as where the teacher is ("page", or "true" for a page inside it). */
const currentNav = () =>
  nav()
    .getAllByRole("link")
    .filter((a) => a.hasAttribute("aria-current"))
    .map((a) => a.textContent);

describe("app shell: the sidebar", () => {
  it("starts with a skip link that moves focus to the page", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.tab();
    const skip = screen.getByRole("link", { name: "跳到主要內容" });
    expect(skip).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("lists 新增備課, 首頁, 我的備課, 課堂紀錄, 課程反思, 班級 and a folded 更多; no 最近, 通知 or tool links", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ nav: { prep_count: 4, run_count: 12, reflections_pending: 3 } }) });
    const user = userEvent.setup();
    renderApp("/");
    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toBeInTheDocument();
    await waitFor(() => expect(nav().getByRole("link", { name: /^我的備課/ })).toHaveTextContent("4"));

    // Community is off: 社群 is not offered. 更多 is folded, so its links are not in the list yet.
    expect(nav().getAllByRole("link").map((a) => [a.textContent?.replace(/\s+/g, " ").trim(), a.getAttribute("href")])).toEqual([
      ["首頁", "/"],
      ["我的備課 4", "/prep"],
      ["課堂紀錄 12", "/record"],
      ["課程反思 3 篇待補寫", "/record?show=reflection"],
      ["班級", "/classes"],
      // 我的關鍵字 leads to 個人設定 (#313 B).
      ["在個人設定編輯", "/settings#keywords"],
    ]);
    expect(within(nav().getByRole("list", { name: "我的備課與課堂" })).getAllByRole("link")).toHaveLength(4);
    expect(nav().queryByRole("list", { name: "社群分享" })).not.toBeInTheDocument();
    expect(nav().getByRole("link", { name: "首頁" })).toHaveAttribute("aria-current", "page");
    // The old 最近 list and 通知 are gone; creating starts from the 新增備課 menu or the home cards.
    expect(screen.queryByRole("region", { name: "最近" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "通知" })).not.toBeInTheDocument();
    for (const tool of ["照我的學習單做", "閱讀理解題", "差異化學習單", "課堂活動", "教學套件", "完整學習單", "工作區", "所有學習單", "教材參考", "我的作品"]) {
      expect(nav().queryByRole("link", { name: tool })).not.toBeInTheDocument();
    }

    // 更多 is folded; opening it shows 教材與範本.
    const more = nav().getByRole("button", { name: "更多" });
    expect(more).toHaveAttribute("aria-expanded", "false");
    expect(nav().queryByRole("link", { name: "班級與課例" })).not.toBeInTheDocument();
    await user.click(more);
    expect(more).toHaveAttribute("aria-expanded", "true");
    expect(
      within(nav().getByRole("list", { name: "教材與範本" }))
        .getAllByRole("link")
        .map((a) => [a.textContent, a.getAttribute("href")]),
    ).toEqual([
      ["我的教材", "/materials"],
      ["平台教材", "/reference"],
      ["學習單範本", "/templates"],
    ]);
    // With the names showing, no link repeats its name in a hover tooltip.
    expect(nav().getAllByRole("link").filter((a) => a.hasAttribute("title"))).toEqual([]);
    expect(more).not.toHaveAttribute("title");

    // Nothing unbuilt is offered, and nothing is addressed to developers.
    for (const gone of [/Reflect/, /Share/, /履歷/, /社群動能地圖/, /Teach & Record/, /Phase/, /本輪平台範圍/]) {
      expect(screen.queryByText(gone)).not.toBeInTheDocument();
    }
  });

  it("shows no count of zero and no badge when nothing waits", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(nav().getAllByRole("link").map((a) => a.textContent)).toEqual(["首頁", "我的備課", "課堂紀錄", "課程反思", "班級", "在個人設定編輯"]);
  });

  it("offers 社群 only while the research switch is on", async () => {
    signIn();
    mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/community/worksheets": communityPage([]),
      "GET /api/community/mine": { items: [], total: 0, limit: 5, offset: 0 },
      "GET /api/community/mine/summary": { remixes: 0 },
    });
    renderApp("/");
    await screen.findByRole("navigation", { name: "主要導覽" });
    expect(await nav().findByRole("link", { name: "社群分享" })).toHaveAttribute("href", "/community");
  });

  it("the 課程反思 link marks itself, not 課堂紀錄, on /record?show=reflection", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/runs": [] });
    renderApp("/record?show=reflection");
    await screen.findByRole("navigation", { name: "主要導覽" });
    await waitFor(() => expect(currentNav()).toEqual(["課程反思"]));
  });

  it("＋新增備課 lists the four ways to start; a tool asks its questions in the home chat window", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    const { router } = renderApp("/prep");
    const open = (await screen.findAllByRole("button", { name: /新增備課/ }))[0]!;
    expect(open).toHaveAttribute("aria-expanded", "false");
    await user.click(open);
    // jsdom has no wide screen, so this is the drawer: the panel sits in the column and pushes the navigation down (#567).
    expect(document.getElementById(open.getAttribute("aria-controls") ?? "")).toHaveClass("is-inline");
    const menu = within(document.getElementById(open.getAttribute("aria-controls") ?? "") as HTMLElement);
    // Each entry names its tool in its own path.
    for (const [name, path] of [
      [/Manna 幫我設計/, "/start/worksheet"],
      [/照我的範本設計/, "/start/mimic"],
      [/我想逐步設計/, "/start/stepwise"],
      [/幫我檢核初稿/, "/start/review"],
    ] as const) {
      expect(menu.getByRole("link", { name })).toHaveAttribute("href", path);
    }

    await user.click(menu.getByRole("link", { name: /幫我檢核初稿/ }));
    // The page does not change: the review's questions are asked in the home page's chat window.
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    const card = await screen.findByRole("region", { name: "要檢核的初稿在哪裡？" });
    expect(within(card).getByRole("button", { name: /貼上初稿/ })).toBeInTheDocument();
    expect(within(card).getByRole("button", { name: /上傳 Word／PDF/ })).toBeInTheDocument();
    // Which tool is open is the first row of the answers list.
    const answers = screen.getByRole("list", { name: "已經決定的" });
    expect(within(answers).getByText("要做什麼")).toBeInTheDocument();
    expect(within(answers).getByText("幫我檢核初稿")).toBeInTheDocument();
  });

  it("我的備課's 新增備課 opens the four ways in; an entry opens the chat window on that tool (#567)", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    const { router } = renderApp("/prep");
    const open = within(await screen.findByRole("main")).getByRole("button", { name: "新增備課" });
    await user.click(open);
    expect(open).toHaveAttribute("aria-expanded", "true");
    const panel = document.getElementById(open.getAttribute("aria-controls") ?? "") as HTMLElement;
    expect(panel).not.toHaveClass("is-inline");
    const menu = within(panel);
    expect(menu.getAllByRole("link")).toHaveLength(4);
    await user.click(menu.getByRole("link", { name: /照我的範本設計/ }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(await screen.findByRole("region", { name: "要照哪一份學習單的樣式？" })).toBeInTheDocument();
  });

  it("/start/review opens the home page's chat window on 幫我檢核初稿 (#567)", async () => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp("/start/review");
    expect(await screen.findByRole("region", { name: "要檢核的初稿在哪裡？" })).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/");
  });

  it.each([
    ["/prep", "page"],
    ["/prep/2", "true"],
    ["/worksheets", "true"],
    ["/worksheets/3", "true"],
  ] as const)("%s marks 我的備課 as the current item (%s)", async (path, current) => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
    });
    renderApp(path);
    await screen.findByRole("navigation", { name: "主要導覽" });
    await waitFor(() => expect(currentNav()).toContain("我的備課"));
    expect(nav().getByRole("link", { name: /^我的備課/ })).toHaveAttribute("aria-current", current);
  });

  it("while creating (/create/*), 首頁 is the current sidebar item", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/create/comprehension");
    await screen.findByRole("heading", { level: 1 });
    expect(currentNav()).toEqual(["首頁"]);
  });

  it("folds to icons with a toggle that says whether it is open, and remembers it", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    const { unmount } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const toggle = screen.getByRole("button", { name: "側邊欄" });
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(nav().getByRole("link", { name: /^我的備課/ })).not.toHaveAttribute("title");
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelector(".shell")).toHaveClass("is-collapsed");
    // Folded to icons, each one names itself on hover.
    expect(nav().getByRole("link", { name: /^我的備課/ })).toHaveAttribute("title", "我的備課");
    expect(nav().getByRole("button", { name: "更多" })).toHaveAttribute("title", "更多");
    unmount();

    mockApi(baseRoutes());
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    expect(screen.getByRole("button", { name: "側邊欄" })).toHaveAttribute("aria-expanded", "false");
  });

  it("on a phone, ☰ opens the drawer; Escape, a tap outside and any navigation close it", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/worksheets": [] });
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const menu = screen.getByRole("button", { name: "選單" });
    expect(menu).toHaveAttribute("aria-expanded", "false");
    expect(menu).toHaveAttribute("aria-controls", "shell-sidebar");

    await user.click(menu);
    expect(menu).toHaveAttribute("aria-expanded", "true");
    expect(document.querySelector(".shell")).toHaveClass("is-drawer-open");
    // Focus moves into the drawer, but Tab is not held there.
    expect(document.getElementById("shell-sidebar")).toContainElement(document.activeElement as HTMLElement);
    await user.keyboard("{Escape}");
    expect(menu).toHaveAttribute("aria-expanded", "false");
    expect(menu).toHaveFocus();

    await user.click(menu);
    await user.click(screen.getByRole("heading", { name: HOME, level: 2 }));
    expect(menu).toHaveAttribute("aria-expanded", "false");

    await user.click(menu);
    await user.click(screen.getByRole("button", { name: "關閉選單" }));
    expect(menu).toHaveAttribute("aria-expanded", "false");

    await user.click(menu);
    await user.click(nav().getByRole("link", { name: /^我的備課/ }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep"));
    expect(menu).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelector(".shell")).not.toHaveClass("is-drawer-open");

    await act(() => router.navigate(-1));
    expect(menu).toHaveAttribute("aria-expanded", "false");

    await user.click(menu);
    await user.tab({ shift: true });
    expect(menu).toHaveAttribute("aria-expanded", "false");

    // A navigation that does not come from the drawer closes it too.
    await user.click(menu);
    await act(() => router.navigate("/materials"));
    expect(menu).toHaveAttribute("aria-expanded", "false");
  });

  it.each(["/reflect", "/share", "/profile", "/community", "/no-such-page"])("%s is gone: it leads home", async (path) => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp(path);
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toBeInTheDocument();
  });

  it.each([
    ["/units/1", "倒裝句單元"],
    ["/units", "備課庫"],
  ])("%s is inside 班級 (更多 stays folded)", async (path, heading) => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/units/1/lessons": [] });
    renderApp(path);
    expect(await screen.findByRole("heading", { name: heading, level: 1 })).toBeInTheDocument();
    expect(nav().getByRole("button", { name: "更多" })).toHaveAttribute("aria-expanded", "false");
    expect(currentNav()).toEqual(["班級"]);
  });

  it("a lesson reached from a class marks 班級, not another place", async () => {
    signIn();
    const c = schoolClass();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1": unitWith({ classes: [classRef(c)] }),
      "GET /api/lessons/7": lessonDetail(),
      "GET /api/lessons/7/runs": [],
      "GET /api/lessons/7/sop": { material: null, content: null, updated_at: null },
      "GET /api/worksheets": [],
    });
    renderApp("/lessons/7");
    expect(await screen.findByRole("heading", { name: lessonDetail().title, level: 1 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["班級"]);
  });

  it("教材與範本: 平台教材, 我的教材 and 學習單範本 each mark their page; a template page is inside 學習單範本", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/materials": emptyLibrary() });
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("navigation", { name: "主要導覽" });
    await user.click(nav().getByRole("button", { name: "更多" }));
    await user.click(await screen.findByRole("link", { name: "平台教材" }));
    expect(await screen.findByRole("heading", { name: "平台教材", level: 1 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["平台教材"]);

    await user.click(nav().getByRole("link", { name: "我的教材" }));
    expect(await screen.findByRole("heading", { name: "我的教材", level: 1 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["我的教材"]);

    await user.click(nav().getByRole("link", { name: "學習單範本" }));
    expect(await screen.findByRole("heading", { name: "學習單範本", level: 1 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["學習單範本"]);
  });

  it("the old 我的版型 anchor (/materials#templates) leads to 學習單範本's 我的範本", async () => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp("/materials#templates");
    await waitFor(() => expect(router.state.location.pathname).toBe("/templates"));
    expect(router.state.location.search).toBe("?tab=mine");
    expect(await screen.findByRole("tab", { name: "我的範本" })).toHaveAttribute("aria-selected", "true");
    expect(currentNav()).toEqual(["學習單範本"]);
  });

  it.each(["/library", "/plan"])("the old %s address leads to 備課庫, the list of every unit", async (path) => {
    signIn();
    mockApi(baseRoutes());
    const { router } = renderApp(path);
    await waitFor(() => expect(router.state.location.pathname).toBe("/units"));
    expect(await screen.findByRole("heading", { name: "備課庫", level: 1 })).toBeInTheDocument();
    // The heading is there before the list has loaded.
    expect(await screen.findByRole("link", { name: "倒裝句單元" })).toHaveAttribute("href", "/units/1");
    expect(currentNav()).toEqual(["班級"]);
  });

  it("班級 keeps the class home at /classes; 首頁 leads back", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(nav().getByRole("link", { name: "班級" }));
    expect(await screen.findByRole("heading", { name: "班級", level: 1 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["班級"]);
    await user.click(nav().getByRole("link", { name: "首頁" }));
    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toBeInTheDocument();
    expect(currentNav()).toEqual(["首頁"]);
  });

  it("does not stop a teacher without preferences with a survey", async () => {
    signIn();
    mockApi(baseRoutes({}, null));
    renderApp("/");
    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toBeInTheDocument();
    expect(screen.queryByText(/初次使用設定/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "我的備課偏好" })).toHaveAttribute("href", "/settings/preferences");
  });

  it("puts the notification bell in the top bar, before the gear, with the unread count", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/notifications": {
        items: [{ id: 1, kind: "borrowed", payload: { worksheet_id: 5, title: "雨傘" }, created_at: new Date().toISOString(), read_at: null }],
        unread: 1,
      },
    });
    renderApp("/");
    const bell = await screen.findByRole("button", { name: "通知，1 則未讀" });
    const gear = screen.getByRole("link", { name: "我的備課偏好" });
    expect(bell.compareDocumentPosition(gear)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(bell.closest(".top-tools")).toBe(gear.closest(".top-tools"));
  });

  describe("the automatic fold on the prep page (laptop width)", () => {
    afterEach(() => vi.unstubAllGlobals());
    const stubWidth = (compact: boolean) =>
      vi.stubGlobal("matchMedia", (q: string) => ({
        matches: compact && q.includes("max-width: 79.9375rem"),
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
      }));
    // The session is not mocked: only the shell around the page is under test.
    const routes = () => baseRoutes();

    it("folds to icons without storing it as her choice", async () => {
      signIn();
      stubWidth(true);
      mockApi(routes());
      renderApp("/prep/7");
      const toggle = await screen.findByRole("button", { name: "側邊欄" });
      expect(toggle).toHaveAttribute("aria-expanded", "false");
      expect(document.querySelector(".shell")).toHaveClass("is-collapsed");
      expect(window.localStorage.getItem("manna.sidebarCollapsed")).toBeNull();
    });

    it("stays open on a wide window, and a stored 'open' beats the automatic fold", async () => {
      signIn();
      stubWidth(false);
      mockApi(routes());
      const { unmount } = renderApp("/prep/7");
      expect(await screen.findByRole("button", { name: "側邊欄" })).toHaveAttribute("aria-expanded", "true");
      unmount();

      stubWidth(true);
      window.localStorage.setItem("manna.sidebarCollapsed", "0");
      mockApi(routes());
      renderApp("/prep/7");
      expect(await screen.findByRole("button", { name: "側邊欄" })).toHaveAttribute("aria-expanded", "true");
    });

    it("other pages stay open on a narrow window, and her own toggle is what gets stored", async () => {
      signIn();
      stubWidth(true);
      mockApi(routes());
      const user = userEvent.setup();
      renderApp("/");
      const toggle = await screen.findByRole("button", { name: "側邊欄" });
      expect(toggle).toHaveAttribute("aria-expanded", "true");
      await user.click(toggle);
      expect(window.localStorage.getItem("manna.sidebarCollapsed")).toBe("1");
      await user.click(toggle);
      expect(window.localStorage.getItem("manna.sidebarCollapsed")).toBe("0");
    });
  });
});

describe("search and 我的關鍵字 in the sidebar (#259, #278)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("shows the search entry at the top and 我的關鍵字 with its tags in the sidebar", async () => {
    mockApi({ ...baseRoutes(), "GET /api/me/tags": { tags: [{ id: 1, label: "高二英文" }] } });
    signIn();
    renderApp("/");
    const sidebar = await screen.findByRole("navigation", { name: "主要導覽" });
    expect(screen.getByRole("button", { name: /搜尋/ })).toBeInTheDocument();
    expect(await within(sidebar).findByText("# 高二英文")).toBeInTheDocument();
    expect(within(sidebar).getByRole("button", { name: "新增標籤" })).toBeInTheDocument();
  });

  it("⌘K opens the search from any page", async () => {
    const user = userEvent.setup();
    mockApi({ ...baseRoutes(), "GET /api/search": { items: [] } });
    signIn();
    renderApp("/prep");
    await screen.findByRole("navigation", { name: "主要導覽" });
    // The shortcut is ⌘K on Apple devices; jsdom is not one.
    vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    await user.keyboard("{Meta>}k{/Meta}");
    expect(await screen.findByRole("dialog", { name: "搜尋" })).toBeInTheDocument();
  });
});
