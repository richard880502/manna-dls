// 初稿檢核留在學習單旁邊 (#234, #238), 看原檔 (#236), 還沒處理的項目 (#241).
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { DraftDecision, DraftReview, MaterialDetail, WsBlock } from "../api/types";
import { api } from "../api/client";
import { draftCheckSideConfig } from "../components/draftReview/DraftCheckSide";
import { OriginalFile } from "../components/draftReview/OriginalFile";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { worksheetContent, worksheetState, wsBlock } from "../test/fixtures/worksheet";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { baseRoutes, renderApp, signIn, type MockCall } from "../test/mockApi";

const REVIEW = "/api/draft-reviews/7";
const WS = "/api/worksheets/5";

beforeEach(() => {
  signIn();
  autosaveConfig.delayMs = 20;
  worksheetConfig.pollMs = 20;
  draftCheckSideConfig.pollMs = 20;
  Element.prototype.scrollIntoView = vi.fn();
});

function review(overrides: Partial<DraftReview> = {}): DraftReview {
  return {
    id: 7, title: "Umbrella worksheet", passage_title: "Umbrella story", unit_id: null,
    source_material_id: null, version_no: 1, worksheet_id: 5,
    versions: [{ version_no: 1, created_at: "2026-11-28T08:00:00Z" }],
    blocks: [{ text: "Warm up", page: null }, { text: "Read and answer", page: null }],
    checks: [{ id: 21, version_no: 1, status: "done", created_at: "2026-11-28T08:00:00Z" }],
    check: {
      id: 21, version_no: 1, status: "done", core_used: false, error: null,
      items: [
        { id: "1-2", rating: "partial", gap: "語言目標", evidence: [{ block: "A", line: 1, page: null, quote: "Warm up" }],
          fix_at: { block: "B", place: "in" } },
        { id: "4", rating: "not_seen", gap: "輔助教材", evidence: [], fix_at: { block: "C", place: "in" } },
        { id: "5", rating: "met", gap: "", evidence: [], fix_at: null },
      ],
    },
    decisions: [],
    items: [
      { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
      { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
      { id: "5", name: "依程度調整", question: "是否提供支持？", scope: "page", note: "" },
    ],
    ...overrides,
  };
}

/** A block that prints (so the worksheet letters it A, B, … in order). */
function printed(id: string, overrides: Partial<WsBlock> = {}) {
  return wsBlock(id, { kind: "activity", title: `Block ${id}`, instructions: "Do the task.", origin: "teacher", ...overrides });
}

function sheet(blocks: WsBlock[] = [printed("b1"), printed("b2")]) {
  return worksheetState({
    generated: true,
    content: worksheetContent(blocks),
    draft_review: { review_id: 7, version_no: 1, title: "Umbrella worksheet" },
  });
}

function routes(state = sheet(), detail: DraftReview = review(), extra: Record<string, unknown> = {}) {
  return {
    ...baseRoutes(),
    "GET /api/worksheets": [],
    [`GET ${WS}`]: state,
    [`GET ${REVIEW}`]: detail,
    ...extra,
  };
}

async function openCheck(user = userEvent.setup()) {
  await user.click(await screen.findByRole("tab", { name: "SIOP 檢核" }));
  return user;
}

it("keeps the SIOP check beside the worksheet and jumps to the block it names", async () => {
  const decisions: DraftDecision[] = [];
  const api = mockApi(routes(sheet(), review(), {
    [`PUT ${REVIEW}/checks/21/decisions/1-2`]: (call: MockCall) => {
      const decision = { item_id: "1-2", ...call.body as Omit<DraftDecision, "item_id"> };
      decisions.push(decision);
      return decision;
    },
  }));
  renderApp("/worksheets/5");
  const user = await openCheck();
  expect(screen.getByRole("tab", { name: "SIOP 檢核" })).toHaveAttribute("aria-selected", "true");
  expect(await screen.findByRole("link", { name: "回到初稿檢核" })).toHaveAttribute("href", "/draft-reviews/7");
  expect(screen.getByRole("link", { name: "回 SIOP 檢核" })).toHaveAttribute("href", "/draft-reviews/7");
  expect(api.calls.some((call) => call.method === "GET" && call.url.startsWith(REVIEW))).toBe(true);
  expect(await screen.findByText("還有 2 項部分符合或未見的項目還沒處理")).toBeInTheDocument();

  // B ↔ b2: the block is lit; C ↔ b3 is not in the worksheet, so it is only named, and says so.
  await user.click(await screen.findByRole("button", { name: "建議改在區塊 B" }));
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed"));
  expect(document.getElementById("sheet-block-b1")).not.toHaveClass("is-changed");
  expect(screen.queryByRole("button", { name: /建議改在區塊 C/ })).not.toBeInTheDocument();
  expect(screen.getByText("建議改在區塊 C（學習單裡已經沒有這一區）")).toBeInTheDocument();
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveFocus());
  await openCheck(user);

  // Recording a decision works here, and the count follows.
  const group = within(screen.getByRole("group", { name: "處理 內容目標與語言目標" }));
  await user.click(group.getByRole("button", { name: "不適用" }));
  await waitFor(() => expect(decisions).toEqual([{ item_id: "1-2", choice: "not_applicable", reason: "" }]));
  expect(await screen.findByText("還有 1 項部分符合或未見的項目還沒處理")).toBeInTheDocument();

  // 只看還沒處理的 hides the handled and the met items.
  await user.click(screen.getByRole("checkbox", { name: "只看還沒處理的" }));
  expect(screen.queryByRole("heading", { name: /內容目標與語言目標/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: /依程度調整/ })).not.toBeInTheDocument();
  expect(screen.getByRole("heading", { name: /補充教材/ })).toBeInTheDocument();

});

it("names a place as the worksheet letters it now when the teacher has added or switched off blocks", async () => {
  // A new block before b2: the draft's B (b2) now prints as C; A (b1) is still A.
  mockApi(routes(sheet([printed("b1"), printed("n1", { title: "Teacher's block" }), printed("b2")])));
  const { unmount } = renderApp("/worksheets/5");
  const user = await openCheck();
  await user.click(await screen.findByRole("button", { name: "建議改在區塊 B（學習單 C 區）" }));
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed"));
  await openCheck(user);
  expect(screen.getByRole("button", { name: "區塊 A · 第 1 行" })).toBeInTheDocument();
  expect(screen.getByText("建議改在區塊 C（學習單裡已經沒有這一區）")).toBeInTheDocument();
  unmount();

  // b1 switched off: not drawn, so its place is named, not linked; b2 now prints as A.
  mockApi(routes(sheet([printed("b1", { enabled: false }), printed("b2")])));
  renderApp("/worksheets/5");
  await openCheck();
  expect(await screen.findByText("區塊 A（學習單「Block b1」，已關掉） · 第 1 行")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /區塊 A（/ })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "建議改在區塊 B（學習單 A 區）" })).toBeInTheDocument();
});

it("keeps the earlier results beside the worksheet when a newer check failed", async () => {
  const failed = review({
    checks: [
      { id: 22, version_no: 1, status: "failed", created_at: "2026-11-29T08:00:00Z" },
      { id: 21, version_no: 1, status: "done", created_at: "2026-11-28T08:00:00Z" },
    ],
    check: { id: 22, version_no: 1, status: "failed", core_used: false, error: "AI 服務暫時無法使用", items: [] },
  });
  const done = review({ checks: failed.checks });
  const calls = mockApi(routes(sheet(), failed, {
    [`GET ${REVIEW}`]: (call: MockCall) => call.url.includes("check_id=21") ? done : failed,
  })).calls;
  renderApp("/worksheets/5");
  await openCheck();
  const note = (await screen.findByText(/較新的一次檢核沒有完成，這裡先顯示上一次完成的結果。/)).closest("p")!;
  expect(within(note).getByRole("link", { name: "回到初稿檢核" })).toHaveAttribute("href", "/draft-reviews/7");
  expect(calls.some((call) => call.url.includes("version_no=1") && call.url.includes("check_id=21"))).toBe(true);
  // The earlier results are all there; they are read-only, as on the review page.
  expect(screen.getByRole("heading", { name: /內容目標與語言目標/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "建議改在區塊 B" })).toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "處理 內容目標與語言目標" })).not.toBeInTheDocument();
  expect(screen.queryByText("AI 服務暫時無法使用")).not.toBeInTheDocument();
});

it("keeps the earlier results while a newer check runs, then shows the new one", async () => {
  const checks = (status: "running" | "done") => [
    { id: 22, version_no: 1, status, created_at: "2026-11-29T08:00:00Z" },
    { id: 21, version_no: 1, status: "done" as const, created_at: "2026-11-28T08:00:00Z" },
  ];
  let newest = review({
    checks: checks("running"),
    check: { id: 22, version_no: 1, status: "running", core_used: false, error: null, items: [] },
  });
  const earlier = review({ checks: checks("running") });
  mockApi(routes(sheet(), newest, {
    [`GET ${REVIEW}`]: (call: MockCall) => call.url.includes("check_id=21") ? earlier : newest,
  }));
  renderApp("/worksheets/5");
  await openCheck();
  expect(await screen.findByText(/較新的一次檢核還在進行，這裡先顯示上一次完成的結果。/)).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: /補充教材/ })).toBeInTheDocument();
  expect(screen.queryByText("Manna 正在檢核初稿…")).not.toBeInTheDocument();

  // The new check finishes: the panel follows it and takes decisions again.
  const finished = review().check!;
  newest = review({
    checks: checks("done"),
    check: { ...finished, id: 22, items: finished.items.filter((item) => item.id !== "4") },
  });
  await waitFor(() => expect(screen.queryByText(/較新的一次檢核還在進行/)).not.toBeInTheDocument());
  expect(screen.getByRole("group", { name: "處理 內容目標與語言目標" })).toBeInTheDocument();
  expect(screen.getByText("還有 1 項部分符合或未見的項目還沒處理")).toBeInTheDocument();
});

it("does not link to worksheet blocks when the draft was edited after it was converted", async () => {
  mockApi(routes(sheet(), review({
    version_no: 2,
    versions: [{ version_no: 2, created_at: "2026-11-29T08:00:00Z" }, { version_no: 1, created_at: "2026-11-28T08:00:00Z" }],
  })));
  renderApp("/worksheets/5");
  await openCheck();
  expect(await screen.findByText(/初稿後來又改到第 2 版/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "建議改在區塊 B" })).not.toBeInTheDocument();
  expect(screen.getByText("建議改在區塊 B")).toBeInTheDocument();
});

it("says when every open item is handled", async () => {
  mockApi(routes(sheet(), review({
    decisions: [{ item_id: "1-2", choice: "revise", reason: "" }, { item_id: "4", choice: "not_applicable", reason: "" }],
  })));
  renderApp("/worksheets/5");
  await openCheck();
  expect(await screen.findByText("部分符合或未見的項目都處理過了，改完可以按「重新檢核」。")).toBeInTheDocument();
});

it("shows no tabs on a worksheet that did not come from a draft", async () => {
  mockApi(routes(worksheetState({ generated: true, content: worksheetContent([wsBlock("b1")]) })));
  renderApp("/worksheets/5");
  await screen.findByRole("heading", { name: "The Umbrella Stand", level: 1 });
  expect(screen.queryByRole("tab", { name: "SIOP 檢核" })).not.toBeInTheDocument();
});

it("lists which drafts became a worksheet", async () => {
  mockApi({
    ...baseRoutes(),
    "GET /api/draft-reviews": [
      { id: 7, title: "Converted draft", created_at: "2026-11-28T08:00:00Z", worksheet_id: 5 },
      { id: 8, title: "Plain draft", created_at: "2026-11-27T08:00:00Z", worksheet_id: null },
    ],
    "GET /api/units": [],
  });
  renderApp("/draft-reviews");
  const converted = (await screen.findByRole("link", { name: "Converted draft" })).closest("li")!;
  expect(within(converted).getByRole("link", { name: "開啟學習單" })).toHaveAttribute("href", "/worksheets/5");
  const plain = screen.getByRole("link", { name: "Plain draft" }).closest("li")!;
  expect(within(plain).queryByText(/已轉入學習單/)).not.toBeInTheDocument();
});

function material(overrides: Partial<MaterialDetail>): MaterialDetail {
  return {
    id: 3, title: "Draft", filename: "draft.pdf", content_type: "application/pdf", has_file: true, page_count: 2,
    ...overrides,
  } as MaterialDetail;
}

it("shows the pages of an uploaded PDF as pictures", async () => {
  vi.spyOn(api, "getLibraryMaterial").mockResolvedValue(material({}));
  const page = vi.spyOn(api, "materialPage").mockResolvedValue(new Blob(["x"], { type: "image/jpeg" }));
  URL.createObjectURL = vi.fn(() => "blob:page");
  URL.revokeObjectURL = vi.fn();
  render(<OriginalFile materialId={3} />);
  expect(await screen.findByRole("img", { name: "原檔第 1 頁" })).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "原檔第 2 頁" })).toBeInTheDocument();
  expect(page).toHaveBeenCalledWith(3, 1, expect.any(AbortSignal));
  expect(page).toHaveBeenCalledWith(3, 2, expect.any(AbortSignal));
  expect(screen.getByText(/只能看、不能改/)).toBeInTheDocument();
});

it("stops the page requests still waiting when the original is closed", async () => {
  vi.spyOn(api, "getLibraryMaterial").mockResolvedValue(material({}));
  const signals: AbortSignal[] = [];
  vi.spyOn(api, "materialPage").mockImplementation((_id, _page, signal) => {
    if (signal) signals.push(signal);
    return new Promise<Blob>(() => undefined);
  });
  const { unmount } = render(<OriginalFile materialId={3} />);
  await waitFor(() => expect(signals).toHaveLength(2));
  expect(signals.some((signal) => signal.aborted)).toBe(false);
  unmount();
  expect(signals.every((signal) => signal.aborted)).toBe(true);
});

it("keeps the text view for a Word file and says its layout cannot be shown", async () => {
  const page = vi.spyOn(api, "materialPage");
  const word = material({ filename: "draft.docx", content_type: "application/msword", paragraphs: [], text_status: "ready" } as Partial<MaterialDetail>);
  mockApi({ ...baseRoutes(), "GET /api/materials/3": word, "GET /api/materials/3/annotations": [] });
  render(<OriginalFile materialId={3} />);
  expect(await screen.findByText(/Word 檔的原本版面沒辦法在這裡顯示/)).toBeInTheDocument();
  expect(page).not.toHaveBeenCalled();
});

const chatOf = (overrides: { busy?: boolean; highlight?: ReadonlySet<string> } = {}) => ({
  busy: false, highlight: new Set<string>(), interactionId: null, onLabels: () => undefined,
  blockTarget: { blockId: null, onTarget: () => undefined },
  ...overrides,
});

async function renderPrepPane(chat = chatOf()) {
  const { PrepSheetPane } = await import("../components/prep/PrepSheetPane");
  const { MemoryRouter } = await import("react-router");
  const pane = (value: ReturnType<typeof chatOf>) => (
    <MemoryRouter>
      <PrepSheetPane worksheetId={5} chat={value} versionKey="1" flushRef={{ current: null }} />
    </MemoryRouter>
  );
  const view = render(pane(chat));
  return { rerender: (value: ReturnType<typeof chatOf>) => view.rerender(pane(value)) };
}

it("offers the check beside the conversation as a tab of the worksheet column", async () => {
  mockApi(routes());
  await renderPrepPane();
  const user = userEvent.setup();
  const tab = await screen.findByRole("tab", { name: "SIOP 檢核" });
  expect(screen.getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true");
  // The check's panel is not in the page until it is first opened: the tab points at nothing yet.
  expect(tab).not.toHaveAttribute("aria-controls");
  await user.click(tab);
  expect(document.getElementById(tab.getAttribute("aria-controls") ?? "")).toHaveAttribute("role", "tabpanel");
  await user.click(await screen.findByRole("button", { name: "建議改在區塊 B" }));
  // Following the place goes back to the worksheet, lights the block and gives it focus (the link
  // that had it is hidden now).
  await waitFor(() => expect(screen.getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true"));
  const block = document.getElementById("sheet-block-b2")!;
  await waitFor(() => expect(block).toHaveClass("is-changed"));
  await waitFor(() => expect(block).toHaveFocus());
});

it("goes back to the worksheet beside the conversation when a chat turn changed it", async () => {
  mockApi(routes());
  const { rerender } = await renderPrepPane();
  const user = userEvent.setup();
  await user.click(await screen.findByRole("tab", { name: "SIOP 檢核" }));
  // The teacher was in the check (say, about to record a decision) when the turn ended.
  const group = within(await screen.findByRole("group", { name: "處理 內容目標與語言目標" }));
  group.getByRole("button", { name: "不適用" }).focus();
  rerender(chatOf({ busy: true }));
  expect(screen.getByRole("tab", { name: "SIOP 檢核" })).toHaveAttribute("aria-selected", "true");

  // The turn ends having changed b2: the worksheet is shown, so its highlight is seen.
  act(() => rerender(chatOf({ highlight: new Set(["b2"]) })));
  const main = screen.getByRole("tab", { name: "學習單" });
  await waitFor(() => expect(main).toHaveAttribute("aria-selected", "true"));
  expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed");
  expect(main).toHaveFocus();

  // A turn that changed nothing leaves the check open.
  await user.click(screen.getByRole("tab", { name: "SIOP 檢核" }));
  rerender(chatOf({ busy: true }));
  rerender(chatOf());
  expect(screen.getByRole("tab", { name: "SIOP 檢核" })).toHaveAttribute("aria-selected", "true");
});

it("offers item-specific revision direction and Manna handoff after recording revise", async () => {
  const decisions: DraftDecision[] = [];
  const requests = mockApi(routes(sheet(), review(), {
    [`PUT ${REVIEW}/checks/21/decisions/1-2`]: (call: MockCall) => {
      const decision = { item_id: "1-2", ...call.body as Omit<DraftDecision, "item_id"> };
      decisions.push(decision);
      return decision;
    },
    [`POST ${REVIEW}/checks/21/revision-help/1-2`]: { direction: "加入學生可以使用的句型。" },
  }));
  const { router } = renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  await user.click(within(await screen.findByRole("group", { name: "處理 內容目標與語言目標" })).getByRole("button", { name: "我會修改" }));
  const item = (await screen.findByRole("heading", { name: /內容目標與語言目標/ })).closest("li")!;
  await user.click(await within(item).findByRole("button", { name: "看修改方向" }));
  expect(await within(item).findByText("加入學生可以使用的句型。")).toBeInTheDocument();
  expect(requests.lastBody("POST", `${REVIEW}/checks/21/revision-help/1-2`)).toEqual({ version_no: 1, mode: "direction" });
  await user.click(within(item).getByRole("button", { name: "收起修改方向" }));
  await user.click(within(item).getByRole("button", { name: "看修改方向" }));
  expect(requests.calls.filter((call) => call.method === "POST" && call.url.includes("revision-help"))).toHaveLength(1);
  await user.click(within(item).getByRole("button", { name: "請 Manna 幫我改" }));
  expect(requests.lastBody("POST", `${REVIEW}/checks/21/revision-help/1-2`)).toEqual({ version_no: 1, mode: "manna" });
  const handoff = await screen.findByRole("dialog", { name: "到學習單使用「改這一區」" });
  expect(handoff).toHaveTextContent("1-2");
  await user.click(within(handoff).getByRole("button", { name: "開啟這份學習單" }));
  await waitFor(() => expect(router.state.location.pathname).toBe("/prep/100005"));
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed"));
  expect(screen.getByRole("tab", { name: "SIOP 檢核" })).toBeInTheDocument();
  expect(decisions).toEqual([{ item_id: "1-2", choice: "revise", reason: "" }]);
});

it("offers both the earlier worksheet and a new conversion when the draft has advanced", async () => {
  mockApi(routes(sheet(), review({
    version_no: 2, worksheet_id: null,
    latest_conversion: { worksheet_id: 5, version_no: 1 },
    versions: [{ version_no: 2, created_at: "2026-11-29T08:00:00Z" }, { version_no: 1, created_at: "2026-11-28T08:00:00Z" }],
  })));
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "完成，轉成學習單" }));
  const dialog = within(screen.getByRole("dialog", { name: "完成，轉成學習單" }));
  expect(dialog.getByText("已用第 1 版轉成學習單。")).toBeInTheDocument();
  expect(dialog.getByRole("button", { name: "保留並開啟第 1 版的學習單" })).toBeInTheDocument();
  expect(dialog.getByRole("button", { name: "用最新版另建學習單" })).toBeInTheDocument();
});
