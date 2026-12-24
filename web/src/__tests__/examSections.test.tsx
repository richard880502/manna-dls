// 試題的大題與參考資料（#676）: 平台教材 lists exam papers, one 大題 of a paper travels with it to the four
// entries and the picker in the chat, and the design screens say what is used and open the paper's
// reference files. Every title, text and file here is made up.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { DraftReview, ExamPaper, MaterialDetail, MaterialExam, PrepSession } from "../api/types";
import { draftFromSession, sameArticleDraft } from "../lib/longMaterial";
import { prepSession } from "../test/fixtures/prep";
import { lessonSop } from "../test/fixtures/lesson";
import { worksheetState } from "../test/fixtures/worksheet";
import {
  NO_OCR,
  baseRoutes,
  lessonDetail,
  materialBrowse,
  materialCard,
  mockApi,
  queryOf,
  renderApp,
  signIn,
  templateBrowse,
  templateCard,
  unit,
} from "../test/mockApi";
import { mockWorksheetApi } from "../test/fixtures/prep";

const MATERIALS = "/api/browse/materials";
const SESSIONS = "/api/prep-sessions";
const PAPER = "115 示範英文_試題";
const READING = "閱讀測驗（第 35–46 題）";
const WORDS = "詞彙題（第 1–10 題）";
const HOME = "今天想準備什麼？";

beforeEach(() => signIn());

const paper = materialCard({
  id: 61,
  title: PAPER,
  scope: "platform",
  category: "學測英文",
  kind: "document",
  file_type: "pdf",
  paragraph_count: 12,
  // Most papers look like a worksheet; they are never asked about as a sample.
  looks_like_worksheet: true,
  exam_paper: true,
  owner_label: "Manna 知識庫",
});

const sample = materialCard({ ...paper, id: 62, title: "115 示範英文_參考試卷", category: "考試說明" });

const exam: ExamPaper = {
  sections: [
    { title: "詞彙題", label: WORDS, first: 1, last: 10, paragraph_ids: ["p2", "p3"], preview: "The gardener waters the roses." },
    { title: "閱讀測驗", label: READING, first: 35, last: 46, paragraph_ids: ["p8", "p9"], preview: "A small library opened." },
  ],
  references: [
    { kind: "scoring", label: "評分原則", id: 73, title: "115 示範英文_非選評分原則" },
    { kind: "answers", label: "答案", id: 74, title: "115 示範英文_答案" },
  ],
};

const referenceFile = (id: number, text: string): MaterialDetail => ({
  id,
  kind: "document",
  origin: "upload",
  title: `參考檔 ${id}`,
  source_note: "",
  url: null,
  filename: "key.pdf",
  content_type: "application/pdf",
  size_bytes: 1024,
  sha256: null,
  has_file: true,
  text_status: "ready",
  text_truncated: false,
  page_count: 1,
  paragraph_count: 1,
  word_count: 6,
  revision: 1,
  created_at: "2026-11-14T08:00:00Z",
  updated_at: "2026-11-14T08:00:00Z",
  lessons: [],
  worksheet_count: 0,
  annotation_count: 0,
  scope: "platform",
  looks_like_worksheet: false,
  purpose: "material",
  category: "",
  tags: [],
  ocr: NO_OCR,
  text_source: "file",
  text,
  paragraphs: [{ id: "k1", no: 1, text }],
});

const materialExam: MaterialExam = { section: READING, references: exam.references };

const referenceRoutes = {
  "GET /api/materials/73": referenceFile(73, "Give one point for each clear idea."),
  "GET /api/materials/73/annotations": [],
  "GET /api/materials/74": referenceFile(74, "1. B 2. C"),
  "GET /api/materials/74/annotations": [],
};

/** The whole paper as the library has it: 大題 p8–p9 (as `exam` says) among the rest. */
const wholePaper: MaterialDetail = {
  ...referenceFile(61, ""),
  title: PAPER,
  paragraphs: [
    { id: "p2", no: 2, text: "1. The baker ______ early." },
    { id: "p8", no: 8, text: "A small library opened." },
    { id: "p9", no: 9, text: "9. When did it open?" },
  ],
};

const session = (overrides: Partial<PrepSession> = {}) =>
  prepSession([], {
    id: 7,
    title: PAPER,
    material: { id: 61, title: PAPER },
    material_paragraphs: 12,
    material_selected: 2,
    material_exam: materialExam,
    options: { paragraph_ids: ["p8", "p9"] },
    ...overrides,
  });

function routes(extra: Record<string, unknown> = {}) {
  return {
    ...baseRoutes(),
    [`GET ${MATERIALS}`]: materialBrowse([paper]),
    "GET /api/materials/61/exam": exam,
    [`POST ${SESSIONS}`]: session(),
    [`GET ${SESSIONS}/7`]: session(),
    ...extra,
  };
}

type User = ReturnType<typeof userEvent.setup>;

/** 選大題 on the paper's card, then one row of the dialog; lands on the first question. */
async function useFromReference(user: User, row: RegExp) {
  await user.click(await screen.findByRole("button", { name: `選大題「${PAPER}」` }));
  const dialog = within(await screen.findByRole("dialog", { name: "選大題" }));
  await user.click(await dialog.findByRole("radio", { name: row }));
  await user.click(dialog.getByRole("button", { name: "用這個大題" }));
  await screen.findByRole("heading", { name: HOME, level: 2 });
}

const entry = (name: string) => screen.getByRole("button", { name });
const decided = () => screen.getByRole("list", { name: "已經決定的" });

describe("平台教材 lists exam papers", () => {
  it("asks area=papers, names 考試說明 參考試卷 and offers 選大題 instead of 用這篇出題", async () => {
    const api = mockApi(
      routes({
        [`GET ${MATERIALS}`]: materialBrowse([paper, sample], {
          facets: { all: 2, categories: [{ key: "考試說明", count: 1 }], tags: [], file_types: [] },
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/reference");
    const made = within(await screen.findByRole("article", { name: sample.title }));
    expect(queryOf(api.callsTo("GET", MATERIALS)[0]!)).toEqual({ area: "papers" });
    expect(screen.getByText("歷屆學測、統測英文試題。選一個大題，就能拿來備課。")).toBeInTheDocument();
    expect(made.getByText("參考試卷", { selector: ".lib-card-category" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /用這篇出題/ })).not.toBeInTheDocument();
    // The value sent stays 考試說明.
    await user.click(within(screen.getByRole("group", { name: "分類" })).getByRole("button", { name: "參考試卷 1" }));
    await waitFor(() => expect(queryOf(api.callsTo("GET", MATERIALS).at(-1)!)).toMatchObject({ category: "考試說明" }));
  });

  it("the dialog takes the first 大題 first; the choice is said above the first question, changed and dropped", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/reference");
    await user.click(await screen.findByRole("button", { name: `選大題「${PAPER}」` }));
    const dialog = within(await screen.findByRole("dialog", { name: "選大題" }));
    await waitFor(() => expect(dialog.getByRole("radio", { name: /詞彙題/ })).toHaveFocus());
    expect(dialog.getByRole("radio", { name: /詞彙題/ })).toBeChecked();
    await user.click(dialog.getByRole("radio", { name: /閱讀測驗/ }));
    await user.click(dialog.getByRole("button", { name: "用這個大題" }));

    expect(await screen.findByRole("heading", { name: HOME, level: 2 })).toHaveFocus();
    expect(router.state.location.pathname).toBe("/");
    const line = screen.getByText(/^已選：/);
    expect(line).toHaveTextContent(`已選：${PAPER}｜${READING}`);

    await user.click(screen.getByRole("button", { name: "改大題" }));
    const again = within(await screen.findByRole("dialog", { name: "選大題" }));
    await user.click(await again.findByRole("button", { name: "整份試題都用" }));
    expect(screen.getByText(/^已選：/)).toHaveTextContent(`${PAPER}｜整份試題`);

    await user.click(screen.getByRole("button", { name: "不用這份" }));
    expect(screen.queryByText(/^已選：/)).not.toBeInTheDocument();
  });

  it("a paper without 大題 can still be used whole", async () => {
    mockApi(routes({ "GET /api/materials/61/exam": { sections: [], references: [] } }));
    const user = userEvent.setup();
    renderApp("/reference");
    await user.click(await screen.findByRole("button", { name: `選大題「${PAPER}」` }));
    const dialog = within(await screen.findByRole("dialog", { name: "選大題" }));
    expect(await dialog.findByText(/這份試題分不出大題/)).toBeInTheDocument();
    expect(dialog.queryByRole("button", { name: "用這個大題" })).not.toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "整份試題都用" }));
    expect(await screen.findByText(/^已選：/)).toHaveTextContent("整份試題");
  });
});

describe("the chosen 大題 goes into each of the four entries", () => {
  it.each([
    [/詞彙題/, ["p2", "p3"], WORDS],
    [/閱讀測驗/, ["p8", "p9"], READING],
  ])("Manna 幫我設計 sends the paragraphs of %s", async (row, sent, label) => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/reference");
    await useFromReference(user, row);
    await user.click(entry("Manna 幫我設計"));
    // Article and 大題 are answered, and the paper is not asked about as a worksheet sample.
    expect(await screen.findByRole("heading", { name: "這次要做哪一種？" })).toBeInTheDocument();
    expect(decided()).toHaveTextContent(`大題${label}`);
    await user.click(screen.getByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "邊讀邊做" }));
    await user.click(await screen.findByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ material_id: 61, options: { paragraph_ids: sent } });
  });

  it("照我的範本設計 still asks for the 範本, then sends them", async () => {
    const api = mockApi(
      routes({ "GET /api/browse/templates": templateBrowse([templateCard({ id: 21, title: "示範版型", scope: "platform" })]) }),
    );
    const user = userEvent.setup();
    const { router } = renderApp("/reference");
    await useFromReference(user, /閱讀測驗/);
    await user.click(entry("照我的範本設計"));
    // The 範本 comes first: the 大題 is seen to be kept meanwhile, then has its own row.
    const kept = `課文已選好：${PAPER}｜${READING}`;
    expect(await screen.findByText(kept)).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "從範本挑選" }));
    await user.click(await screen.findByRole("button", { name: "選用「示範版型」" }));
    expect(await screen.findByRole("button", { name: "開始產生" })).toBeInTheDocument();
    expect(screen.queryByText(kept)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ material_id: 61, options: { paragraph_ids: ["p8", "p9"] } });
  });

  it("我想逐步設計 puts them into step 1", async () => {
    const api = mockApi(
      routes({
        "GET /api/units": [],
        "POST /api/units": { ...unit, id: 9 },
        "POST /api/units/9/lessons": { id: 40, unit_id: 9, title: "第 1 課" },
        "PUT /api/lessons/40/sop/material": {},
      }),
    );
    const user = userEvent.setup();
    const { router } = renderApp("/reference");
    await useFromReference(user, /閱讀測驗/);
    await user.click(entry("我想逐步設計"));
    expect(await screen.findByRole("list", { name: "已經決定的" })).toHaveTextContent(`大題${READING}`);
    expect(screen.getByRole("textbox", { name: "課例名稱" })).toHaveValue(`${PAPER} 閱讀測驗`);
    await user.click(await screen.findByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/40"));
    expect(api.lastBody("PUT", "/api/lessons/40/sop/material")).toEqual({ material_id: 61, paragraph_ids: ["p8", "p9"] });
  });

  it("幫我檢核初稿 still asks for the 初稿, then sends them", async () => {
    const api = mockApi(routes({ "POST /api/draft-reviews": { id: 7 }, "POST /api/draft-reviews/7/checks": { id: 1 } }));
    const user = userEvent.setup();
    const { router } = renderApp("/reference");
    await useFromReference(user, /閱讀測驗/);
    await user.click(entry("幫我檢核初稿"));
    expect(await screen.findByText(`課文已選好：${PAPER}｜${READING}`)).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "貼上初稿" }));
    const paste = within(screen.getByRole("dialog", { name: "貼上初稿" }));
    await user.type(paste.getByRole("textbox", { name: "初稿文字" }), "1. Why did the library open?");
    await user.click(paste.getByRole("button", { name: "用這份初稿" }));
    await user.click(await screen.findByRole("button", { name: "開始檢核" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/draft-reviews/7"));
    expect(api.lastBody("POST", "/api/draft-reviews")).toMatchObject({ material_id: 61, paragraph_ids: ["p8", "p9"] });
  });
});

describe("a paper chosen inside the chat", () => {
  it("asks the 大題 in the picker, and 改 on the row asks again", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await user.click(await screen.findByRole("button", { name: "從教材挑選" }));
    const picker = within(await screen.findByRole("dialog", { name: "從教材挑選" }));
    await user.click(picker.getByRole("tab", { name: "平台教材" }));
    await user.click(await picker.findByRole("button", { name: `選用「${PAPER}」` }));
    expect(queryOf(api.callsTo("GET", MATERIALS).at(-1)!)).toEqual({ area: "papers" });
    expect(await picker.findByRole("radio", { name: /詞彙題/ })).toHaveFocus();

    // Escape goes back to the list, not out of the dialog.
    await user.keyboard("{Escape}");
    await waitFor(() => expect(picker.getByRole("button", { name: `選用「${PAPER}」` })).toHaveFocus());
    await user.click(picker.getByRole("button", { name: `選用「${PAPER}」` }));
    await user.click(await picker.findByRole("radio", { name: /閱讀測驗/ }));
    await user.click(picker.getByRole("button", { name: "用這個大題" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(decided()).toHaveTextContent(`大題${READING}`);

    await user.click(within(decided()).getByRole("button", { name: "改大題" }));
    const card = within(screen.getByRole("region", { name: "要用哪一個大題？" }));
    expect(card.getByRole("button", { name: "只選要用的段落" })).toBeInTheDocument();
    await user.click(card.getByRole("button", { name: "選大題" }));
    const dialog = within(await screen.findByRole("dialog", { name: "選大題" }));
    await user.click(await dialog.findByRole("button", { name: "用這個大題" }));
    expect(decided()).toHaveTextContent(`大題${WORDS}`);

    await user.click(within(decided()).getByRole("button", { name: "改大題" }));
    await user.click(screen.getByRole("button", { name: "整份試題都用" }));
    expect(decided()).toHaveTextContent("大題整份試題");
  });

  it("/create sends the 大題 with the objective drafts and the conversation", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/create/comprehension");
    await user.click(await screen.findByRole("button", { name: "從教材挑選" }));
    const picker = within(await screen.findByRole("dialog", { name: "從教材挑選" }));
    await user.click(picker.getByRole("tab", { name: "平台教材" }));
    await user.click(await picker.findByRole("button", { name: `選用「${PAPER}」` }));
    await user.click(await picker.findByRole("button", { name: "用這個大題" }));
    expect(screen.getByText(`· ${WORDS}`)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", "/api/objective-drafts")).toMatchObject({ paragraph_ids: ["p2", "p3"] });
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ options: { paragraph_ids: ["p2", "p3"] } });
  });
});

describe("the design screens", () => {
  it("the conversation says the 大題 and opens a reference without losing what was typed", async () => {
    mockApi(routes(referenceRoutes));
    const user = userEvent.setup();
    renderApp("/prep/7");
    await screen.findByRole("heading", { name: PAPER, level: 1 });
    expect(screen.getByText(`｜${READING}`)).toBeInTheDocument();
    expect(screen.queryByText(/只用其中/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "改選段落" })).toBeInTheDocument();
    const box = screen.getAllByRole("textbox").at(-1)!;
    await user.type(box, "題目少一點");

    const button = screen.getByRole("button", { name: "評分原則「115 示範英文_非選評分原則」" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    await user.click(button);
    const panel = within(await screen.findByRole("complementary", { name: "評分原則" }));
    expect(await panel.findByText("Give one point for each clear idea.")).toBeInTheDocument();
    expect(button).toHaveAttribute("aria-expanded", "true");
    await user.click(panel.getByRole("button", { name: "關閉" }));
    expect(screen.queryByRole("complementary", { name: "評分原則" })).not.toBeInTheDocument();
    expect(button).toHaveFocus();
    expect(box).toHaveValue("題目少一點");

    // Pressing it again closes it too.
    await user.click(button);
    await user.click(button);
    expect(screen.queryByRole("complementary", { name: "評分原則" })).not.toBeInTheDocument();
  });

  it("回上一步 and 用同一篇 keep the paper and its 大題", () => {
    const made = session();
    for (const draft of [draftFromSession(made), sameArticleDraft(made, made.material!, "vocabulary")]) {
      expect(draft.choice?.picked).toMatchObject({ id: 61, exam_paper: true });
      expect(draft).toMatchObject({ selection: ["p8", "p9"], selectionLabel: READING });
    }
  });

  it("no references, no row", async () => {
    mockApi(routes({ [`GET ${SESSIONS}/7`]: session({ material_exam: { section: null, references: [] } }) }));
    renderApp("/prep/7");
    await screen.findByRole("heading", { name: PAPER, level: 1 });
    expect(screen.queryByText("參考資料：")).not.toBeInTheDocument();
    expect(screen.getByText(/只用其中 2 段（共 12 段）/)).toBeInTheDocument();
  });

  it("教材 shows the 大題 in use, not the whole paper, numbered as Manna reads it", async () => {
    mockApi(
      routes({ "GET /api/materials/61": wholePaper, "GET /api/materials/61/annotations": [] }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await screen.findByRole("button", { name: PAPER }));
    const viewer = within(await screen.findByRole("complementary", { name: "教材" }));
    expect((await viewer.findByText("A small library opened.")).closest("p")).toHaveAttribute("data-n", "1");
    expect(viewer.getByText("9. When did it open?")).toBeInTheDocument();
    expect(viewer.queryByText(/The baker/)).not.toBeInTheDocument();
  });

  it("the worksheet's 課文 line says the 大題", async () => {
    const base = worksheetState();
    mockWorksheetApi(
      routes({
        "GET /api/worksheets/11": worksheetState({
          material: {
            ...base.material,
            title: PAPER,
            paragraphs: [{ id: "p8", text: "A small library opened." }],
            source: { ...base.material.source, material_id: 61, selected_ids: ["p8", "p9"], total_paragraphs: 12 },
          },
          material_exam: materialExam,
        }),
        "GET /api/materials/61": wholePaper,
        "GET /api/materials/61/annotations": [],
      }),
    );
    const user = userEvent.setup();
    renderApp("/worksheets/11");
    await user.click(await screen.findByRole("button", { name: "課文" }));
    expect(await screen.findByText(`教材：${PAPER}｜${READING}`, { exact: false })).toBeInTheDocument();
    expect(await screen.findByText("9. When did it open?")).toBeInTheDocument();
    expect(screen.queryByText(/The baker/)).not.toBeInTheDocument();
    // The session's own answer had none: the worksheet's fills the row.
    expect(screen.getByRole("button", { name: /^答案「/ })).toBeInTheDocument();
  });

  it("the lesson page shows references in 對照教材's place, one at a time", async () => {
    const material = {
      id: 61,
      version_no: 1,
      title: PAPER,
      source_note: "",
      text: "A small library opened.",
      paragraphs: [{ id: "p8", no: 1, text: "A small library opened." }],
      word_count: 4,
      created_at: "2026-11-14T08:00:00Z",
      origin: "upload" as const,
      selected: 2,
      total_paragraphs: 12,
    };
    window.sessionStorage.clear();
    mockApi({
      ...baseRoutes(),
      "GET /api/lessons/7": lessonDetail({ latest_version: null, versions_count: 0 }),
      "GET /api/units/1/core": { id: 1, unit_id: 1, focuses: [] },
      "GET /api/lessons/7/runs": [],
      "GET /api/lessons/7/sop": lessonSop({ version_no: 1, material, material_exam: materialExam }),
      "GET /api/materials/61/annotations": [],
      ...referenceRoutes,
    });
    const user = userEvent.setup();
    renderApp("/lessons/7");
    expect(await screen.findByText(`教材：${PAPER}｜${READING}`)).toBeInTheDocument();
    const answers = screen.getByRole("button", { name: "答案「115 示範英文_答案」" });
    await user.click(answers);
    expect(await screen.findByRole("complementary", { name: "答案" })).toBeInTheDocument();

    // Step 2 has 對照教材: opening it closes the reference, and the other way round.
    await user.click(screen.getByRole("button", { name: /^下一步/ }));
    await user.click(screen.getByRole("button", { name: "對照教材" }));
    expect(screen.getByRole("complementary", { name: "教材" })).toBeInTheDocument();
    expect(screen.queryByRole("complementary", { name: "答案" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "答案「115 示範英文_答案」" }));
    expect(screen.queryByRole("complementary", { name: "教材" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "關閉" }));
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
  });

  it("the draft review says the 大題 beside the passage and opens its references", async () => {
    const review: DraftReview = {
      id: 7,
      title: "Library worksheet",
      passage_title: PAPER,
      material_exam: materialExam,
      unit_id: null,
      source_material_id: null,
      version_no: 1,
      worksheet_id: null,
      blocks: [{ text: "1. Why did it open?", page: null }],
      versions: [{ version_no: 1, created_at: "2026-11-14T08:00:00Z" }],
      checks: [],
      check: null,
      decisions: [],
      items: [],
    };
    mockApi({ ...baseRoutes(), "GET /api/draft-reviews/7": review, ...referenceRoutes });
    const user = userEvent.setup();
    renderApp("/draft-reviews/7");
    expect(await screen.findByText(`課文：${PAPER}｜${READING}`)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "答案「115 示範英文_答案」" }));
    const panel = within(await screen.findByRole("complementary", { name: "答案" }));
    expect(await panel.findByText("1. B 2. C")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "答案「115 示範英文_答案」" })).toHaveFocus();
  });
});
