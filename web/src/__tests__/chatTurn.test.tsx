// 備課對話：工具式對話（kind "chat"）、並排的對話與學習單，以及舊的 ask／revise 輪次。
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  PrepChatResult,
  PrepKind,
  PrepSession,
  PrepTurn,
  RunProgress,
  WorksheetState,
  WsAudience,
  WsSheet,
} from "../api/types";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { prepConfig } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { worksheetContent, worksheetState, wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const S7 = "/api/prep-sessions/7";
const PLACEHOLDER = "問問題，或說要怎麼改學習單（例如：把 C 區第 2 題改成比較表）";

beforeEach(() => {
  signIn();
  prepConfig.pollMs = 20;
  worksheetConfig.pollMs = 20;
});
afterEach(() => {
  vi.unstubAllGlobals();
});

// ---------------------------------------------------------------- fixtures

let nextId = 500;
const turn = (kind: PrepKind, overrides: Partial<PrepTurn> = {}): PrepTurn => prepTurn({
  id: ++nextId,
  kind,
  request: "說明",
  created_at: "2026-11-25T08:00:00Z",
  finished_at: "2026-11-25T08:01:00Z",
  ...overrides,
});

const sheetTurn = (id: number, title: string, version = 3): PrepTurn =>
  turn("worksheet", { id, request: "做學習單", worksheet: { id: id === 102 ? 12 : 11, title, version_no: version, running: false } });

const session = (turns: PrepTurn[], overrides: Partial<PrepSession> = {}) => prepSession(turns, {
  id: 7,
  title: "The Umbrella Stand",
  material: { id: 5, title: "The Umbrella Stand" },
  last_kind: "worksheet",
  updated_at: "2026-11-25T09:00:00Z",
  created_at: "2026-11-25T08:00:00Z",
  ...overrides,
});

const worksheet = (id: number, title: string, version = 3): WorksheetState => worksheetState({
  id,
  title,
  filename: title,
  generated: true,
  levels: ["standard"],
  version_no: version,
  created_at: "2026-11-25T08:00:00Z",
  updated_at: "2026-11-25T08:00:00Z",
  material: {
    title,
    paragraphs: [{ id: "p1", text: "Mrs. Lin put an umbrella stand outside her shop." }],
    source: { kind: "library", lesson_id: null, material_version_no: null, note: "", material_id: 5 },
  },
  versions_count: version,
  saved_at: "2026-11-25T08:00:00Z",
  content: worksheetContent([], { levels: ["standard"] }),
  prep_session_id: 7,
});

const sheet = (title: string, audience: WsAudience): WsSheet => wsSheet(audience, {
  title,
  level: "standard",
  blocks: [
    {
      id: "b2",
      kind: "activity",
      label: "C",
      title: "Paragraph 1",
      instructions: "Read it.",
      steps: [],
      steps_lead: "",
      vocabulary: [],
      supports: [],
      items: [{ id: "b2-1", no: 1, answer_format: "簡答題", prompt: "Why?", options: [], lines: 2 }],
    },
  ],
});

const chat = (overrides: Partial<PrepChatResult> = {}): PrepChatResult => ({
  answer: "第一段說明。\n\n第二段說明。",
  follow_ups: [],
  changes: [],
  not_applied: [],
  version_no: null,
  undoable: false,
  tool_calls: 0,
  ...overrides,
});

const sheetRoutes = (): Record<string, unknown> => ({
  "GET /api/worksheets/11/comments": [],
  "GET /api/worksheets/11/proposals": [],
  "GET /api/worksheets/12/comments": [],
  "GET /api/worksheets/12/proposals": [],
  "GET /api/worksheets/11": worksheet(11, "學習單一"),
  "GET /api/worksheets/11/sheet": (c: MockCall) =>
    sheet("學習單一", (new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
  "GET /api/worksheets/12": worksheet(12, "學習單二", 1),
  "GET /api/worksheets/12/sheet": (c: MockCall) =>
    sheet("學習單二", (new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
});

const box = () => screen.findByRole("textbox", { name: "給 Manna 的話" });

// ---------------------------------------------------------------- the bar

describe("the bottom bar sends chat turns", () => {
  it("has no mode toggle; free text posts kind chat and tells the habit finder", async () => {
    const done = session([sheetTurn(101, "學習單一")]);
    const api = mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: done, [`POST ${S7}/turns`]: done });
    const habit = vi.fn();
    window.addEventListener("manna:habit-words-sent", habit);
    const user = userEvent.setup();
    renderApp("/prep/7");
    const bar = await box();
    expect(bar).toHaveAttribute("placeholder", PLACEHOLDER);
    expect(screen.queryByRole("radio", { name: "問 Manna" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "改學習單" })).not.toBeInTheDocument();
    // The worksheet is beside the conversation: its name is not repeated in the bar.
    expect(screen.queryByText(/目前的學習單：/)).not.toBeInTheDocument();

    await user.type(bar, "把 C 區第 2 題改成比較表{Enter}");
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "把 C 區第 2 題改成比較表" });
    await waitFor(() => expect(habit).toHaveBeenCalledTimes(1));
    window.removeEventListener("manna:habit-words-sent", habit);
  });

  it("a conversation without a worksheet asks too, and shows no worksheet pane", async () => {
    const api = mockApi({
      ...baseRoutes(),
      [`GET ${S7}`]: session([turn("activity")]),
      [`POST ${S7}/turns`]: session([turn("activity")]),
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.type(await box(), "這課要上幾節？{Enter}");
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "這課要上幾節？" });
    expect(screen.queryByRole("complementary", { name: "目前的學習單" })).not.toBeInTheDocument();
    expect(screen.queryByText(/目前的學習單：/)).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------- the card

describe("a chat turn", () => {
  it("while it runs shows its steps, or a calm line when it has none yet", async () => {
    const progress: RunProgress = {
      steps: [
        { key: "read", label: "讀 C 區", status: "done" },
        { key: "edit", label: "修改 C 區", status: "running" },
      ],
      current: 1,
      status: "running",
    };
    const turns = [sheetTurn(101, "學習單一"), turn("chat", { status: "running", result: null, progress: null })];
    let reads = 0;
    mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: () => {
        reads += 1;
        return session([turns[0]!, { ...turns[1]!, progress: reads > 1 ? progress : null }]);
      },
    });
    renderApp("/prep/7");
    expect((await screen.findAllByText("Manna 正在處理…")).length).toBeGreaterThan(0);
    const panel = await screen.findByRole("region", { name: "進度" });
    expect(within(panel).getByText("讀 C 區")).toBeInTheDocument();
    expect(within(panel).getByText("修改 C 區").closest("li")).toHaveAttribute("aria-current", "step");
  });

  it("when done shows paragraphs, changes, not-applied lines, and follow-ups that send a chat turn", async () => {
    const t = turn("chat", {
      request: "改 C 區",
      result: chat({
        follow_ups: ["再加一題"],
        changes: [
          { target: "block", block_id: "b2", label: "C 區", summary: "第 2 題改成比較表" },
          { target: "vocabulary", block_id: null, label: "Key Vocabulary", summary: "加了 umbrella" },
        ],
        not_applied: [{ label: "B 區", reason: "題目數量不對" }],
        version_no: 4,
        undoable: true,
        tool_calls: 3,
      }),
    });
    const done = session([sheetTurn(101, "學習單一"), t]);
    const api = mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: done, [`POST ${S7}/turns`]: done });
    const user = userEvent.setup();
    renderApp("/prep/7");
    const result = within(await screen.findByRole("region", { name: /和 Manna 對話/ }));
    expect(result.getByText("第一段說明。")).toBeInTheDocument();
    expect(result.getByText("第二段說明。")).toBeInTheDocument();
    const changes = within(result.getByRole("region", { name: "這一輪改了" }));
    expect(changes.getByText("第 2 題改成比較表", { exact: false })).toBeInTheDocument();
    expect(changes.getByRole("button", { name: "C 區" })).toBeInTheDocument();
    expect(changes.getByText("Key Vocabulary")).toBeInTheDocument();
    expect(result.getByText("沒有改成：B 區（題目數量不對）")).toBeInTheDocument();

    await user.click(result.getByRole("button", { name: "再加一題" }));
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "再加一題" });
  });

  it("復原這一輪 asks in the page, posts the undo and reads the session again", async () => {
    const t = turn("chat", { result: chat({ changes: [{ target: "block", block_id: "b2", label: "C 區", summary: "改了" }], version_no: 4, undoable: true }) });
    let undone = false;
    const api = mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: () =>
        undone
          ? session([sheetTurn(101, "學習單一"), { ...t, result: chat({ version_no: 4, undoable: false, undone: true }) }])
          : session([sheetTurn(101, "學習單一"), t]),
      [`POST ${S7}/turns/${t.id}/undo`]: () => {
        undone = true;
        return t;
      },
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: "復原這一輪" }));
    expect(api.callsTo("POST", `${S7}/turns/${t.id}/undo`)).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "確定復原" }));
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns/${t.id}/undo`)).toHaveLength(1));
    // The session was read again; the turn no longer offers 復原.
    await waitFor(() => expect(screen.queryByRole("button", { name: "復原這一輪" })).not.toBeInTheDocument());
    expect(api.callsTo("GET", S7).length).toBeGreaterThan(1);
    expect(screen.getByText("這一輪的修改已經復原。")).toBeInTheDocument();
  });

  it("復原 confirm: focus goes to 不復原, back to the trigger on cancel, and stays inside once undone", async () => {
    const t = turn("chat", { result: chat({ version_no: 4, undoable: true }) });
    let undone = false;
    mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: () =>
        undone
          ? session([sheetTurn(101, "學習單一"), { ...t, result: chat({ version_no: 4, undoable: false, undone: true }) }])
          : session([sheetTurn(101, "學習單一"), t]),
      [`POST ${S7}/turns/${t.id}/undo`]: () => {
        undone = true;
        return t;
      },
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: "復原這一輪" }));
    expect(screen.getByRole("button", { name: "不復原" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "不復原" }));
    expect(screen.getByRole("button", { name: "復原這一輪" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "復原這一輪" }));
    await user.click(screen.getByRole("button", { name: "確定復原" }));
    await screen.findByText("這一輪的修改已經復原。");
    expect(document.body).not.toHaveFocus();
  });

  it("a turn changed again afterwards says why it cannot be undone and points to 版本紀錄", async () => {
    const t = turn("chat", { result: chat({ changes: [{ target: "block", block_id: "b2", label: "C 區", summary: "改了" }], version_no: 4, undoable: false, undo_blocked: true }) });
    mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: session([sheetTurn(101, "學習單一"), t]),
    });
    renderApp("/prep/7");
    await screen.findByText(/這一輪之後學習單又改過，所以不能整輪復原。/);
    expect(screen.queryByRole("button", { name: "復原這一輪" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "到版本紀錄看第 3 版" })).toBeInTheDocument();
  });

  it("deleting the session: 不刪 takes focus first and hands it back to 刪除", async () => {
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: /對話設定/ }));
    await user.click(await screen.findByRole("button", { name: "刪除這份備課" }));
    expect(screen.getByRole("button", { name: "不刪" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "不刪" }));
    expect(screen.getByRole("button", { name: "刪除這份備課" })).toHaveFocus();
  });

  it("shows the server's reason when 復原 is refused with 409", async () => {
    const t = turn("chat", { result: chat({ version_no: 4, undoable: true }) });
    mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: session([sheetTurn(101, "學習單一"), t]),
      [`POST ${S7}/turns/${t.id}/undo`]: () => respond(409, { error: { code: "conflict", message: "C 區在這一輪之後又改過了，不能復原。" } }),
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: "復原這一輪" }));
    await user.click(screen.getByRole("button", { name: "確定復原" }));
    expect(await screen.findByText("C 區在這一輪之後又改過了，不能復原。")).toBeInTheDocument();
  });

  it("failed: the failed card with 再試一次", async () => {
    const t = turn("chat", { request: "改 C 區", status: "failed", error: "這個功能需要 OpenAI 模型。" });
    const base = session([t]);
    const api = mockApi({ ...baseRoutes(), [`GET ${S7}`]: base, [`POST ${S7}/turns`]: base });
    const user = userEvent.setup();
    renderApp("/prep/7");
    expect(await screen.findByText("這個功能需要 OpenAI 模型。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "再試一次" }));
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "改 C 區" });
  });

  it("failed on the daily quota: the message shows with 再試一次", async () => {
    const msg = "今天的 AI 用量已達上限，請通知計畫主持人。";
    const t = turn("chat", { request: "改 C 區", status: "failed", error: msg });
    mockApi({ ...baseRoutes(), [`GET ${S7}`]: session([t]) });
    renderApp("/prep/7");
    expect(await screen.findByText(msg)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "再試一次" })).toBeInTheDocument();
  });

  it("shows the 409 when sending is refused because too much is queued", async () => {
    const msg = "你排隊中的工作太多了，等前面的完成再送。";
    const base = session([turn("chat", { request: "舊的", result: chat({ version_no: 4 }) })]);
    mockApi({
      ...baseRoutes(),
      [`GET ${S7}`]: base,
      [`POST ${S7}/turns`]: () => respond(409, { error: { code: "conflict", message: msg } }),
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.type(await screen.findByPlaceholderText(PLACEHOLDER), "再改一次");
    await user.click(screen.getByRole("button", { name: "送出" }));
    expect(await screen.findByText(msg)).toBeInTheDocument();
  });

  it("old ask and revise turns still render as before", async () => {
    mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: session([
        sheetTurn(101, "學習單一"),
        turn("ask", { request: "怎麼開場？", result: { answer: "先問經驗。", follow_ups: ["給我開場白"] } }),
        turn("revise", { request: "B 區簡單點", result: { reply: "已改簡單。", changed_block_ids: ["b2"], version_no: 4 } }),
      ]),
    });
    renderApp("/prep/7");
    expect(await screen.findByText("先問經驗。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "給我開場白" })).toBeInTheDocument();
    expect(screen.getByText("已改簡單。")).toBeInTheDocument();
    expect(screen.getByText(/已修改：/)).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------- side by side

describe("the conversation and the worksheet side by side", () => {
  it("shows the worksheet in a pane of its own and a compact card in the conversation", async () => {
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
    renderApp("/prep/7");
    const pane = within(await screen.findByRole("complementary", { name: "目前的學習單" }));
    expect(await pane.findByRole("article", { name: /學生版/ })).toBeInTheDocument();
    const chatPane = within(screen.getByRole("region", { name: "對話" }));
    // The turn's card is a line, not the preview.
    expect(chatPane.getByText("學習單一")).toBeInTheDocument();
    expect(chatPane.getByText("已顯示在左邊")).toBeInTheDocument();
    expect(chatPane.queryByRole("article")).not.toBeInTheDocument();
    expect(screen.queryByRole("tablist", { name: "對話或學習單" })).not.toBeInTheDocument();
  });

  it("with several worksheets a selector switches the target, and the bar says which one", async () => {
    const api = mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: session([sheetTurn(101, "學習單一"), sheetTurn(102, "學習單二", 1)]),
      [`POST ${S7}/turns`]: session([sheetTurn(101, "學習單一"), sheetTurn(102, "學習單二", 1)]),
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    const pick = await screen.findByRole("combobox", { name: "學習單" });
    expect(pick).toHaveValue("102");
    await user.selectOptions(pick, screen.getByRole("option", { name: /學習單一/ }));
    expect(pick).toHaveValue("101");
    expect(screen.queryByText(/目前的學習單：/)).not.toBeInTheDocument();
    await waitFor(() => expect(api.callsTo("GET", "/api/worksheets/11").length).toBeGreaterThan(0));
    await user.type(await box(), "改簡單{Enter}");
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "chat", request: "改簡單", worksheet_id: 11 });
    // The compact card of the other worksheet puts it in the pane.
    await user.click(screen.getAllByRole("button", { name: "在左邊看" })[0]!);
    expect(pick).toHaveValue("102");
  });

  it("after a chat turn that changed the worksheet the pane reads the new version", async () => {
    const before = [sheetTurn(101, "學習單一"), turn("chat", { status: "running" })];
    const after = [
      sheetTurn(101, "學習單一"),
      { ...before[1]!, status: "done" as const, result: chat({ changes: [{ target: "block", block_id: "b2", label: "C 區", summary: "改了" }], version_no: 4, undoable: true }) },
    ];
    let reads = 0;
    const api = mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: () => (++reads < 3 ? session(before) : session(after)),
    });
    renderApp("/prep/7");
    await screen.findByRole("article", { name: /學生版/ });
    const reads0 = api.callsTo("GET", "/api/worksheets/11").length;
    expect(await screen.findByRole("button", { name: "復原這一輪" })).toBeInTheDocument();
    await waitFor(() => expect(api.callsTo("GET", "/api/worksheets/11").length).toBeGreaterThan(reads0));
  });

  it("on a narrow screen the two are tabs, and a change offers 學習單已更新，去看", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: true,
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    const t = turn("chat", { result: chat({ changes: [{ target: "block", block_id: "b2", label: "C 區", summary: "改了" }], version_no: 4, undoable: true }) });
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一"), t]) });
    const user = userEvent.setup();
    renderApp("/prep/7");
    const tabs = within(await screen.findByRole("tablist", { name: "對話或學習單" }));
    expect(tabs.getByRole("tab", { name: "對話" })).toHaveAttribute("aria-selected", "true");
    // With the tabs the worksheet is not in view, so the bar names it.
    expect(screen.getByText("目前的學習單：學習單一")).toBeInTheDocument();
    expect(screen.queryByRole("complementary", { name: "目前的學習單" })).not.toBeInTheDocument();
    expect(screen.queryByRole("tabpanel", { name: "學習單" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "學習單已更新，去看" }));
    expect(tabs.getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByRole("tabpanel", { name: "學習單" })).toBeInTheDocument();
    expect(screen.queryByRole("tabpanel", { name: "對話" })).not.toBeInTheDocument();
  });

  it("「產生了第 N 版」 opens 版本紀錄 at that version; restoring there reads the session again", async () => {
    const t = turn("chat", { result: chat({ changes: [{ target: "block", block_id: "b2", label: "C 區", summary: "改了" }], version_no: 3, undoable: true }) });
    const row = (no: number, cause: string) => ({ version_no: no, cause, source: { cause }, created_at: `2026-11-25T0${no}:00:00Z`, snapshot: null });
    const api = mockApi({
      ...baseRoutes(),
      ...sheetRoutes(),
      [`GET ${S7}`]: session([sheetTurn(101, "學習單一"), t]),
      "GET /api/worksheets/11/versions": [row(4, "edit"), row(3, "prep_turn"), row(2, "edit"), row(1, "generate")],
      "GET /api/worksheets/11/versions/3/sheet": sheet("第3版", "student"),
      "GET /api/worksheets/11/versions/2/sheet": sheet("第2版", "student"),
      "POST /api/worksheets/11/versions/3/restore": { version_no: 5, from_version_no: 3, worksheet: worksheet(11, "學習單一", 5) },
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: "產生了第 3 版" }));
    const dialog = await screen.findByRole("dialog", { name: "版本紀錄" });
    // Opens on version 3, not on the one before the current.
    await waitFor(() => expect(api.callsTo("GET", "/api/worksheets/11/versions/3/sheet")).toHaveLength(1));
    expect(api.callsTo("GET", "/api/worksheets/11/versions/2/sheet")).toHaveLength(0);
    expect(within(dialog).getByRole("button", { name: /第 3 版/ })).toHaveAttribute("aria-current", "true");
    const before = api.callsTo("GET", S7).length;
    await user.click(await within(dialog).findByRole("button", { name: "還原成這一版" }));
    await user.click(within(dialog).getByRole("button", { name: "還原" }));
    await waitFor(() => expect(api.callsTo("POST", "/api/worksheets/11/versions/3/restore")).toHaveLength(1));
    expect(api.lastBody("POST", "/api/worksheets/11/versions/3/restore")).toEqual({ base_version_no: 4 });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "版本紀錄" })).not.toBeInTheDocument());
    await waitFor(() => expect(api.callsTo("GET", S7).length).toBeGreaterThan(before));
  });
});

// ---------------------------------------------------------------- the draggable divider

describe("the divider between the worksheet and the conversation", () => {
  const KEY = "manna.prepSplitSheetShare";
  // 1200px container, 16px rem: the worksheet (left) may take 42.67% (32rem) to 70.67% (100% - 22rem).
  const page = (el: HTMLElement) => el.closest<HTMLElement>(".prep-session")!;
  const share = (el: HTMLElement) => /minmax\(0(?:px)?, ([\d.]+)%\)/.exec(page(el).style.gridTemplateColumns)?.[1] ?? "";
  let narrowWidth = 1200;

  beforeEach(() => {
    narrowWidth = 1200;
    window.localStorage.removeItem(KEY);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (this.classList.contains("prep-split-divider")) {
        // centred on 60% of 1200px = 720px, 12px wide
        return { x: 714, y: 0, left: 714, top: 0, right: 726, bottom: 0, width: 12, height: 0, toJSON: () => ({}) } as DOMRect;
      }
      const w = this.classList.contains("prep-session") ? narrowWidth : 0;
      return { x: 0, y: 0, left: 0, top: 0, right: w, bottom: 0, width: w, height: 0, toJSON: () => ({}) } as DOMRect;
    });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    window.localStorage.removeItem(KEY);
  });

  const open = async () => {
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
    renderApp("/prep/7");
    const sep = await screen.findByRole("separator", { name: "調整對話與學習單的寬度" });
    await waitFor(() => expect(sep).toHaveAttribute("aria-valuemin", "43")); // measured
    return sep;
  };

  it("is a focusable vertical separator that starts at 60% and moves with the arrow keys", async () => {
    const user = userEvent.setup();
    const sep = await open();
    expect(sep).toHaveAttribute("aria-orientation", "vertical");
    expect(sep).toHaveAttribute("aria-controls", expect.stringMatching(/-pane-sheet$/));
    expect(sep).toHaveAttribute("aria-valuenow", "60");
    expect(share(sep)).toBe("60");
    sep.focus();
    await user.keyboard("{ArrowRight}");
    expect(sep).toHaveAttribute("aria-valuenow", "62");
    expect(share(sep)).toBe("62");
    await user.keyboard("{ArrowLeft}{ArrowLeft}");
    expect(sep).toHaveAttribute("aria-valuenow", "58");
    await user.keyboard("{Shift>}{ArrowRight}{/Shift}");
    expect(sep).toHaveAttribute("aria-valuenow", "68");
    expect(window.localStorage.getItem(KEY)).toBe("68");
  });

  it("never goes past the minimum widths of the two panes", async () => {
    const user = userEvent.setup();
    const sep = await open();
    expect(sep).toHaveAttribute("aria-valuemin", "43");
    expect(sep).toHaveAttribute("aria-valuemax", "70");
    sep.focus();
    await user.keyboard("{End}");
    expect(Number(share(sep))).toBeCloseTo(70.67, 1);
    await user.keyboard("{Shift>}{ArrowRight}{/Shift}");
    expect(Number(share(sep))).toBeCloseTo(70.67, 1);
    await user.keyboard("{Home}");
    expect(Number(share(sep))).toBeCloseTo(42.67, 1);
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(Number(share(sep))).toBeCloseTo(42.67, 1);
  });

  it("describes the split for screen readers and hints at the reset", async () => {
    const sep = await open();
    expect(sep).toHaveAttribute("aria-valuetext", "學習單 60%，對話 40%");
    expect(sep).toHaveAttribute("title", "拖曳調整寬度；按兩下或 Enter 還原");
    expect(sep).not.toHaveAttribute("aria-disabled");
    expect(sep).not.toHaveAttribute("data-edge");
  });

  describe("dragging with the pointer", () => {
    let frames: FrameRequestCallback[];
    const flush = () => {
      const f = frames;
      frames = [];
      f.forEach((cb) => cb(0));
    };
    beforeEach(() => {
      frames = [];
      vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
      vi.stubGlobal("cancelAnimationFrame", () => {
        frames = [];
      });
    });
    afterEach(() => vi.unstubAllGlobals());

    it("writes the container directly per frame and commits once on release", async () => {
      const sep = await open();
      const ptr = (type: string, clientX: number) => fireEvent(sep, new MouseEvent(type, { bubbles: true, cancelable: true, clientX, button: 0 }));
      const setItem = vi.spyOn(Storage.prototype, "setItem");
      // grab 10px right of the handle centre (720 + 10)
      expect(fireEvent(sep, new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 730, button: 0 }))).toBe(false); // preventDefault
      await waitFor(() => expect(page(sep)).toHaveClass("is-resizing"));
      ptr("pointermove", 730); // no movement: the divider must not jump (centre stays at 720 = 60%)
      flush();
      expect(Number(share(sep))).toBeCloseTo(60, 5);
      ptr("pointermove", 830);
      ptr("pointermove", 930); // two moves, one frame
      expect(frames).toHaveLength(1);
      expect(share(sep)).toBe("60"); // nothing written until the frame runs
      flush();
      // 930 - 10 (grab offset) = 920 → 76.67%, clamped to 70.67%
      expect(Number(share(sep))).toBeCloseTo(70.67, 1);
      expect(sep).toHaveAttribute("aria-valuenow", "60"); // React state untouched mid-drag
      expect(setItem).not.toHaveBeenCalled();
      ptr("pointermove", 630); // 620 → 51.67%
      flush();
      expect(Number(share(sep))).toBeCloseTo(51.67, 1);
      ptr("pointerup", 630);
      expect(sep).toHaveAttribute("aria-valuenow", "52");
      expect(Number(window.localStorage.getItem(KEY))).toBeCloseTo(51.67, 1);
      expect(setItem.mock.calls.filter(([k]) => k === KEY)).toHaveLength(1);
      expect(page(sep)).not.toHaveClass("is-resizing");
      expect(Number(share(sep))).toBeCloseTo(51.67, 1);
    });

    it("keeps the worksheet at its minimum when dragged far left, and flags the edge", async () => {
      const sep = await open();
      fireEvent(sep, new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 726, button: 0 }));
      fireEvent(sep, new MouseEvent("pointermove", { bubbles: true, clientX: -50 }));
      fireEvent(sep, new MouseEvent("pointerup", { bubbles: true, clientX: -50 }));
      expect(Number(share(sep))).toBeCloseTo(42.67, 1);
      await waitFor(() => expect(sep).toHaveAttribute("data-edge", "min"));
    });

    it("does not store anything for a press without movement", async () => {
      const sep = await open();
      fireEvent(sep, new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 726, button: 0 }));
      fireEvent(sep, new MouseEvent("pointerup", { bubbles: true, clientX: 726 }));
      expect(window.localStorage.getItem(KEY)).toBeNull();
      expect(sep).toHaveAttribute("aria-valuenow", "60");
    });
  });

  it("is not a draggable divider when the container is too narrow for both panes", async () => {
    narrowWidth = 800; // 32rem + 22rem = 864px > 800px
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
    renderApp("/prep/7");
    const sep = await screen.findByRole("separator", { name: "調整對話與學習單的寬度" });
    await waitFor(() => expect(sep).toHaveAttribute("aria-disabled", "true"));
    expect(sep).toHaveAttribute("tabindex", "-1");
    fireEvent(sep, new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 480, button: 0 }));
    expect(page(sep)).not.toHaveClass("is-resizing");
    sep.focus();
    await userEvent.setup().keyboard("{ArrowRight}");
    expect(sep).toHaveAttribute("aria-valuenow", "60");
  });

  it("goes back to 60% on Enter and on a double click", async () => {
    const user = userEvent.setup();
    const sep = await open();
    sep.focus();
    await user.keyboard("{ArrowRight}{ArrowRight}{Enter}");
    expect(sep).toHaveAttribute("aria-valuenow", "60");
    await user.keyboard("{End}");
    expect(sep).toHaveAttribute("aria-valuenow", "71");
    await user.dblClick(sep);
    expect(sep).toHaveAttribute("aria-valuenow", "60");
    expect(window.localStorage.getItem(KEY)).toBe("60");
  });

  it("reads the remembered share back, clamped to what fits", async () => {
    window.localStorage.setItem(KEY, "55");
    expect(await open()).toHaveAttribute("aria-valuenow", "55");
  });

  it("clamps a remembered share that is too big or too small", async () => {
    window.localStorage.setItem(KEY, "90");
    const sep = await open();
    expect(sep).toHaveAttribute("aria-valuenow", "71");
  });

  it("clamps a remembered share that is too small", async () => {
    window.localStorage.setItem(KEY, "10");
    expect(await open()).toHaveAttribute("aria-valuenow", "43");
  });

  it("puts the worksheet before the divider and the conversation after it", async () => {
    const sep = await open();
    const sheetPane = screen.getByRole("complementary", { name: "目前的學習單" });
    const chatPane = screen.getByRole("region", { name: "對話" });
    expect(sheetPane.compareDocumentPosition(sep) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(sep.compareDocumentPosition(chatPane) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("ignores a remembered value that is not a number", async () => {
    window.localStorage.setItem(KEY, "abc");
    expect(await open()).toHaveAttribute("aria-valuenow", "60");
  });

  it("works when storage throws", async () => {
    const getItem = Storage.prototype.getItem;
    const setItem = Storage.prototype.setItem;
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(function (this: Storage, k: string) {
      if (k === KEY) throw new Error("blocked");
      return getItem.call(this, k);
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(function (this: Storage, k: string, v: string) {
      if (k === KEY) throw new Error("blocked");
      setItem.call(this, k, v);
    });
    const user = userEvent.setup();
    const sep = await open();
    expect(sep).toHaveAttribute("aria-valuenow", "60");
    sep.focus();
    await user.keyboard("{ArrowRight}");
    expect(sep).toHaveAttribute("aria-valuenow", "62");
  });

  it("is not there in the narrow (tabs) layout", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: true,
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
    renderApp("/prep/7");
    await screen.findByRole("tablist", { name: "對話或學習單" });
    expect(screen.queryByRole("separator")).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------- folding the conversation

describe("folding the conversation and its header settings (wide layout)", () => {
  const SPLIT = "manna.prepSplitSheetShare";
  const FOLD = "manna.prepChatCollapsed";
  const HEAD = "manna.prepHeadOpen";
  const page = () => document.querySelector<HTMLElement>(".prep-session")!;
  const wide = () => mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: session([sheetTurn(101, "學習單一")]) });
  const narrow = () =>
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: true,
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));

  it("收起對話 folds to a strip, moves focus to 展開對話 and back, and is remembered", async () => {
    const user = userEvent.setup();
    wide();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: "收起對話" }));
    const open = screen.getByRole("button", { name: "展開對話" });
    expect(open).toHaveFocus();
    expect(screen.queryByRole("region", { name: "對話" })).not.toBeInTheDocument(); // the pane is hidden
    expect(page().style.gridTemplateColumns).toBe("minmax(0px, 1fr) 0px 2.75rem");
    expect(window.localStorage.getItem(FOLD)).toBe("1");
    await user.click(open);
    expect(screen.getByRole("button", { name: "收起對話" })).toHaveFocus();
    expect(window.localStorage.getItem(FOLD)).toBe("0");
  });

  it("starts folded when it was left folded, with no divider; expanding restores the share", async () => {
    window.localStorage.setItem(FOLD, "1");
    window.localStorage.setItem(SPLIT, "55");
    const user = userEvent.setup();
    wide();
    renderApp("/prep/7");
    await screen.findByRole("button", { name: "展開對話" });
    expect(screen.queryByRole("separator")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "展開對話" }));
    expect(await screen.findByRole("separator", { name: "調整對話與學習單的寬度" })).toBeInTheDocument();
    expect(page().style.gridTemplateColumns).toContain("minmax(0px, 55%)");
    expect(window.localStorage.getItem(SPLIT)).toBe("55");
  });

  it("marks the strip 有新回覆 when a turn finishes while folded, and clears it on expanding", async () => {
    window.localStorage.setItem(FOLD, "1");
    const running = session([sheetTurn(101, "學習單一"), turn("chat", { status: "running", finished_at: null })]);
    const done = session([sheetTurn(101, "學習單一"), turn("chat", { result: chat({}) })]);
    let reads = 0;
    mockApi({ ...baseRoutes(), ...sheetRoutes(), [`GET ${S7}`]: () => (++reads < 3 ? running : done) });
    const user = userEvent.setup();
    renderApp("/prep/7");
    const open = await screen.findByRole("button", { name: "展開對話" });
    expect(open).not.toHaveAccessibleName(/有新回覆/);
    await waitFor(() => expect(screen.getByRole("button", { name: "展開對話有新回覆" })).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /展開對話/ }));
    expect(screen.queryByRole("status", { name: "有新回覆" })).not.toBeInTheDocument();
  });

  it("keeps the header settings in a 對話設定 disclosure that starts folded and is remembered", async () => {
    const user = userEvent.setup();
    wide();
    renderApp("/prep/7");
    const toggle = await screen.findByRole("button", { name: /對話設定/ });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(toggle).toHaveTextContent("教材：The Umbrella Stand");
    expect(screen.queryByRole("button", { name: "刪除這份備課" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "改名" })).toBeInTheDocument();
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(window.localStorage.getItem(HEAD)).toBe("1");
    const group = screen.getByRole("group", { name: "備課情境" });
    expect(within(group).getByRole("button", { name: "The Umbrella Stand" })).toBeInTheDocument();
    await user.click(within(group).getByRole("button", { name: "刪除這份備課" }));
    expect(screen.getByRole("button", { name: "不刪" })).toHaveFocus();
  });

  it("opens the disclosure straight away when it was left open", async () => {
    window.localStorage.setItem(HEAD, "1");
    wide();
    renderApp("/prep/7");
    expect(await screen.findByRole("button", { name: "刪除這份備課" })).toBeInTheDocument();
  });

  it("has neither the fold control nor the disclosure in the narrow tab layout", async () => {
    window.localStorage.setItem(FOLD, "1");
    narrow();
    wide();
    renderApp("/prep/7");
    await screen.findByRole("tablist", { name: "對話或學習單" });
    expect(screen.queryByRole("button", { name: "收起對話" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "展開對話" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /對話設定/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "刪除這份備課" })).toBeInTheDocument();
    expect(page().style.gridTemplateColumns).toBe("");
  });
});
