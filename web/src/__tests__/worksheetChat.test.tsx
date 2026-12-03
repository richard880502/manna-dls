// 用對話修改: a worksheet made outside a 備課對話 (逐步設計, 初稿檢核) opens one from its page; the
// conversation shows that worksheet beside it before any turn, the bar's words change it, and
// 我的作品 lists the conversation as that worksheet's row.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { PrepSession, PrepSessionSummary, WorksheetSummary, WsAudience } from "../api/types";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { DRAFT_CHECK_QUESTION, prepConfig } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { versionedPrepSheet, versionedPrepWorksheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const WS = "/api/worksheets/11";
const S7 = "/api/prep-sessions/7";
const PROMPT = "Why did she start it?";

beforeEach(() => {
  signIn();
  prepConfig.pollMs = 20;
  worksheetConfig.pollMs = 20;
});

/** The worksheet 11 (generated), in conversation `session` or in none. */
const worksheet = (session: number | null) => ({ ...versionedPrepWorksheet(PROMPT), prep_session_id: session });

/** The conversation 7, opened for worksheet 11 and without a turn yet. */
const opened = (entry: string | null = "lesson", overrides: Partial<PrepSession> = {}): PrepSession =>
  prepSession([], {
    title: "學習單一",
    material: { id: 5, title: "The Umbrella Stand" },
    last_kind: null,
    source_worksheet_id: 11,
    source_worksheet: { id: 11, title: "學習單一", version_no: 3, running: false, entry },
    ...overrides,
  });

const routes = (session: number | null, conversation: PrepSession = opened()) => ({
  ...baseRoutes(),
  [`GET ${WS}`]: worksheet(session),
  [`GET ${WS}/sheet`]: (c: MockCall) =>
    versionedPrepSheet((new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
  [`GET ${WS}/checks`]: [],
  [`GET ${WS}/comments`]: [],
  [`GET ${WS}/proposals`]: [],
  "GET /api/worksheets": [],
  "GET /api/materials/5": { id: 5, title: "The Umbrella Stand", text: "x", paragraphs: [] },
  "GET /api/materials/5/annotations": [],
  [`POST ${WS}/prep-session`]: { session_id: 7, created: session === null },
  [`GET ${S7}`]: conversation,
  [`POST ${S7}/turns`]: conversation,
});

describe("用對話修改 on a worksheet made outside a conversation", () => {
  it("opens the worksheet's conversation, which shows it beside the chat and changes it", async () => {
    const api = mockApi(routes(null));
    const user = userEvent.setup();
    const { router } = renderApp("/worksheets/11");
    const open = await screen.findByRole("button", { name: "用對話修改" });
    expect(screen.queryByRole("link", { name: "回到備課對話" })).not.toBeInTheDocument();

    await user.click(open);
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.callsTo("POST", `${WS}/prep-session`)).toHaveLength(1);

    // No turn yet: the worksheet is beside the conversation already, editable, with what to do.
    expect(await screen.findByText(/說說想怎麼改這份學習單/)).toBeInTheDocument();
    const pane = within(screen.getByRole("complementary", { name: "目前的學習單" }));
    expect(await pane.findByRole("textbox", { name: "題目 1" })).toHaveValue(PROMPT);
    expect(screen.queryByText(/SIOP 檢核/)).not.toBeInTheDocument();
    // Only one worksheet: no picker.
    expect(screen.queryByRole("combobox", { name: "學習單" })).not.toBeInTheDocument();

    // The bar's words change it (the server's latest worksheet: no id to send).
    const bar = screen.getByRole("textbox", { name: "給 Manna 的話" });
    await user.type(bar, "第 1 題改簡單一點{Enter}");
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "第 1 題改簡單一點" });
  });

  it("a worksheet in a conversation links back to it instead", async () => {
    mockApi(routes(7));
    renderApp("/worksheets/11");
    expect(await screen.findByRole("link", { name: "回到備課對話" })).toHaveAttribute("href", "/prep/7");
    expect(screen.queryByRole("button", { name: "用對話修改" })).not.toBeInTheDocument();
  });

  it("says why it could not open, and stays on the page", async () => {
    mockApi({
      ...routes(null),
      [`POST ${WS}/prep-session`]: respond(404, { error: { code: "not_found", message: "找不到這份學習單。" } }),
    });
    const user = userEvent.setup();
    const { router } = renderApp("/worksheets/11");
    await user.click(await screen.findByRole("button", { name: "用對話修改" }));
    expect(await screen.findByText("找不到這份學習單。")).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/worksheets/11");
  });

  it("a worksheet converted from 初稿檢核 offers to ask by its SIOP check", async () => {
    mockApi(routes(7, opened("draft_review", { source_worksheet: { id: 11, title: "學習單一", version_no: 3, running: false, entry: "draft_review", draft_review: { review_id: 7, version_no: 1, title: "初稿" } } })));
    const user = userEvent.setup();
    renderApp("/prep/7");
    expect(await screen.findByText(/Manna 讀得到這份初稿最近一次的 SIOP 檢核/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "回 SIOP 檢核" })).toHaveAttribute("href", "/draft-reviews/7");
    const ask = within(screen.getByRole("group", { name: "可以這樣問" }));
    await user.click(ask.getByRole("button", { name: DRAFT_CHECK_QUESTION }));
    // Filled in, not sent: the teacher picks the item first.
    expect(screen.getByRole("textbox", { name: "給 Manna 的話" })).toHaveValue(DRAFT_CHECK_QUESTION);
  });

  it("once a turn made another worksheet, the one it was opened for is still in the picker", async () => {
    const made = prepTurn({
      id: 101,
      kind: "worksheet",
      request: "做學習單",
      worksheet: { id: 12, title: "新的學習單", version_no: 1, running: false },
    });
    const conversation = { ...opened(), turns: [made], last_kind: "worksheet" as const };
    const api = mockApi({
      ...routes(7, conversation),
      "GET /api/worksheets/12": { ...worksheet(7), id: 12, title: "新的學習單" },
      "GET /api/worksheets/12/sheet": (c: MockCall) =>
        versionedPrepSheet((new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
      "GET /api/worksheets/12/comments": [],
      "GET /api/worksheets/12/proposals": [],
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    const picker = await screen.findByRole("combobox", { name: "學習單" });
    expect(within(picker).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "原本的學習單：學習單一",
      "第 1 則：新的學習單",
    ]);
    expect(picker).toHaveValue("101");
    // The bar works on the one picked: the original is asked for by id.
    await user.selectOptions(picker, "原本的學習單：學習單一");
    const bar = screen.getByRole("textbox", { name: "給 Manna 的話" });
    await user.type(bar, "改第 1 題{Enter}");
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "改第 1 題", worksheet_id: 11 });
  });
});

describe("我的作品", () => {
  const summary = (overrides: Partial<PrepSessionSummary>): PrepSessionSummary => ({
    id: 7,
    title: "學習單一",
    material: { id: 5, title: "The Umbrella Stand" },
    topic: null,
    class: null,
    template: null,
    turn_count: 0,
    last_kind: null,
    preview_worksheet: null,
    preview_text: null,
    source_worksheet_id: 11,
    updated_at: "2026-11-15T09:00:00Z",
    created_at: "2026-11-15T08:00:00Z",
    ...overrides,
  });
  const sheet: WorksheetSummary = {
    id: 11,
    title: "學習單一",
    filename: "x",
    lesson: null,
    class_id: null,
    generated: true,
    levels: ["standard"],
    version_no: 3,
    created_at: "2026-11-10T08:00:00Z",
    updated_at: "2026-11-10T09:00:00Z",
    prep_session_id: 7,
  };

  it("labels draft review worksheets and their conversations in My Works", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions": { sessions: [summary({ source_worksheet_entry: "draft_review" })] },
      "GET /api/worksheets": [{ ...sheet, id: 12, title: "初稿學習單", prep_session_id: null, entry: "draft_review" }],
      "GET /api/stepwise-lessons": [],
    });
    renderApp("/prep");
    const list = within(await screen.findByRole("list", { name: "我的作品" }));
    for (const name of ["學習單一", "初稿學習單"]) {
      expect(within(list.getByRole("link", { name }).closest("li")!).getByText("來自初稿檢核")).toBeInTheDocument();
    }
  });

  it("lists a conversation opened for a worksheet as that worksheet's 學習單 row, while it only chats about it", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions": {
        sessions: [
          summary({}),
          summary({ id: 8, title: "聊過的學習單", last_kind: "chat", turn_count: 1, source_worksheet_id: 12 }),
          summary({ id: 9, title: "做了活動", last_kind: "activity", turn_count: 1, source_worksheet_id: 13 }),
        ],
      },
      "GET /api/worksheets": [sheet],
      "GET /api/stepwise-lessons": [],
    });
    const user = userEvent.setup();
    renderApp("/prep");
    const list = within(await screen.findByRole("list", { name: "我的作品" }));
    // The worksheet itself is not a second row: the conversation stands for it.
    expect(list.getAllByRole("link").map((a) => a.getAttribute("href"))).toEqual(["/prep/7", "/prep/8", "/prep/9"]);
    const card = (name: string) => within(list.getByRole("link", { name }).closest("li") as HTMLElement);
    expect(card("學習單一").getByText("完整學習單")).toBeInTheDocument();
    expect(card("聊過的學習單").getByText("完整學習單")).toBeInTheDocument();
    expect(card("做了活動").getByText("課堂活動")).toBeInTheDocument();

    const chips = within(screen.getByRole("group", { name: "作品類型" }));
    await user.click(chips.getByRole("button", { name: /^學習單/ }));
    expect(list.getAllByRole("link").map((a) => a.getAttribute("href"))).toEqual(["/prep/7", "/prep/8"]);
  });
});
