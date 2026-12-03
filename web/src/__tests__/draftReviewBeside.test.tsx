// 初稿檢核留在學習單旁邊 (#234, #238), 看原檔 (#236), 還沒處理的項目 (#241).
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { DraftDecision, DraftReview, MaterialDetail } from "../api/types";
import { api } from "../api/client";
import { OriginalFile } from "../components/draftReview/OriginalFile";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { worksheetContent, worksheetState, wsBlock } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const REVIEW = "/api/draft-reviews/7";
const WS = "/api/worksheets/5";

beforeEach(() => {
  signIn();
  autosaveConfig.delayMs = 20;
  worksheetConfig.pollMs = 20;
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

function sheet(blockIds = ["b1", "b2"]) {
  return worksheetState({
    generated: true,
    content: worksheetContent(blockIds.map((id) => wsBlock(id, { kind: "activity", title: `Block ${id}`, origin: "teacher" }))),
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
  const tab = await screen.findByRole("tab", { name: "SIOP 檢核" });
  expect(tab).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("tab", { name: "課文" })).toHaveAttribute("aria-selected", "false");
  expect(await screen.findByRole("link", { name: "回到初稿檢核" })).toHaveAttribute("href", "/draft-reviews/7");
  expect(api.calls.some((call) => call.method === "GET" && call.url.startsWith(REVIEW))).toBe(true);
  expect(screen.getByText("還有 2 項部分符合或未見的項目還沒處理")).toBeInTheDocument();

  // B ↔ b2: the block is lit; C ↔ b3 is not in the worksheet, so it is only named.
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "建議改在區塊 B" }));
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed"));
  expect(document.getElementById("sheet-block-b1")).not.toHaveClass("is-changed");
  expect(screen.queryByRole("button", { name: "建議改在區塊 C" })).not.toBeInTheDocument();
  expect(screen.getByText("建議改在區塊 C")).toBeInTheDocument();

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

  // The text is still one tab away.
  await user.click(screen.getByRole("tab", { name: "課文" }));
  expect(screen.getByRole("tab", { name: "課文" })).toHaveAttribute("aria-selected", "true");
});

it("does not link to worksheet blocks when the draft was edited after it was converted", async () => {
  mockApi(routes(sheet(), review({
    version_no: 2,
    versions: [{ version_no: 2, created_at: "2026-11-29T08:00:00Z" }, { version_no: 1, created_at: "2026-11-28T08:00:00Z" }],
  })));
  renderApp("/worksheets/5");
  expect(await screen.findByText(/初稿後來又改到第 2 版/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "建議改在區塊 B" })).not.toBeInTheDocument();
  expect(screen.getByText("建議改在區塊 B")).toBeInTheDocument();
});

it("says when every open item is handled", async () => {
  mockApi(routes(sheet(), review({
    decisions: [{ item_id: "1-2", choice: "revise", reason: "" }, { item_id: "4", choice: "not_applicable", reason: "" }],
  })));
  renderApp("/worksheets/5");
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
  expect(page).toHaveBeenCalledWith(3, 1);
  expect(page).toHaveBeenCalledWith(3, 2);
  expect(screen.getByText(/只能看、不能改/)).toBeInTheDocument();
});

it("keeps the text view for a Word file and says its layout cannot be shown", async () => {
  const page = vi.spyOn(api, "materialPage");
  const word = material({ filename: "draft.docx", content_type: "application/msword", paragraphs: [], text_status: "ready" } as Partial<MaterialDetail>);
  mockApi({ ...baseRoutes(), "GET /api/materials/3": word, "GET /api/materials/3/annotations": [] });
  render(<OriginalFile materialId={3} />);
  expect(await screen.findByText(/Word 檔的原本版面沒辦法在這裡顯示/)).toBeInTheDocument();
  expect(page).not.toHaveBeenCalled();
});

it("offers the check beside the conversation as a tab of the worksheet column", async () => {
  const { PrepSheetPane } = await import("../components/prep/PrepSheetPane");
  const { MemoryRouter } = await import("react-router");
  mockApi(routes());
  const chat = {
    busy: false, highlight: new Set<string>(), interactionId: null, onLabels: () => undefined,
    blockTarget: { blockId: null, onTarget: () => undefined },
  };
  render(
    <MemoryRouter>
      <PrepSheetPane worksheetId={5} chat={chat} versionKey="1" flushRef={{ current: null }} />
    </MemoryRouter>,
  );
  const user = userEvent.setup();
  const tab = await screen.findByRole("tab", { name: "SIOP 檢核" });
  expect(screen.getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true");
  await user.click(tab);
  await user.click(await screen.findByRole("button", { name: "建議改在區塊 B" }));
  // Following the place goes back to the worksheet and lights the block.
  await waitFor(() => expect(screen.getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true"));
  await waitFor(() => expect(document.getElementById("sheet-block-b2")).toHaveClass("is-changed"));
});
