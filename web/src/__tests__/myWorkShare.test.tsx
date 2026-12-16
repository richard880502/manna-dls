// 我的備課's 分享: a worksheet's own row and a session's card share through the dialog of
// 社群 → 我的分享; 已分享 opens the settings with 撤回分享; nothing while the community is off.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityMine, CommunityShareState, PrepSessionSummary, WorksheetSummary } from "../api/types";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const session = (overrides: Partial<PrepSessionSummary> = {}): PrepSessionSummary => ({
  id: 7,
  title: "The Umbrella Stand",
  material: { id: 5, title: "The Umbrella Stand" },
  topic: null,
  class: null,
  template: null,
  turn_count: 1,
  last_kind: "worksheet",
  preview_worksheet: null,
  preview_text: null,
  source_worksheet_id: null,
  updated_at: "2026-11-15T09:00:00Z",
  created_at: "2026-11-15T08:00:00Z",
  kinds: [overrides.last_kind ?? "worksheet"],
  ...overrides,
});

const sheet = (overrides: Partial<WorksheetSummary> = {}): WorksheetSummary => ({
  id: 21,
  title: "獨立的學習單",
  filename: "x",
  lesson: null,
  class_id: null,
  generated: true,
  shared: false,
  levels: ["standard"],
  version_no: 1,
  created_at: "2026-11-10T08:00:00Z",
  updated_at: "2026-11-10T09:00:00Z",
  prep_session_id: null,
  ...overrides,
});

const mine = (overrides: Partial<CommunityMine> = {}): CommunityMine => ({
  id: 21,
  title: "獨立的學習單",
  updated_at: "2026-11-10T09:00:00Z",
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
  ...overrides,
});

const state = (overrides: Partial<CommunityShareState> = {}): CommunityShareState => ({
  id: 21,
  post_id: 4,
  shared: true,
  shared_at: "2026-12-03T08:00:00Z",
  name: "anonymous",
  allow_remix: true,
  hidden: false,
  note: "",
  links: [],
  images: [],
  ...overrides,
});

const sessions = [
  session({ id: 7, preview_worksheet: { id: 22, version_no: 2 }, updated_at: "2026-11-15T09:00:00Z" }),
  session({ id: 8, title: "暖身遊戲", last_kind: "activity", updated_at: "2026-11-12T09:00:00Z" }),
];

const routes = (worksheets: WorksheetSummary[], extra: Record<string, unknown> = {}, on = true) => ({
  ...baseRoutes({ community_enabled: on }),
  "GET /api/prep-sessions": { sessions },
  "GET /api/worksheets": worksheets,
  ...extra,
});

const worksheets = (first: Partial<WorksheetSummary> = {}) => [
  sheet(first),
  // Made in session 7: the session's card stands for it.
  sheet({ id: 22, title: "屬於備課 7 的學習單", prep_session_id: 7, updated_at: "2026-11-16T09:00:00Z" }),
  // Not made yet: nothing to share.
  sheet({ id: 23, title: "還沒產生的學習單", generated: false, levels: [], updated_at: "2026-11-17T09:00:00Z" }),
];

const list = () => within(screen.getByRole("list", { name: "我的備課" }));
const card = (title: string) => within(list().getByRole("link", { name: title }).closest("li") as HTMLElement);

describe("我的備課: 分享", () => {
  it("offers 分享 on a worksheet and on the session card that shows one, and shares through the dialog", async () => {
    signIn();
    const api = mockApi(
      routes(worksheets(), {
        "GET /api/worksheets/21/share": mine(),
        "PUT /api/worksheets/21/share": state(),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    // The session's card shares the worksheet it shows, named in the button.
    expect(card("The Umbrella Stand").getByRole("button", { name: "分享 屬於備課 7 的學習單" })).toBeInTheDocument();
    expect(card("還沒產生的學習單").queryByRole("button", { name: /分享/ })).toBeNull();
    expect(card("暖身遊戲").queryByRole("button", { name: /分享/ })).toBeNull();

    await user.click(card("獨立的學習單").getByRole("button", { name: "分享 獨立的學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(api.callsTo("PUT", "/api/worksheets/21/share")).toHaveLength(0);
    expect(within(dialog).getByText("其他老師看得到")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "撤回分享" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/21/share")).toEqual({
      shared: true,
      name: "anonymous",
      allow_remix: true,
    });
    expect(card("獨立的學習單").getByRole("button", { name: "已分享 獨立的學習單：分享設定" })).toHaveTextContent(
      "已分享",
    );
  });

  it("已分享 opens the settings, where 撤回分享 withdraws at once", async () => {
    signIn();
    const api = mockApi(
      routes(worksheets({ shared: true }), {
        "GET /api/worksheets/21/share": mine({ shared: true, name: "name", hidden: true }),
        "PUT /api/worksheets/21/share": state({ shared: false, shared_at: null, name: null }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    // The list view has the same control.
    await user.click(within(screen.getByRole("group", { name: "檢視方式" })).getByRole("button", { name: "清單" }));
    await user.click(await screen.findByRole("button", { name: "已分享 獨立的學習單：分享設定" }));
    const dialog = await screen.findByRole("dialog", { name: "分享設定" });
    expect(within(dialog).getByText(/主持人已將這則分享隱藏/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "撤回分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/21/share")).toEqual({ shared: false });
    expect(await screen.findByRole("button", { name: "分享 獨立的學習單" })).toBeInTheDocument();
  });

  it("says why the dialog could not open, on the item", async () => {
    signIn();
    mockApi(
      routes(worksheets(), {
        "GET /api/worksheets/21/share": respond(404, { error: { code: "not_found", message: "找不到這份學習單。" } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    await user.click(card("獨立的學習單").getByRole("button", { name: "分享 獨立的學習單" }));
    expect(await card("獨立的學習單").findByText("找不到這份學習單。")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("opens the dialog for the last 分享 pressed, even when an earlier answer comes later", async () => {
    signIn();
    let answerFirst: (value: CommunityMine) => void = () => undefined;
    mockApi(
      routes(worksheets(), {
        "GET /api/worksheets/21/share": () => new Promise<CommunityMine>((resolve) => (answerFirst = resolve)),
        "GET /api/worksheets/22/share": mine({ id: 22, title: "屬於備課 7 的學習單" }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    const first = card("獨立的學習單").getByRole("button", { name: "分享 獨立的學習單" });
    await user.click(first);
    expect(first).toHaveAttribute("aria-disabled", "true");
    await user.click(card("The Umbrella Stand").getByRole("button", { name: "分享 屬於備課 7 的學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(within(dialog).getByText("屬於備課 7 的學習單")).toBeInTheDocument();
    answerFirst(mine());
    await waitFor(() => expect(first).not.toHaveAttribute("aria-disabled"));
    expect(within(screen.getByRole("dialog")).getByText("屬於備課 7 的學習單")).toBeInTheDocument();
    expect(within(screen.getByRole("dialog")).queryByText("獨立的學習單")).toBeNull();
  });

  it("has no 分享 while the community is off", async () => {
    signIn();
    const api = mockApi(routes(worksheets({ shared: true }), {}, false));
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    expect(list().queryByRole("button", { name: /分享/ })).toBeNull();
    expect(list().getAllByRole("button", { name: /^刪除/ }).length).toBeGreaterThan(0);
    expect(api.calls.filter((c) => c.path.endsWith("/share"))).toEqual([]);
  });

  it("我的分享's settings dialog withdraws too", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/community/mine": { items: [mine({ shared: true, name: "name" })], total: 1, limit: 24, offset: 0 },
      "PUT /api/worksheets/21/share": state({ shared: false, shared_at: null, name: null }),
    });
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "分享設定" }));
    const dialog = await screen.findByRole("dialog", { name: "分享設定" });
    await user.click(within(dialog).getByRole("button", { name: "撤回分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/21/share")).toEqual({ shared: false });
    expect(screen.getByRole("switch", { name: "分享：獨立的學習單" })).toHaveAttribute("aria-checked", "false");
  });

  it("a session with several worksheets picks which one to share, and says which are shared", async () => {
    signIn();
    const l8 = session({
      id: 9,
      title: "L8 Convenience Stores",
      last_kind: "tiered",
      kinds: ["worksheet", "tiered"],
      preview_worksheet: { id: 32, version_no: 1 },
      sheets: [{ id: 31, seq: 1, kind: "worksheet" }, { id: 32, seq: 2, kind: "tiered" }],
      updated_at: "2026-11-18T09:00:00Z",
    });
    const rows = [
      sheet({ id: 31, title: "便利商店學習單", prep_session_id: 9, updated_at: "2026-11-18T08:00:00Z" }),
      sheet({
        id: 32,
        title: "便利商店差異化學習單",
        prep_session_id: 9,
        shared: true,
        updated_at: "2026-11-18T09:00:00Z",
      }),
    ];
    const api = mockApi(
      routes(rows, {
        "GET /api/prep-sessions": { sessions: [l8] },
        "GET /api/worksheets/31/share": mine({ id: 31, title: "便利商店學習單" }),
        "PUT /api/worksheets/31/share": state({ id: 31 }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的備課" });
    const pick = card("L8 Convenience Stores").getByRole("button", {
      name: "已分享：第 2 則・差異化學習單（L8 Convenience Stores）：選要分享的學習單",
    });
    expect(pick).toHaveTextContent("已分享：第 2 則・差異化學習單");
    await user.click(pick);
    const menu = card("L8 Convenience Stores").getByRole("group", { name: "要分享哪一份學習單" });
    expect(within(menu).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "第 1 則：便利商店學習單",
      "第 2 則・差異化學習單：便利商店差異化學習單（已分享）",
    ]);
    await user.click(within(menu).getByRole("button", { name: "第 1 則：便利商店學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(api.callsTo("GET", "/api/worksheets/31/share")).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({
      shared: true,
      name: "anonymous",
      allow_remix: true,
    });
    expect(
      card("L8 Convenience Stores").getByRole("button", {
        name: "已分享 2 份（L8 Convenience Stores）：選要分享的學習單",
      }),
    ).toHaveTextContent("已分享 2 份");
  });
});
