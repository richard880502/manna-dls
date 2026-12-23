// 社群 (docs/COMMUNITY.md): the nav entry only while the PI's switch is on, the three tabs in
// ?tab=, the explore tiles with search and sort, save and remix, the read-only preview overlay,
// 我的分享 with its 不公開／已分享 switch and the sharing dialog, the admin card, and 「改編自」.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type {
  CommunityCard,
  CommunityMine,
  CommunityPreview,
  CommunityShareState,
  WorksheetState,
  WsSheet,
} from "../api/types";
import { chooseRemix, openBarPopover } from "../test/menus";
import { worksheetContent, worksheetState, wsSheet } from "../test/fixtures/worksheet";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { piTeacher, baseRoutes, renderApp, respond, signIn, type MockCall, teacher } from "../test/mockApi";

const nav = () => within(screen.getByRole("navigation", { name: "主要導覽" }));

/** A whole line of text, even when the name in it is a link of its own (#313). */
const line = (text: string) => (_: string, el: Element | null) => el?.tagName === "P" && el.textContent === text;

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

const mine = (overrides: Partial<CommunityMine> = {}): CommunityMine => ({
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
  cover: sheet("我的學習單"),
  hidden: false,
  note: "",
  links: [],
  images: [],
  ...overrides,
});

const preview = (c: CommunityCard): CommunityPreview => {
  const { cover: _cover, saved_at: _saved, has_note: _note, ...meta } = c;
  return { ...meta, level: "standard", sheet: sheet(c.title), blocks: [], note: "", links: [], images: [] };
};

const on = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/community/worksheets": page([card()]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": { items: [mine()], total: 1, limit: 24, offset: 0 },
  ...extra,
});

describe("社群: the PI's switch", () => {
  it("shows no nav entry and sends /community home while the switch is off", async () => {
    signIn();
    const api = mockApi({ ...baseRoutes(), "GET /api/community/worksheets": page([card()]) });
    const { router } = renderApp("/community");
    await screen.findByRole("heading", { name: "今天想準備什麼？", level: 2 });
    expect(router.state.location.pathname).toBe("/");
    expect(nav().queryByRole("link", { name: "社群分享" })).toBeNull();
    expect(screen.queryByText(/社群/)).toBeNull();
    // Nothing about the community was even asked for.
    expect(api.calls.filter((c) => c.path.startsWith("/api/community"))).toEqual([]);
  });

  it("shows 社群 in the sidebar while the switch is on", async () => {
    signIn();
    mockApi(on());
    renderApp("/");
    await screen.findByRole("navigation", { name: "主要導覽" });
    expect(await nav().findByRole("link", { name: "社群分享" })).toHaveAttribute("href", "/community");
  });
});

describe("社群: tabs and explore", () => {
  it("opens on 探索 and keeps the tab in ?tab=", async () => {
    signIn();
    mockApi(on());
    const user = userEvent.setup();
    const { router } = renderApp("/community");
    expect(await screen.findByRole("heading", { name: "社群分享", level: 1 })).toBeInTheDocument();
    expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["探索", "我的收藏", "我的分享"]);
    expect(screen.getByRole("tab", { name: "探索" })).toHaveAttribute("aria-selected", "true");
    await user.click(screen.getByRole("tab", { name: "我的收藏" }));
    expect(router.state.location.search).toBe("?tab=saved");
    await user.click(screen.getByRole("tab", { name: "我的分享" }));
    expect(router.state.location.search).toBe("?tab=mine");
    expect(await screen.findByRole("list", { name: "我的學習單" })).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "探索" }));
    expect(router.state.location.search).toBe("");
  });

  it("draws a tile with title, owner and counts, and searches and sorts by asking the server", async () => {
    signIn();
    const api = mockApi(on());
    const user = userEvent.setup();
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    expect(grid.getByRole("heading", { name: "雨傘架的故事" })).toBeInTheDocument();
    expect(grid.getByText("T-2026-007")).toBeInTheDocument();
    expect(grid.getByLabelText("2 次收藏")).toBeInTheDocument();
    expect(grid.getByLabelText("1 次改編")).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("排序"), "remixed");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("sort=remixed"));
    await user.type(screen.getByRole("searchbox"), "雨傘{Enter}");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("q=%E9%9B%A8%E5%82%98"));
    await user.selectOptions(screen.getByLabelText("類型"), "tiered");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("output=tiered"));
  });

  it("filters 單字學習單 by its 類型 (#642)", async () => {
    signIn();
    const api = mockApi(on());
    const user = userEvent.setup();
    renderApp("/community");
    await screen.findByRole("list", { name: "分享的學習單" });
    expect(within(screen.getByLabelText("類型")).getByRole("option", { name: "單字學習單" })).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("類型"), "vocabulary");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("output=vocabulary"));
  });

  it("sorts by 最相關 while searching and shows where the words were found", async () => {
    signIn();
    const api = mockApi(
      on({
        "GET /api/community/worksheets": (call: { url: string }) =>
          page([
            call.url.includes("q=")
              ? card({ match: { fields: ["title", "text"], snippet: "…雨天把雨傘放進雨傘架…" } })
              : card(),
          ]),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await screen.findByRole("list", { name: "分享的學習單" });
    expect(screen.queryByRole("option", { name: "最相關" })).not.toBeInTheDocument();

    await user.type(screen.getByRole("searchbox"), "雨傘{Enter}");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("sort=relevance"));
    expect(screen.getByLabelText("排序")).toHaveValue("relevance");
    const note = (await screen.findByText("內文：")).closest("p")!;
    expect(note.querySelector("mark")?.textContent).toBe("雨傘");
    expect(screen.getByRole("heading", { name: "雨傘架的故事" }).querySelector("mark")?.textContent).toBe("雨傘");

    await user.click(screen.getByRole("button", { name: "清除搜尋" }));
    await waitFor(() => expect(api.calls.at(-1)?.url).not.toContain("sort=relevance"));
    expect(screen.getByLabelText("排序")).toHaveValue("newest");
  });

  it("says so when nothing matches", async () => {
    signIn();
    mockApi(on({ "GET /api/community/worksheets": page([]) }));
    renderApp("/community");
    expect(await screen.findByText(/還沒有人分享學習單/)).toBeInTheDocument();
  });

  it("shows the kind, the versions and the date under the title", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/community/worksheets": page([
          card(),
          card({ id: 12, title: "分級版", output: "tiered", levels: ["basic", "standard"] }),
        ]),
      }),
    );
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    // One version: no version list.
    expect(grid.getByText("學習單・11/20")).toHaveClass("com-meta");
    expect(grid.getByText("差異化學習單・基礎版／一般版・11/20")).toHaveClass("com-meta");
  });

  it("shows the title in the cover box when there is no cover", async () => {
    signIn();
    mockApi(on({ "GET /api/community/worksheets": page([card({ cover: null })]) }));
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    const empty = grid.getByText("還沒有內容");
    const box = empty.parentElement!;
    expect(box).toHaveClass("com-cover-empty");
    expect(within(box).getByText("雨傘架的故事")).toBeInTheDocument();
  });

  it("toggles 收藏 on a tile and tells the server", async () => {
    signIn();
    const api = mockApi(
      on({
        "POST /api/community/worksheets/11/save": { id: 11, saved: true },
        "DELETE /api/community/worksheets/11/save": { id: 11, saved: false },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    await user.click(grid.getByRole("button", { name: "收藏" }));
    const saved = await grid.findByRole("button", { name: "收藏", pressed: true });
    expect(grid.getByLabelText("3 次收藏")).toBeInTheDocument();
    await user.click(saved);
    expect(await grid.findByRole("button", { name: "收藏", pressed: false })).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/community/worksheets/11/save")).toHaveLength(1);
    expect(api.callsTo("DELETE", "/api/community/worksheets/11/save")).toHaveLength(1);
  });

  it("shows 收藏 at once and takes it back, with the error, when the server refuses", async () => {
    signIn();
    mockApi(
      on({
        "POST /api/community/worksheets/11/save": respond(500, { error: { code: "boom", message: "收藏失敗了。" } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    await user.click(grid.getByRole("button", { name: "收藏" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("收藏失敗了。");
    expect(grid.getByRole("button", { name: "收藏", pressed: false })).toBeInTheDocument();
    expect(grid.getByLabelText("2 次收藏")).toBeInTheDocument();
  });

  it("takes the tile out, with the error, when a 收藏 finds it no longer shared", async () => {
    signIn();
    mockApi(
      on({
        "POST /api/community/worksheets/11/save": respond(404, { error: { code: "not_found", message: "已經不分享了。" } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    await user.click(grid.getByRole("button", { name: "收藏" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("已經不分享了。");
    expect(screen.queryByText("雨傘架的故事")).not.toBeInTheDocument();
  });

  it("remixes into a private copy and goes to it", async () => {
    signIn();
    const api = mockApi(on({ "POST /api/community/worksheets/11/remix": { worksheet_id: 90 } }));
    const user = userEvent.setup();
    const { router } = renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    await chooseRemix(user, grid, "整份拿來改");
    // The optional 貼紙 offer comes first; skipping it opens the copy.
    await user.click(await screen.findByRole("button", { name: "不用了，去看副本" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/worksheets/90"));
    expect(api.callsTo("POST", "/api/community/worksheets/11/remix")).toHaveLength(1);
  });

  it("offers no 拿來改 on a worksheet that is not open to remixing, nor on one's own", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/community/worksheets": page([
          card({ id: 12, title: "不開放改編", allow_remix: false }),
          card({ id: 13, title: "我自己的", is_mine: true }),
        ]),
      }),
    );
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    expect(await grid.findByRole("heading", { name: "不開放改編" })).toBeInTheDocument();
    expect(grid.queryByRole("button", { name: "拿來改" })).toBeNull();
    expect(grid.queryByRole("button", { name: "收藏" })).not.toBeNull();
    expect(grid.getAllByRole("button", { name: "收藏" })).toHaveLength(1);
  });

  it("lists what was saved, and says how many are no longer available", async () => {
    signIn();
    mockApi(on({ "GET /api/community/saves": { ...page([card({ saved: true })]), unavailable: 2 } }));
    renderApp("/community?tab=saved");
    expect(await screen.findByRole("heading", { name: "雨傘架的故事" })).toBeInTheDocument();
    expect(screen.getByText(/有 2 份收藏的學習單已經取消分享/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "收藏", pressed: true })).toBeInTheDocument();
  });
});

describe("社群: the preview", () => {
  it("opens the read-only sheet, keeps focus inside and closes with Esc and ×", async () => {
    signIn();
    const c = card();
    const api = mockApi(on({ "GET /api/community/worksheets/11": preview(c) }));
    const user = userEvent.setup();
    renderApp("/community");
    const opener = await screen.findByRole("button", { name: "預覽：雨傘架的故事" });
    await user.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    expect(await within(dialog).findByText("Who put the stand outside?")).toBeInTheDocument();
    expect(api.callsTo("GET", "/api/community/worksheets/11")).toHaveLength(1);
    // Read-only: none of the editing or copying tools of a block.
    expect(within(dialog).queryByRole("button", { name: /複製/ })).toBeNull();
    expect(within(dialog).getByText("T-2026-007")).toBeInTheDocument();
    // The focus trap: Tab stays in the dialog.
    for (let i = 0; i < 8; i++) await user.tab();
    expect(dialog.contains(document.activeElement)).toBe(true);

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(opener).toHaveFocus();

    await user.click(opener);
    await user.click(await screen.findByRole("button", { name: "關閉" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("saves and remixes from the preview, and says when the owner did not allow remixing", async () => {
    signIn();
    const c = card({ allow_remix: false });
    mockApi(
      on({
        "GET /api/community/worksheets": page([c]),
        "GET /api/community/worksheets/11": preview(c),
        "POST /api/community/worksheets/11/save": { id: 11, saved: true },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("這份學習單的老師沒有開放改編。")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "拿來改" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "收藏" }));
    expect(await within(dialog).findByRole("button", { name: "收藏", pressed: true })).toBeInTheDocument();
  });

  it("shows the error when the worksheet was withdrawn meanwhile", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/community/worksheets/11": respond(404, {
          error: { code: "not_found", message: "找不到這份分享的學習單，它可能已經取消分享。" },
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    expect(await screen.findByText(/可能已經取消分享/)).toBeInTheDocument();
  });
});

describe("社群: 我的分享", () => {
  const shareState = (over: Partial<CommunityShareState> = {}): CommunityShareState => ({
    id: 31,
    post_id: 7,
    shared: true,
    shared_at: "2026-11-24T08:00:00Z",
    name: "anonymous",
    allow_remix: true,
    hidden: false,
    note: "",
    links: [],
    images: [],
    ...over,
  });

  it("starts private; the switch opens a dialog that says what is shown before anything is shared", async () => {
    signIn();
    const api = mockApi(
      on({ "GET /api/me": { ...teacher, public_name: "林老師" }, "PUT /api/worksheets/31/share": shareState() }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    const toggle = await screen.findByRole("switch", { name: "分享：我的學習單" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(within(toggle).getByText("不公開")).toBeInTheDocument();

    await user.click(toggle);
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(api.callsTo("PUT", "/api/worksheets/31/share")).toHaveLength(0);
    expect(within(dialog).getByText("其他老師看得到")).toBeInTheDocument();
    expect(within(dialog).getByText("其他老師看不到")).toBeInTheDocument();
    expect(within(dialog).getByText(/隨時都可以撤回/)).toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: /公開名稱：顯示「林老師」/ })).toBeInTheDocument();
    // She has a 公開名稱, so a new share starts on it (匿名 is one click away).
    expect(within(dialog).getByRole("radio", { name: /公開名稱：顯示「林老師」/ })).toBeChecked();
    expect(within(dialog).getByRole("radio", { name: /匿名：顯示「一位老師」/ })).not.toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "允許其他老師改編" })).toBeChecked();
    // 匿名 hides the research id from the other teachers, not from the research team.
    expect(within(dialog).getByText("不論選哪一種，主持人（研究團隊）管理社群時都看得到是誰分享的。")).toBeInTheDocument();
    expect(within(dialog).getByText(/有教材原文和參考答案，但沒有你的教師備註/)).toBeInTheDocument();

    await user.click(within(dialog).getByRole("checkbox", { name: "允許其他老師改編" }));
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({
      shared: true,
      name: "name",
      allow_remix: false,
    });
    expect(screen.getByRole("switch", { name: "分享：我的學習單" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("已分享")).toBeInTheDocument();
  });

  it("shares under the 公開名稱: one typed in the dialog is saved to the account first", async () => {
    signIn();
    const api = mockApi(
      on({
        "PUT /api/me/public-name": (call: MockCall) => ({ public_name: (call.body as { public_name: string }).public_name }),
        "PUT /api/worksheets/31/share": shareState({ name: "name" }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = within(await screen.findByRole("dialog", { name: "分享這份學習單" }));
    // The account has no 公開名稱 yet, so a new share starts on 匿名 and the radio says it will show the name she sets.
    expect(dialog.getByRole("radio", { name: /匿名/ })).toBeChecked();
    await user.click(dialog.getByRole("radio", { name: /公開名稱：顯示你設定的名字/ }));
    // Nothing typed: the dialog asks for it, nothing is sent.
    await user.click(dialog.getByRole("button", { name: "分享" }));
    expect(await dialog.findByText("請先填公開名稱，或選匿名。")).toBeInTheDocument();
    expect(api.callsTo("PUT", "/api/worksheets/31/share")).toHaveLength(0);

    await user.type(dialog.getByRole("textbox", { name: "你的公開名稱" }), "王老師");
    expect(dialog.getByText(/其他老師會看到「王老師」。/)).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/me/public-name")).toEqual({ public_name: "王老師" });
    const order = api.calls.map((c) => `${c.method} ${c.path}`);
    expect(order.indexOf("PUT /api/me/public-name")).toBeLessThan(order.indexOf("PUT /api/worksheets/31/share"));
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({ shared: true, name: "name", allow_remix: true });
  });

  it("cancelling the dialog shares nothing", async () => {
    signIn();
    const api = mockApi(on({ "PUT /api/worksheets/31/share": shareState() }));
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    await user.click(await screen.findByRole("button", { name: "取消" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.callsTo("PUT", "/api/worksheets/31/share")).toHaveLength(0);
    expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "false");
  });

  it("withdraws at once with the switch, without a confirmation", async () => {
    signIn();
    const api = mockApi(
      on({
        "GET /api/community/mine": {
          items: [mine({ shared: true, name: "name", saves: 3, remixes: 2 })],
          total: 1,
          limit: 24,
          offset: 0,
        },
        "PUT /api/worksheets/31/share": shareState({ shared: false, shared_at: null, name: null }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    const toggle = await screen.findByRole("switch", { name: "分享：我的學習單" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    expect(screen.getByLabelText("3 次收藏")).toBeInTheDocument();
    await user.click(toggle);
    await waitFor(() => expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "false"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({ shared: false });
  });

  it("lists the stickers a worksheet received, and opens the row a notification points at", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/community/mine": {
          items: [
            mine({ shared: true, sticker_kinds: [{ sticker: "thank_you", count: 2 }, { sticker: "so_useful", count: 1 }] }),
            mine({ id: 32, title: "第二份", shared: true }),
          ],
          total: 2,
          limit: 24,
          offset: 0,
        },
      }),
    );
    renderApp("/community?tab=mine&worksheet=31");
    const list = within(await screen.findByRole("list", { name: "收到的貼紙" }));
    expect(list.getByText("謝謝分享")).toBeInTheDocument();
    expect(list.getByText("×2")).toBeInTheDocument();
    expect(list.getByText("好用")).toBeInTheDocument();
    expect(list.getByText("×1")).toBeInTheDocument();
    const row = document.getElementById("mine-ws-31")!;
    expect(row).toHaveClass("is-target");
    // The focus moves in an effect after the row is drawn: on a busy machine that can come a
    // moment after the list is there.
    await waitFor(() => expect(within(row).getByRole("link", { name: "我的學習單" })).toHaveFocus());
  });

  it("keeps a saved 匿名 even though she now has a 公開名稱", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/me": { ...teacher, public_name: "林老師" },
        "GET /api/community/mine": {
          items: [mine({ shared: true, name: "anonymous", allow_remix: true })],
          total: 1,
          limit: 24,
          offset: 0,
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "分享設定" }));
    const dialog = await screen.findByRole("dialog", { name: "分享設定" });
    expect(within(dialog).getByRole("radio", { name: /匿名/ })).toBeChecked();
  });

  it("changes the options of a shared worksheet in the same dialog", async () => {
    signIn();
    const api = mockApi(
      on({
        "GET /api/community/mine": {
          items: [mine({ shared: true, name: "name", allow_remix: true })],
          total: 1,
          limit: 24,
          offset: 0,
        },
        "PUT /api/worksheets/31/share": shareState({ name: "anonymous" }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "分享設定" }));
    const dialog = await screen.findByRole("dialog", { name: "分享設定" });
    expect(within(dialog).getByRole("radio", { name: /公開名稱/ })).toBeChecked();
    await user.click(within(dialog).getByRole("radio", { name: /匿名/ }));
    await user.click(within(dialog).getByRole("button", { name: "儲存設定" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({
      shared: true,
      name: "anonymous",
      allow_remix: true,
    });
  });
});

describe("社群: the admin switch", () => {
  const pi = piTeacher;

  it("has a card in 模型與研究設定 and a row in 總覽", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/community-settings": { enabled: false, resources_enabled: true },
      "PUT /api/admin/community-settings": (call: { body: unknown }) => ({
        enabled: (call.body as { enabled: boolean }).enabled,
        resources_enabled: true,
      }),
      "GET /api/admin/community/posts": { items: [], total: 0, limit: 60, offset: 0 },
      "GET /api/admin/ai-model": {
        active: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
        source: "env",
        changed_by: null,
        changed_at: null,
        env_default: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
        providers: [],
        efforts: ["low"],
        timeout_range: { min: 30, max: 900 },
      },
      "GET /api/admin/settings": { route_choice_enabled: true },
      "GET /api/admin/accounts": [],
      "GET /api/admin/prompts": { groups: [], registry: [], try_keys: [], prompts: [] },
    });
    const user = userEvent.setup();
    renderApp("/admin");
    const list = within(await screen.findByRole("list", { name: "目前設定" }));
    const row = (await list.findByRole("heading", { name: "社群" })).closest("li") as HTMLElement;
    expect(await within(row).findByText("關閉")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "模型與研究設定" }));
    const card = await screen.findByRole("region", { name: "社群" });
    const box = within(card).getByRole("checkbox", { name: /開放老師在社群分享/ });
    expect(box).not.toBeChecked();
    await user.click(box);
    await waitFor(() => expect(within(card).getByRole("checkbox", { name: /開放老師在社群分享/ })).toBeChecked());
    expect(api.lastBody("PUT", "/api/admin/community-settings")).toEqual({ enabled: true });
    expect(within(card).getByText("開啟")).toBeInTheDocument();
    // The PI's list of posts comes with the main switch.
    expect(await screen.findByRole("region", { name: "社群貼文" })).toBeInTheDocument();
  });
});

describe("社群: 改編自", () => {
  const wsState = (
    remixed: WorksheetState["remixed_from"],
    composed: WorksheetState["composed_from"] = [],
  ): WorksheetState => worksheetState({
    id: 90,
    title: "改過的學習單",
    filename: "x",
    generated: true,
    levels: ["standard"],
    version_no: 1,
    created_at: "2026-11-24T08:00:00Z",
    updated_at: "2026-11-24T08:00:00Z",
    material: {
      title: "t",
      paragraphs: [{ id: "p1", text: "x" }],
      source: { kind: "pasted", lesson_id: null, material_version_no: null, note: "" },
    },
    versions_count: 1,
    saved_at: "2026-11-24T08:00:00Z",
    content: worksheetContent([], { show_objectives: false, levels: ["standard"] }),
    remixed_from: remixed,
    composed_from: composed,
  });

  it("names the original and how its owner chose to be shown, and only while it is available", async () => {
    signIn();
    mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/worksheets/90": wsState({ id: 11, title: "雨傘架的故事", owner_name: "一位老師" }),
      "GET /api/worksheets/91": wsState(null),
    });
    const user = userEvent.setup();
    const first = renderApp("/worksheets/90");
    await screen.findByRole("button", { name: "關於這份學習單" });
    await openBarPopover(user, "關於這份學習單");
    expect(await screen.findByText(line("改編自「雨傘架的故事」（一位老師）"))).toBeInTheDocument();
    // 「一位老師」 has no card, so it is not a link.
    expect(screen.queryByRole("link", { name: "一位老師" })).toBeNull();
    first.unmount();
    renderApp("/worksheets/91");
    await screen.findByRole("button", { name: "關於這份學習單" });
    await openBarPopover(user, "關於這份學習單");
    expect(screen.queryByText(/改編自/)).toBeNull();
  });

  it("names every source of a composed worksheet that is still shared", async () => {
    signIn();
    mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/worksheets/90": wsState(null, [
        { id: 11, title: "雨傘架的故事", owner_name: "一位老師" },
        { id: 12, title: "第二份", owner_name: "T-2026-007", owner_key: "card-7" },
      ]),
    });
    renderApp("/worksheets/90");
    await screen.findByRole("button", { name: "關於這份學習單" });
    await openBarPopover(userEvent.setup(), "關於這份學習單");
    expect(await screen.findByText(line("改編自「雨傘架的故事」（一位老師）、「第二份」（T-2026-007）"))).toBeInTheDocument();
    // A named source opens its card (#313).
    expect(screen.getByRole("link", { name: "T-2026-007" })).toHaveAttribute("href", "/community/teachers/card-7");
  });
});
