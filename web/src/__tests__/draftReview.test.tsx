import { fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { DraftDecision, DraftReview, MaterialDetail, MaterialOcr, UploadedMaterial } from "../api/types";
import { GAP_SENTENCE } from "../components/draftReview/CheckResults";
import { ocrConfig } from "../lib/ocr";
import { draftEditKey, readStored } from "../lib/storage";
import { baseRoutes, mockApi, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const ROOT = "/api/draft-reviews";
const REVIEW = `${ROOT}/7`;
const SAVED_AT = "2026-11-28T08:00:00Z";
const BEFORE = "Students explain why the neighbors helped.";
const AFTER = "Students compare two reasons in pairs.";

it("opens from the home page and reviews the teacher's draft through decisions, editing and recheck", async () => {
  signIn();
  let latest = 1;
  let lastCheck = 0;
  const decisions: DraftDecision[] = [];
  function detail(call: MockCall): DraftReview {
    const url = new URL(call.url, "https://example.test");
    const number = Number(url.searchParams.get("version_no") ?? latest);
    const quote = number === 1 ? BEFORE : AFTER;
    return {
      id: 7, title: "Umbrella worksheet", passage_title: "Umbrella story",
      unit_id: null, source_material_id: null, version_no: number, worksheet_id: null,
      blocks: [{ text: quote, page: null }],
      versions: [2, 1].filter((n) => n <= latest).map((n) => ({ version_no: n, created_at: SAVED_AT })),
      checks: [2, 1].filter((n) => n <= lastCheck).map((n) => ({
        id: 20 + n, version_no: n, status: "done", created_at: SAVED_AT,
      })),
      check: number <= lastCheck ? {
        id: 20 + number, version_no: number, status: "done", core_used: false, error: null,
        items: [
          { id: "1-2", rating: "partial", gap: "語言目標", fix_at: null, evidence: [{ block: "A", line: 1, page: null, quote }] },
          { id: "4", rating: "not_seen", gap: "與任務搭配的輔助教材", fix_at: null, evidence: [] },
          { id: "5", rating: "not_seen", gap: "程度分層", fix_at: null, evidence: [] },
        ],
      } : null,
      decisions: number === 1 ? decisions : [],
      items: [
        { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
        { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
        { id: "5", name: "依程度調整", question: "是否提供不同程度的支持？", scope: "page", note: "" },
        { id: "10", name: "教師語速與用語", question: "", scope: "classroom", note: "需課堂觀察" },
      ],
    };
  }

  const api = mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    [`POST ${ROOT}`]: { id: 7 },
    [`POST ${REVIEW}/checks`]: () => ({ id: 20 + ++lastCheck }),
    [`GET ${REVIEW}`]: detail,
    ...Object.fromEntries(["1-2", "4", "5"].map((item_id) => [
      `PUT ${REVIEW}/checks/21/decisions/${item_id}`,
      (call: MockCall) => {
        const decision = { item_id, ...call.body as Omit<DraftDecision, "item_id"> };
        decisions.push(decision);
        return decision;
      },
    ])),
    [`POST ${REVIEW}/versions`]: () => ({ version_no: ++latest, created_at: SAVED_AT }),
  });
  renderApp("/");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "幫我檢核初稿" }));
  await user.click(screen.getByRole("button", { name: "貼上初稿" }));
  const draftDialog = within(screen.getByRole("dialog"));
  await user.type(draftDialog.getByRole("textbox", { name: "初稿文字" }), BEFORE);
  await user.click(draftDialog.getByRole("button", { name: "用這份初稿" }));
  await user.click(screen.getByRole("button", { name: "貼上文字" }));
  const article = within(screen.getByRole("dialog"));
  await user.type(article.getByRole("textbox", { name: "教材標題 可以不填" }), "Umbrella story");
  const paste = article.getByRole<HTMLTextAreaElement>("textbox", { name: "貼上教材文字" });
  const twoLines = "Two neighbors\nleft umbrellas.";
  await user.click(paste);
  await user.paste(`${twoLines}\n\nThe shopkeeper thanked them.`);
  const merge = article.getByRole("button", { name: "合併選取的行" });
  expect(merge).toBeDisabled();
  paste.setSelectionRange(0, twoLines.length);
  fireEvent.keyUp(paste, { key: "Shift" });
  await user.click(merge);
  expect(paste).toHaveValue("Two neighbors left umbrellas.\n\nThe shopkeeper thanked them.");
  expect(paste).toHaveFocus();
  await user.click(article.getByRole("button", { name: "附上" }));
  await user.click(screen.getByRole("button", { name: "開始檢核" }));

  expect(await screen.findByText("AI 不評")).toHaveClass("siop-rating", "is-none");
  expect(screen.getByRole("main")).toHaveClass("is-wide");
  expect(api.lastBody("POST", ROOT)).toEqual({
    unit_id: null, material: { title: "Umbrella story", text: "Two neighbors left umbrellas.\n\nThe shopkeeper thanked them." },
    draft: { title: "", text: BEFORE },
  });
  const evidence = screen.getByRole("button", { name: "區塊 A · 第 1 行" });
  await user.click(evidence);
  expect(screen.getByRole("heading", { name: "區塊 A" })).toHaveFocus();
  const targets = (name: string) => within(screen.getByRole("group", { name: `處理 ${name}` }));
  const objectives = targets("內容目標與語言目標");
  await user.click(objectives.getByRole("button", { name: "我會修改" }));
  const editor = await screen.findByRole("textbox", { name: "區塊 A" });
  const supplements = targets("補充教材");
  await user.click(supplements.getByRole("button", { name: "保留原設計" }));
  expect(supplements.getByRole("button", { name: "儲存理由" })).toBeDisabled();
  await user.type(supplements.getByRole("textbox", { name: "保留理由（一句話）" }), "課堂另有圖片。");
  await user.click(supplements.getByRole("button", { name: "儲存理由" }));
  await user.click(targets("依程度調整").getByRole("button", { name: "不適用" }));
  expect(await screen.findByText("已記錄：不適用")).toBeInTheDocument();
  expect(decisions.map((it) => it.choice)).toEqual(["revise", "keep", "not_applicable"]);
  expect(decisions[1]?.reason).toBe("課堂另有圖片。");

  await user.clear(editor);
  await user.type(editor, AFTER);
  await user.click(screen.getByRole("button", { name: "儲存新版本" }));
  await screen.findByText("這個版本還沒有檢核結果。");
  expect(api.lastBody("POST", `${REVIEW}/versions`)).toEqual({
    version_no: 1, blocks: [{ text: AFTER, from: 0 }],
  });
  await user.click(screen.getByRole("button", { name: "重新檢核" }));
  expect(await screen.findByText("部分符合")).toHaveClass("siop-rating", "is-partial");
  expect(api.lastBody("POST", `${REVIEW}/checks`)).toEqual({ version_no: 2 });
  await user.selectOptions(screen.getByLabelText("初稿版本"), "1");
  expect(await screen.findByText("已記錄：保留原設計（課堂另有圖片。）")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "初稿內容" })).getByText(BEFORE)).toBeInTheDocument();
});

it("shows on the draft's blocks where each open item suggests a change, and opens the editor there", async () => {
  signIn();
  // A frame can come before React has swapped the blocks for textareas (it did in CI under load).
  // Run frames at once, so focusing the opened editor cannot lean on one.
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
  const WARM_UP = "Warm-up\nThink of a choice you made.";
  const READING = "Reading\n1. Where is the speaker?";
  const review: DraftReview = {
    id: 7, title: "Road worksheet", passage_title: "The Road", unit_id: null, source_material_id: null,
    version_no: 1, worksheet_id: null,
    blocks: [{ text: WARM_UP, page: null }, { text: READING, page: null }],
    versions: [{ version_no: 1, created_at: SAVED_AT }],
    checks: [{ id: 31, version_no: 1, status: "done", created_at: SAVED_AT }],
    check: {
      id: 31, version_no: 1, status: "done", core_used: false, error: null,
      items: [
        // The evidence of 1-2 is a question in B, but the objectives belong before A.
        {
          id: "1-2", rating: "partial", gap: "語言目標", fix_at: { block: "A", place: "before" },
          evidence: [{ block: "B", line: 2, page: null, quote: "1. Where is the speaker?" }],
        },
        {
          id: "3", rating: "met", gap: "", fix_at: null,
          evidence: [{ block: "A", line: 2, page: null, quote: "Think of a choice you made." }],
        },
        { id: "4", rating: "partial", gap: "與任務搭配的輔助教材", fix_at: { block: "B", place: "in" }, evidence: [] },
        { id: "30", rating: "not_seen", gap: "結尾評量", fix_at: { block: "B", place: "after" }, evidence: [] },
      ],
    },
    decisions: [],
    items: [
      { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
      { id: "3", name: "概念符合程度", question: "概念是否適合學生？", scope: "page", note: "" },
      { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
      { id: "30", name: "評量", question: "是否評量目標？", scope: "page", note: "" },
    ],
  };
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: review,
    ...Object.fromEntries(["1-2", "4", "30"].map((item_id) => [
      `PUT ${REVIEW}/checks/31/decisions/${item_id}`,
      (call: MockCall) => ({ item_id, ...call.body as Omit<DraftDecision, "item_id"> }),
    ])),
  });
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  const draft = within(await screen.findByRole("region", { name: "初稿內容" }));
  const results = within(screen.getByRole("region", { name: "SIOP 檢核" }));

  // On the blocks: a tag on B, and markers where a new block would go, before A and after B.
  const onB = within(draft.getByRole("list", { name: "建議改在區塊 B 的項目" }));
  expect(onB.getByRole("button", { name: "4 補充教材 · 部分符合" })).toHaveClass("siop-rating", "is-partial");
  expect(draft.queryByRole("list", { name: "建議改在區塊 A 的項目" })).not.toBeInTheDocument();
  const beforeA = draft.getByRole("group", { name: "建議在區塊 A 前新增一塊" });
  const afterB = draft.getByRole("group", { name: "建議在區塊 B 後新增一塊" });
  expect(within(afterB).getByRole("button", { name: "30 評量 · 未見" })).toBeInTheDocument();
  // A met item has no place, and no tag.
  expect(draft.queryByRole("button", { name: /^3 / })).not.toBeInTheDocument();
  expect(results.queryByRole("button", { name: /建議.*區塊 A$/ })).not.toBeInTheDocument();

  // Both ways: a tag brings its item into view, and an item's place brings the block or marker.
  await user.click(within(beforeA).getByRole("button", { name: "1-2 內容目標與語言目標 · 部分符合" }));
  const objectives = results.getByRole("heading", { name: "1-2　內容目標與語言目標" });
  expect(objectives).toHaveFocus();
  expect(objectives.closest("li")).toHaveClass("is-spot");
  await user.click(results.getByRole("button", { name: "建議改在區塊 B" }));
  expect(draft.getByRole("heading", { name: "區塊 B" })).toHaveFocus();
  expect(draft.getByRole("heading", { name: "區塊 B" }).closest("li")).toHaveClass("is-spot");
  await user.click(results.getByRole("button", { name: "建議在區塊 B 後新增一塊" }));
  expect(afterB).toHaveFocus();
  expect(afterB).toHaveClass("is-spot");

  // 我會修改 opens the editor at the place: a new empty block before A, the tags gone meanwhile.
  await user.click(within(screen.getByRole("group", { name: "處理 內容目標與語言目標" }))
    .getByRole("button", { name: "我會修改" }));
  const added = await draft.findByRole("textbox", { name: "區塊 A" });
  expect(added).toHaveValue("");
  await vi.waitFor(() => expect(added).toHaveFocus());
  expect(draft.getByRole("textbox", { name: "區塊 B" })).toHaveValue(WARM_UP);
  expect(draft.queryByRole("group", { name: /新增一塊/ })).not.toBeInTheDocument();
  expect(draft.queryByRole("list", { name: /的項目$/ })).not.toBeInTheDocument();
  expect(results.getByRole("button", { name: "建議改在區塊 B" })).toBeDisabled();
  await user.click(draft.getByRole("button", { name: "取消編輯" }));

  // An item to change in a block opens that block, with nothing added.
  await user.click(within(screen.getByRole("group", { name: "處理 補充教材" }))
    .getByRole("button", { name: "我會修改" }));
  const reading = await draft.findByRole("textbox", { name: "區塊 B" });
  expect(reading).toHaveValue(READING);
  await vi.waitFor(() => expect(reading).toHaveFocus());
  expect(draft.getAllByRole("textbox")).toHaveLength(2);
});

const MOTHER_TONGUE = "學習單在需要提供母語支持的地方，仍缺少中文說明或提示。";

it.each([
  ["15", "各版本都有高層次問題", "學習單有些版本仍缺少分析、評鑑或創造這類高層次問題。"],
  ["23-24", "流程對應內容目標", "學習單的教學流程仍缺少對應內容目標的環節。"],
  ["23-24", "流程對應語言目標", "學習單的教學流程仍缺少對應語言目標的環節。"],
  ["30", "評量對應內容目標", "學習單結尾的評量仍缺少對應內容目標的題目或任務。"],
  ["30", "評量對應語言目標", "學習單結尾的評量仍缺少對應語言目標的題目或任務。"],
  ["19", "中文說明或提示", MOTHER_TONGUE],
  ["19", "需要處的母語說明或提示", MOTHER_TONGUE],
])("words item %s's gap 「%s」 as its own sentence", async (id, gap, sentence) => {
  signIn();
  const review: DraftReview = {
    id: 7, title: "Pet worksheet", passage_title: "My pet", unit_id: null, source_material_id: null,
    version_no: 1, worksheet_id: null,
    blocks: [{ text: BEFORE, page: null }],
    versions: [{ version_no: 1, created_at: SAVED_AT }],
    checks: [{ id: 31, version_no: 1, status: "done", created_at: SAVED_AT }],
    check: {
      id: 31, version_no: 1, status: "done", core_used: false, error: null,
      items: [
        { id: "4", rating: "partial", gap: "與任務搭配的輔助教材", fix_at: null, evidence: [] },
        { id, rating: "partial", gap, fix_at: null, evidence: [] },
      ],
    },
    decisions: [],
    items: [
      { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
      { id, name: "另一項", question: "是否做到？", scope: "page", note: "" },
    ],
  };
  mockApi({ ...baseRoutes(), [`GET ${REVIEW}`]: review });
  renderApp("/draft-reviews/7");
  expect(await screen.findByText(sentence)).toBeInTheDocument();
  expect(screen.queryByText(`書面依據仍缺少「${gap}」。`)).not.toBeInTheDocument();
  expect(screen.getByText("書面依據仍缺少「與任務搭配的輔助教材」。")).toBeInTheDocument();
});

it("keys the gap sentences by labels the server still uses", async () => {
  // node:fs, typed for the call made here (the web package has no Node types).
  const fs = (await import("node:fs" as string)) as { readFileSync(file: URL, encoding: "utf8"): string };
  // Through a variable: Vite rewrites `new URL("…", import.meta.url)` into an asset URL.
  const here = import.meta.url;
  const server = fs.readFileSync(
    new URL("../../../api/src/prep/draft_review/check/directions.rs", here), "utf8");
  // The old label of item 19 lives on only in saved checks.
  const labels = Object.keys(GAP_SENTENCE).filter((label) => label !== "需要處的母語說明或提示");
  expect(labels.filter((label) => !server.includes(`"${label}"`))).toEqual([]);
});

it("tells the teacher that an uploaded draft is cut by task, a table staying whole", async () => {
  signIn();
  mockApi({ ...baseRoutes(), [`GET ${ROOT}`]: [] });
  renderApp("/");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "幫我檢核初稿" }));
  expect(screen.getByRole("button", { name: "上傳 Word／PDF" }))
    .toHaveAccessibleDescription("依大題分成區塊，表格整張算一塊");
});

// ---------------------------------------------------------------- a PDF draft read by OCR

const DRAFT_TEXT = "My Ideal Pet";

/** An uploaded PDF draft as the server returns it (synthetic: a title line of text). */
const pdfDraft = (ocr: MaterialOcr, overrides: Partial<MaterialDetail> = {}): MaterialDetail => ({
  looks_like_worksheet: false, id: 6, kind: "document", origin: "upload", title: "ideal-pet",
  source_note: "", url: null, filename: "ideal-pet.pdf", content_type: "application/pdf",
  size_bytes: 4096, sha256: "ab".repeat(32), has_file: true, text_status: "ready", text_truncated: false,
  page_count: 1, paragraph_count: 1, word_count: 3, revision: 1,
  created_at: SAVED_AT, updated_at: SAVED_AT, lessons: [], worksheet_count: 0, annotation_count: 0,
  scope: "personal", purpose: "material", category: "", tags: [], ocr, text_source: "file",
  text: DRAFT_TEXT, paragraphs: [{ id: "p1", no: 1, text: DRAFT_TEXT, page: 1 }],
  ...overrides,
});
const ocrState = (status: MaterialOcr["status"], done_pages = 0, total_pages = 0, error: string | null = null) =>
  ({ status, done_pages, total_pages, error });

/**
 * From the home page's tile to the last question: `name` uploaded on the first question, then the
 * 課文 question answered. A file Manna is still reading counts as answered, so the 課文 question does
 * come next. `answerArticle: false` is for a file the window refuses, which keeps question 1 open.
 */
async function uploadDraft(
  user: ReturnType<typeof userEvent.setup>,
  name: string,
  answerArticle = true,
) {
  renderApp("/");
  await user.click(await screen.findByRole("button", { name: "幫我檢核初稿" }));
  expect(screen.getByText("上傳的 PDF 會先用文字辨識服務讀取版面，再由 Manna 分成區塊。")).toBeInTheDocument();
  await user.upload(screen.getByLabelText("初稿檔案（.docx 或 .pdf）"),
    new File(["%PDF-1.4"], name, { type: "application/pdf" }));
  if (!answerArticle) return;
  await user.click(screen.getByRole("button", { name: "貼上文字" }));
  const article = within(screen.getByRole("dialog"));
  await user.type(article.getByRole("textbox", { name: "貼上教材文字" }), "Pets live in many places.");
  await user.click(article.getByRole("button", { name: "附上" }));
}

it("waits while Manna reads a PDF draft's layout, then saves it without another upload", async () => {
  signIn();
  ocrConfig.pollMs = 20;
  let server = pdfDraft(ocrState("queued", 0, 2), { text_status: "ready" });
  const review: DraftReview = {
    id: 7, title: "ideal-pet", passage_title: "", unit_id: null, source_material_id: 6,
    version_no: 1, worksheet_id: null, blocks: [{ text: DRAFT_TEXT, page: 1 }],
    versions: [{ version_no: 1, created_at: SAVED_AT }], checks: [], check: null, decisions: [], items: [],
    notice: "Manna 讀這份檔案時可能漏了一些文字，請對照原檔檢查。",
  };
  const api = mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    "POST /api/materials/upload": () => server,
    "GET /api/materials/6": () => server,
    [`POST ${ROOT}`]: { id: 7 },
    [`POST ${REVIEW}/checks`]: { id: 21 },
    [`GET ${REVIEW}`]: review,
  });
  const user = userEvent.setup({ applyAccept: false });
  await uploadDraft(user, "ideal-pet.pdf");

  // Only this form asks for the layout to be read.
  const sent = api.fetchMock.mock.calls.find(([url]) => String(url) === "/api/materials/upload")?.[1]?.body as FormData;
  expect(sent.get("read_layout")).toBe("true");
  expect(await screen.findByText("Manna 正在讀初稿的版面（第 1／2 頁）…")).toBeInTheDocument();
  expect(screen.getByText("讀好就可以按「開始檢核」，不用重新上傳。")).toBeInTheDocument();
  const save = screen.getByRole("button", { name: "開始檢核" });
  expect(save).toBeDisabled();

  server = pdfDraft(ocrState("done", 2, 2), { text_source: "ocr", revision: 2 });
  await vi.waitFor(() => expect(save).toBeEnabled());
  expect(screen.queryByText(/讀初稿的版面/)).not.toBeInTheDocument();
  expect(screen.queryByText(/檔案裡的文字分區塊/)).not.toBeInTheDocument();
  await user.click(save);

  // The window has no note of its own: wait for the review page's region, then its note.
  const blocks = await screen.findByRole("region", { name: "初稿內容" });
  expect(within(blocks).getByRole("note")).toHaveTextContent("Manna 讀這份檔案時可能漏了一些文字，請對照原檔檢查。");
  expect(api.lastBody("POST", ROOT)).toMatchObject({ source_material_id: 6 });
  expect(api.callsTo("POST", "/api/materials/upload")).toHaveLength(1);
});

it("says when a PDF draft is cut from the file's own text: OCR failed or not on here", async () => {
  signIn();
  ocrConfig.pollMs = 20;
  let server = pdfDraft(ocrState("queued", 0, 1));
  mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    "POST /api/materials/upload": () => server,
    "GET /api/materials/6": () => server,
    "POST /api/materials/6/ocr": () => {
      server = pdfDraft(ocrState("queued", 0, 1));
      return respond(202, server);
    },
  });
  const user = userEvent.setup({ applyAccept: false });
  await uploadDraft(user, "ideal-pet.pdf");
  const save = screen.getByRole("button", { name: "開始檢核" });
  expect(await screen.findByText("Manna 正在讀初稿的版面（第 1／1 頁）…")).toBeInTheDocument();

  // Failed: why, 再試一次, and the file's text may be used at once.
  server = pdfDraft(ocrState("failed", 1, 1, "這一頁沒有辨識成功。"));
  expect(await screen.findByText("辨識沒有成功：這一頁沒有辨識成功。")).toBeInTheDocument();
  expect(screen.getByText("也可以直接送出，Manna 會改用檔案裡的文字分區塊。")).toBeInTheDocument();
  expect(save).toBeEnabled();
  // Started again: held back until it is read.
  await user.click(screen.getByRole("button", { name: "再試一次" }));
  expect(await screen.findByText("Manna 正在讀初稿的版面（第 1／1 頁）…")).toBeInTheDocument();
  expect(save).toBeDisabled();

  // OCR not on here: 改初稿 brings the file question back, and another upload comes back unread. A
  // file that uploads and can be used moves the window on by itself, so there is no 「不改了」 to
  // press: this also proves an upload made with 改初稿 goes on to the last question.
  await user.click(screen.getByRole("button", { name: "改初稿" }));
  server = pdfDraft(ocrState("none"), { id: 8, filename: "other.pdf" });
  await user.upload(screen.getByLabelText("初稿檔案（.docx 或 .pdf）"),
    new File(["%PDF-1.4"], "other.pdf", { type: "application/pdf" }));
  expect(await screen.findByText("這次沒有用文字辨識，會直接用檔案裡的文字分區塊。")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "開始檢核" })).toBeEnabled();
  expect(screen.queryByText(/讀初稿的版面/)).not.toBeInTheDocument();
  expect(screen.queryByText(/辨識沒有成功/)).not.toBeInTheDocument();
});

const TOO_LONG = "初稿約 20,000 字，檢核最多 16,000 字。請刪掉不需要檢核的部分（例如課文全文或答案），或把學習單分成幾份初稿檢核。";
const TOO_LONG_UPLOAD: UploadedMaterial = { ...pdfDraft(ocrState("none"), { id: 9 }),
  draft_note: { reason: "too_long", message: TOO_LONG } };

it("keeps the first question open for a draft Manna cannot use, and says why", async () => {
  signIn();
  mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    "POST /api/materials/upload": () => TOO_LONG_UPLOAD,
  });
  const user = userEvent.setup({ applyAccept: false });
  await uploadDraft(user, "long.pdf", false);
  expect(await screen.findByText(TOO_LONG)).toBeInTheDocument();
  expect(screen.queryByText(/沒有完整的可讀文字/)).not.toBeInTheDocument();
  // The 課文 question does not come: another file has to be picked first.
  expect(screen.queryByRole("region", { name: "這份初稿配的是哪一篇課文？" })).not.toBeInTheDocument();
});

const PAGES = "這份 PDF 有 45 頁，文字辨識最多讀 40 頁，所以這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。";
const IN_USE = "這份檔案已經在你的教材庫裡，而且有課例、學習單或註記用到它。為了不改動它，這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。";

/**
 * Three uploads, one line on the last question. `ReviewStart` shows `fileTextLine` when
 * `fromFileText` holds: the server's `draft_note.message` first, and otherwise the line for a run
 * that read nothing. Every case here is ready (`text_status: "ready"`, OCR not running) with
 * `text_source: "file"`, so all three lines are reachable and none of them is the 「沒有用文字辨識」
 * line, which only an unread file with no note of its own gets.
 */
const CUT_CASES: [string, UploadedMaterial, string][] = [
  ["more pages than OCR reads",
    { ...pdfDraft(ocrState("none"), { page_count: 45 }), draft_note: { reason: "too_many_pages", message: PAGES } },
    PAGES],
  ["the file is already in use",
    { ...pdfDraft(ocrState("none"), { id: 8 }), reused: true, draft_note: { reason: "in_use", message: IN_USE } },
    IN_USE],
  ["OCR read nothing",
    pdfDraft(ocrState("done", 1, 1, "辨識完成，但沒有找到文字。"), { id: 10 }),
    "文字辨識沒有讀到文字，會直接用檔案裡的文字分區塊。"],
];

it.each(CUT_CASES)("says on the last question why a PDF draft is cut from the file's own text: %s",
  async (_name, upload, line) => {
    signIn();
    mockApi({
      ...baseRoutes(),
      [`GET ${ROOT}`]: [],
      "POST /api/materials/upload": () => upload,
    });
    const user = userEvent.setup({ applyAccept: false });
    await uploadDraft(user, "deck.pdf");
    expect(await screen.findByText(line)).toBeInTheDocument();
    expect(screen.queryByText("這次沒有用文字辨識，會直接用檔案裡的文字分區塊。")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "開始檢核" })).toBeEnabled();
  });

const PASTED_DRAFT = "My pet is a dog named Mochi.";

/** 貼上初稿 on the draft question: type the words and use them. */
async function pasteDraft(user: ReturnType<typeof userEvent.setup>, text: string) {
  await user.click(screen.getByRole("button", { name: "貼上初稿" }));
  const paste = within(screen.getByRole("dialog"));
  await user.type(paste.getByRole("textbox", { name: "初稿文字" }), text);
  await user.click(paste.getByRole("button", { name: "用這份初稿" }));
}

it("a draft pasted after an upload is sent alone, with no wait for the file", async () => {
  signIn();
  ocrConfig.pollMs = 20;
  const reading = pdfDraft(ocrState("queued", 0, 2));
  const api = mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    "POST /api/materials/upload": () => reading,
    "GET /api/materials/6": () => reading,
    [`POST ${ROOT}`]: { id: 7 },
  });
  const user = userEvent.setup({ applyAccept: false });
  await uploadDraft(user, "ideal-pet.pdf");
  expect(await screen.findByText("Manna 正在讀初稿的版面（第 1／2 頁）…")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "開始檢核" })).toBeDisabled();

  await user.click(screen.getByRole("button", { name: "改初稿" }));
  await pasteDraft(user, PASTED_DRAFT);
  expect(screen.queryByText("讀好就可以按「開始檢核」，不用重新上傳。")).not.toBeInTheDocument();
  const save = screen.getByRole("button", { name: "開始檢核" });
  expect(save).toBeEnabled();
  await user.click(save);
  await vi.waitFor(() => expect(api.callsTo("POST", ROOT)).toHaveLength(1));
  const body = api.lastBody("POST", ROOT) as Record<string, unknown>;
  expect(body).toMatchObject({ draft: { title: "", text: PASTED_DRAFT } });
  expect(body).not.toHaveProperty("source_material_id");
});

const KEEP_CASES: [string, () => unknown, string][] = [
  ["fails to upload", () => respond(500, { error: { code: "internal", message: "上傳失敗" } }), "上傳失敗"],
  ["cannot be used", () => TOO_LONG_UPLOAD, TOO_LONG],
];

it.each(KEEP_CASES)("keeps the draft already there when another file %s", async (_name, upload, message) => {
  signIn();
  const api = mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    "POST /api/materials/upload": upload,
    [`POST ${ROOT}`]: { id: 7 },
  });
  renderApp("/");
  const user = userEvent.setup({ applyAccept: false });
  await user.click(await screen.findByRole("button", { name: "幫我檢核初稿" }));
  await pasteDraft(user, PASTED_DRAFT);
  await user.click(screen.getByRole("button", { name: "貼上文字" }));
  const article = within(screen.getByRole("dialog"));
  await user.type(article.getByRole("textbox", { name: "貼上教材文字" }), "Pets live in many places.");
  await user.click(article.getByRole("button", { name: "附上" }));

  await user.click(screen.getByRole("button", { name: "改初稿" }));
  await user.upload(screen.getByLabelText("初稿檔案（.docx 或 .pdf）"),
    new File(["%PDF-1.4"], "other.pdf", { type: "application/pdf" }));
  expect(await screen.findByText(message)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "不改了" }));
  const save = screen.getByRole("button", { name: "開始檢核" });
  expect(save).toBeEnabled();
  await user.click(save);
  await vi.waitFor(() => expect(api.callsTo("POST", ROOT)).toHaveLength(1));
  const body = api.lastBody("POST", ROOT) as Record<string, unknown>;
  expect(body).toMatchObject({ draft: { title: "", text: PASTED_DRAFT } });
  expect(body).not.toHaveProperty("source_material_id");
});

it("starts over when Back returns after a check was started", async () => {
  signIn();
  const review: DraftReview = {
    id: 7, title: "", passage_title: "", unit_id: null, source_material_id: null,
    version_no: 1, worksheet_id: null, blocks: [{ text: PASTED_DRAFT, page: null }],
    versions: [{ version_no: 1, created_at: SAVED_AT }], checks: [], check: null, decisions: [], items: [],
    notice: "",
  };
  mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    [`POST ${ROOT}`]: { id: 7 },
    [`POST ${REVIEW}/checks`]: { id: 21 },
    [`GET ${REVIEW}`]: review,
  });
  const { router } = renderApp("/");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "幫我檢核初稿" }));
  await pasteDraft(user, PASTED_DRAFT);
  await user.click(screen.getByRole("button", { name: "貼上文字" }));
  const article = within(screen.getByRole("dialog"));
  await user.type(article.getByRole("textbox", { name: "貼上教材文字" }), "Pets live in many places.");
  await user.click(article.getByRole("button", { name: "附上" }));
  await user.click(screen.getByRole("button", { name: "開始檢核" }));
  await screen.findByRole("region", { name: "初稿內容" });

  await router.navigate(-1);
  expect(await screen.findByRole("group", { name: "今天想準備什麼？" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "開始檢核" })).not.toBeInTheDocument();
});

it("lists the reviews on /draft-reviews and opens the window from there", async () => {
  signIn();
  mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [{ id: 7, title: "ideal-pet", created_at: SAVED_AT, worksheet_id: null }],
  });
  const { router } = renderApp("/draft-reviews");
  const user = userEvent.setup();
  expect(await screen.findByRole("heading", { name: "我的初稿檢核" })).toBeInTheDocument();
  // The heading is drawn at once and the list only once GET answers, so wait for the row itself.
  expect(await screen.findByRole("link", { name: "ideal-pet" })).toHaveAttribute("href", "/draft-reviews/7");
  await user.click(screen.getByRole("link", { name: "檢核新的初稿" }));
  expect(await screen.findByRole("region", { name: "要檢核的初稿在哪裡？" })).toBeInTheDocument();
  expect(router.state.location.pathname).toBe("/");
});

const CRITERIA: DraftReview["items"] = [
  { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
  { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
  { id: "5", name: "依程度調整", question: "是否提供不同程度的支持？", scope: "page", note: "" },
];

/** Version 2 of a draft, with the check that only read version 1. */
function carriedReview(over: Partial<DraftReview> = {}): DraftReview {
  return {
    id: 7, title: "Road worksheet", passage_title: "The Road", unit_id: null, source_material_id: null,
    version_no: 2, worksheet_id: null,
    blocks: [{ text: "Warm-up", page: null }, { text: "Objective now rewritten\nReading", page: null }],
    versions: [{ version_no: 2, created_at: SAVED_AT }, { version_no: 1, created_at: SAVED_AT }],
    checks: [{ id: 31, version_no: 1, status: "done", created_at: SAVED_AT }],
    check: {
      id: 31, version_no: 1, status: "done", core_used: false, error: null,
      items: [
        {
          id: "1-2", rating: "partial", gap: "語言目標", fix_at: { block: "B", place: "in" },
          evidence: [
            { block: "B", line: 1, page: null, quote: "Objective", changed: true },
            { block: "A", line: 1, page: null, quote: "Removed line", gone: true },
          ],
        },
        {
          id: "4", rating: "not_seen", gap: "與任務搭配的輔助教材", fix_at: { block: "B", place: "after" },
          evidence: [{ block: "B", line: 2, page: null, quote: "Reading", changed: false }],
        },
        { id: "5", rating: "not_seen", gap: "程度分層", fix_at: null, evidence: [] },
      ],
    },
    decisions: [], items: CRITERIA,
    ...over,
  };
}

it("keeps showing the last check after an edit, says which version it read, and marks what changed", async () => {
  signIn();
  const decided: unknown[] = [];
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: carriedReview(),
    [`PUT ${REVIEW}/checks/31/decisions/4`]: (call: MockCall) => {
      decided.push(call.body);
      return { item_id: "4", ...call.body as object };
    },
  });
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  const draft = within(await screen.findByRole("region", { name: "初稿內容" }));
  const results = within(screen.getByRole("region", { name: "SIOP 檢核" }));
  expect(results.getByText("這是第 1 版的檢核結果。初稿已經改到第 2 版，全部改完後可以按「重新檢核」。"))
    .toHaveClass("field-hint");
  expect(screen.queryByText("這個版本還沒有檢核結果。")).not.toBeInTheDocument();
  // A changed line keeps its link and says so; a removed block has no link, only the words.
  expect(results.getByRole("button", { name: "區塊 B · 第 1 行" })).toBeInTheDocument();
  expect(results.getByText("這一行已經改過")).toHaveClass("meta");
  expect(results.getByText("原本的區塊已經移除")).toBeInTheDocument();
  expect(results.getByText("Removed line")).toBeInTheDocument();
  expect(results.queryByRole("button", { name: "區塊 A · 第 1 行" })).not.toBeInTheDocument();
  expect(results.getAllByText("這一行已經改過")).toHaveLength(1);
  // The tags on the draft use the mapped positions.
  expect(draft.getByRole("list", { name: "建議改在區塊 B 的項目" })).toBeInTheDocument();
  expect(draft.getByRole("group", { name: "建議在區塊 B 後新增一塊" })).toBeInTheDocument();
  // The newest finished check can still be answered while the draft is on a later version.
  await user.click(within(screen.getByRole("group", { name: "處理 補充教材" })).getByRole("button", { name: "不適用" }));
  expect(await screen.findByText("已記錄：不適用")).toBeInTheDocument();
  expect(decided).toEqual([{ choice: "not_applicable", reason: "" }]);
});

it("offers no answers on a carried check once the draft is not the latest version", async () => {
  signIn();
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: carriedReview({
      versions: [{ version_no: 3, created_at: SAVED_AT }, { version_no: 2, created_at: SAVED_AT }, { version_no: 1, created_at: SAVED_AT }],
    }),
  });
  renderApp("/draft-reviews/7");
  const results = within(await screen.findByRole("region", { name: "SIOP 檢核" }));
  expect(await results.findByText(/這是第 1 版的檢核結果，第 \d+ 版沒有自己的檢核。/)).toBeInTheDocument();
  expect(results.queryByText(/重新檢核」/)).not.toBeInTheDocument();
  expect(screen.queryByRole("group", { name: /^處理 / })).not.toBeInTheDocument();
});

it("scrolls only the panel that holds the target, never the page or the panel being read", async () => {
  signIn();
  // jsdom lays nothing out: give the panels a scrollbar and the target a place to scroll to.
  const style = document.createElement("style");
  style.textContent = ".draft-review-panel { overflow-y: auto; }";
  document.head.append(style);
  const scrollIntoView = vi.fn();
  Element.prototype.scrollIntoView = scrollIntoView;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const box = this.classList.contains("draft-review-panel") ? { top: 100, height: 600 }
      : this.tagName === "H3" ? { top: 900, height: 40 } : { top: 0, height: 0 };
    return { ...box, bottom: box.top + box.height, left: 0, right: 0, width: 0, x: 0, y: box.top, toJSON: () => ({}) };
  });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get(this: HTMLElement) { return this.classList.contains("draft-review-panel") ? 600 : 0; },
  });
  try {
    mockApi({ ...baseRoutes(), [`GET ${REVIEW}`]: carriedReview() });
    renderApp("/draft-reviews/7");
    const user = userEvent.setup();
    const draft = await screen.findByRole("region", { name: "初稿內容" });
    const results = screen.getByRole("region", { name: "SIOP 檢核" });
    results.scrollTop = 123;
    await user.click(within(results).getByRole("button", { name: "建議改在區塊 B" }));
    expect(within(draft).getByRole("heading", { name: "區塊 B" })).toHaveFocus();
    // 900 - 100 = 800 down the panel; centred in 600 with a 40 high target: 800 - 280.
    expect(draft.scrollTop).toBe(520);
    expect(results.scrollTop).toBe(123);
    results.scrollTop = 0;
    // And back: a tag on the draft scrolls the results, leaving the draft where it was.
    await user.click(within(draft).getByRole("button", { name: "1-2 內容目標與語言目標 · 部分符合" }));
    expect(results.scrollTop).toBe(520);
    expect(draft.scrollTop).toBe(520);
    expect(scrollIntoView).not.toHaveBeenCalled();
  } finally {
    style.remove();
    delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    delete (HTMLElement.prototype as { clientHeight?: unknown }).clientHeight;
    vi.restoreAllMocks();
  }
});

it("keeps one column scrolling the page: with no panel scrollbar the target scrolls into view", async () => {
  signIn();
  const scrollIntoView = vi.fn();
  Element.prototype.scrollIntoView = scrollIntoView;
  try {
    mockApi({ ...baseRoutes(), [`GET ${REVIEW}`]: carriedReview() });
    renderApp("/draft-reviews/7");
    const user = userEvent.setup();
    const results = within(await screen.findByRole("region", { name: "SIOP 檢核" }));
    await user.click(results.getByRole("button", { name: "建議改在區塊 B" }));
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "center" });
  } finally {
    delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  }
});

it("keeps the item being worked on in the results after saving a new version", async () => {
  signIn();
  let saved = false;
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: () => saved ? carriedReview() : carriedReview({
      version_no: 1, blocks: [{ text: "Warm-up", page: null }, { text: "Objective", page: null }],
      versions: [{ version_no: 1, created_at: SAVED_AT }],
      check: { ...carriedReview().check!, items: carriedReview().check!.items.map((item) => ({ ...item, evidence: [] })) },
    }),
    [`POST ${REVIEW}/versions`]: () => { saved = true; return { version_no: 2, created_at: SAVED_AT }; },
  });
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  const results = within(await screen.findByRole("region", { name: "SIOP 檢核" }));
  await user.click(within(screen.getByRole("region", { name: "初稿內容" }))
    .getByRole("button", { name: "1-2 內容目標與語言目標 · 部分符合" }));
  const objectives = results.getByRole("heading", { name: "1-2　內容目標與語言目標" });
  expect(objectives.closest("li")).toHaveClass("is-spot");
  await user.click(screen.getByRole("button", { name: "編輯初稿" }));
  await user.type(await screen.findByRole("textbox", { name: "區塊 B" }), "!");
  await user.click(screen.getByRole("button", { name: "儲存新版本" }));
  expect(await screen.findByText(/初稿已經改到第 2 版/)).toBeInTheDocument();
  expect(results.getByRole("heading", { name: "1-2　內容目標與語言目標" }).closest("li")).toHaveClass("is-spot");
});

it("keeps unsaved edits for the next visit and offers to discard them", async () => {
  signIn();
  const blocks = [{ text: "Warm-up", page: null }, { text: "Objective", page: null }];
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: carriedReview({ version_no: 1, blocks, versions: [{ version_no: 1, created_at: SAVED_AT }], check: null, checks: [] }),
  });
  const first = renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "編輯初稿" }));
  // Nothing changed yet, so nothing is kept.
  expect(readStored(draftEditKey(7, 1))).toBeNull();
  const editor = await screen.findByRole("textbox", { name: "區塊 B" });
  await user.type(editor, " and more");
  expect(JSON.parse(readStored(draftEditKey(7, 1)) ?? "null")).toEqual([
    { text: "Warm-up", from: 0, page: null }, { text: "Objective and more", from: 1, page: null },
  ]);
  first.unmount();

  renderApp("/draft-reviews/7");
  expect(await screen.findByRole("textbox", { name: "區塊 B" })).toHaveValue("Objective and more");
  expect(screen.getByText("已還原上次還沒儲存的修改。")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "捨棄" }));
  expect(screen.queryByRole("textbox", { name: "區塊 B" })).not.toBeInTheDocument();
  expect(screen.getByText("Objective")).toBeInTheDocument();
  expect(readStored(draftEditKey(7, 1))).toBeNull();
});

it("clears kept edits on cancel, and ignores ones begun on a version that has since been replaced", async () => {
  signIn();
  const kept = (version: number) => JSON.stringify([{ text: `Kept for ${version}`, from: 0, page: null }]);
  window.localStorage.setItem(draftEditKey(7, 1), kept(1));
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: carriedReview({ check: null, checks: [] }),
  });
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "編輯初稿" }));
  expect(screen.queryByText("已還原上次還沒儲存的修改。")).not.toBeInTheDocument();
  expect(readStored(draftEditKey(7, 1))).toBeNull();
  await user.type(await screen.findByRole("textbox", { name: "區塊 B" }), "x");
  expect(readStored(draftEditKey(7, 2))).not.toBeNull();
  await user.click(screen.getByRole("button", { name: "取消編輯" }));
  expect(readStored(draftEditKey(7, 2))).toBeNull();
});
