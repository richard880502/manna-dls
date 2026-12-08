// 照我的學習單做 (mimic-contract, "Frontend"): the tool at /create/mimic (first in the sidebar and on
// the home page) with its sample card (上傳學習單 here, or 從範本挑選: 平台範本 | 我的範本 | 我的收藏), the lesson text, the
// settings and the sticky bar; the notice when a worksheet lands in the article slot (on any create
// page, and on /start/worksheet, where 把它當範本 goes to /start/mimic with it as the 範本); the
// /start/mimic card page (要照哪一份學習單的樣式？ then 這節課的課文是哪一篇？ then 可以開始了) with its
// 「已經決定的」 rows; the 完整學習單 link; and the session page while Manna reads the teacher's
// worksheet, once it is done, and when reading failed.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type {
  Material,
  CommunityCard,
  MaterialDetail,
  MaterialLibrary,
  PrepSession,
  PrepTurn,
  WorksheetState,
  WsSheet,
  WsTemplateSummary,
  WsTemplateDetail,
} from "../api/types";
import { UNIT_PICK_LABEL } from "../components/home/UnitPick";
import { NO_TEXT_LINE } from "../components/material/MaterialChooser";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { EXEMPLAR_TEXT } from "../lib/create";
import { prepConfig } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { worksheetContent, worksheetState, wsSheet } from "../test/fixtures/worksheet";
import {
  NO_OCR, baseRoutes,
  cardOf,
  emptyLibrary,
  materialBrowse,
  mockApi,
  renderApp,
  schoolClass,
  signIn,
  templateBrowse,
  templateCard,
} from "../test/mockApi";

const SESSIONS = "/api/prep-sessions";
const S7 = `${SESSIONS}/7`;
const NOTICE = "這份看起來是一份學習單。要照它的樣式為新課文出題嗎？";
// The card pages: one question at a time, each card a region named by its question.
const ARTICLE_Q = "這次要用哪一篇文章？";
const SAMPLE_Q = "要照哪一份學習單的樣式？";
const LESSON_Q = "這節課的課文是哪一篇？";
const LAST_Q = "可以開始了";
const DECIDED = "已經決定的";
const SAMPLE_LINE = "Manna 會讀這份學習單的題型、順序和作答方式，新的學習單照同樣的樣式出題。第一次約需 20 秒。";
const READING = "Manna 正在讀你的學習單設計…（約 20 秒）";

beforeEach(() => {
  signIn();
  prepConfig.pollMs = 20;
  worksheetConfig.pollMs = 20;
});

// ---------------------------------------------------------------- fixtures (all made up)

const material = (overrides: Partial<Material> = {}): Material => ({
  scope: "personal",
  purpose: "material",
  category: "",
  tags: [],
  ocr: NO_OCR,
  text_source: "file",
  id: 5,
  kind: "document",
  origin: "upload",
  title: "The Umbrella Stand",
  source_note: "",
  url: null,
  filename: "umbrella.docx",
  content_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  size_bytes: 2048,
  sha256: "ab".repeat(32),
  has_file: true,
  text_status: "ready",
  text_truncated: false,
  page_count: 1,
  paragraph_count: 4,
  word_count: 300,
  revision: 1,
  created_at: "2026-11-14T08:00:00Z",
  updated_at: "2026-11-14T08:00:00Z",
  lessons: [],
  worksheet_count: 0,
  annotation_count: 0,
  looks_like_worksheet: false,
  ...overrides,
});

/** A worksheet sample: lots of numbered lines and blanks. */
const sampleMaterial = (overrides: Partial<Material> = {}) =>
  material({ id: 4, title: "L2 學習單", filename: "l2.docx", paragraph_count: 147, looks_like_worksheet: true, ...overrides });

const detail = (m: Material): MaterialDetail => ({
  ...m,
  text: "Name ____ Class ____\n1. ____",
  paragraphs: [{ id: "p1", no: 1, text: "Name ____ Class ____" }],
});

const library = (materials: Material[]): MaterialLibrary => ({ ...emptyLibrary(), materials });

const template = (overrides: Partial<WsTemplateSummary> = {}): WsTemplateSummary => ({
  scope: "personal",
  category: "",
  tags: [],
  id: 9,
  title: "L2 學習單版型",
  status: "ready",
  section_count: 3,
  source_material: { id: 4, title: "L2 學習單" },
  version_no: 1,
  updated_at: "2026-11-14T08:00:00Z",
  ...overrides,
});

const created: PrepSession = prepSession([], {
  id: 7,
  title: "Why Bees Matter",
  updated_at: "2026-11-16T08:00:00Z",
  created_at: "2026-11-16T08:00:00Z",
});

function routes(extra: Record<string, unknown> = {}) {
  return {
    ...baseRoutes(),
    "GET /api/classes": [schoolClass({ id: 3, name: "高一 3 班" })],
    "GET /api/materials": library([sampleMaterial(), material(), material({ id: 8, title: "掃描檔", text_status: "no_text" })]),
    "GET /api/worksheet-templates": {
      templates: [template(), template({ id: 10, title: "還在讀的版型", status: "extracting", section_count: 0 })],
    },
    // 從教材挑選 and 從範本挑選 (the same cards in both tabs unless a test says otherwise).
    "GET /api/browse/materials": materialBrowse(
      [sampleMaterial(), material(), material({ id: 8, title: "掃描檔", text_status: "no_text" })].map((m) => cardOf(m)),
    ),
    "GET /api/browse/templates": templateBrowse([
      templateCard({ id: 9, title: "L2 學習單版型", section_count: 3 }),
      templateCard({ id: 10, title: "還在讀的版型", status: "extracting", section_count: 0, section_titles: [] }),
    ]),
    [`POST ${SESSIONS}`]: created,
    [`GET ${S7}`]: created,
    ...extra,
  };
}

const heading = () => screen.getByRole("heading", { level: 1 });
const summaryText = () => (document.querySelector(".create-summary") as HTMLElement).textContent;
const generate = () => screen.getByRole("button", { name: "產生" });
const sampleCard = () => within(screen.getByRole("region", { name: "你的學習單範本" }));
const lessonCard = () => within(screen.getByRole("region", { name: "這節課的課文" }));
/** 從範本挑選 on the mimic page: the picker, open. */
async function pickTemplate(user: ReturnType<typeof userEvent.setup>) {
  await user.click(sampleCard().getByRole("button", { name: "從範本挑選" }));
  return within(await screen.findByRole("dialog", { name: "從範本挑選" }));
}
const notice = () => screen.queryByRole("group", { name: NOTICE });

async function openMimic(path = "/create/mimic") {
  const rendered = renderApp(path);
  await waitFor(() => expect(heading()).toHaveTextContent("照我的學習單做"));
  return rendered;
}

// ---------------------------------------------------------------- where it is

describe("照我的學習單做: where it is", () => {
  it("is the second card on the home page, not a sidebar link; 更多設定 opens its page", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: "今天想準備什麼？", level:2 });
    const nav = within(screen.getByRole("navigation", { name: "主要導覽" }));
    expect(nav.queryByRole("link", { name: "照我的學習單做" })).not.toBeInTheDocument();

    // The four cards are links, in this order; nothing is chosen on the home page.
    expect(screen.queryByRole("radiogroup", { name: "要做什麼" })).not.toBeInTheDocument();
    const cards = screen.getAllByRole("link", {
      name: /^(Manna 幫我設計|照我的範本設計|我想逐步設計|幫我檢核初稿)$/,
    });
    expect(cards.map((a) => a.getAttribute("href"))).toEqual([
      "/start/worksheet",
      "/start/mimic",
      "/start/stepwise",
      "/draft-reviews",
    ]);
    expect(cards[1]).toHaveTextContent("用以前的版面");

    await user.click(cards[1]!);
    await screen.findByRole("region", { name: SAMPLE_Q });
    expect(router.state.location.pathname).toBe("/start/mimic");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("照我的範本設計");

    // 更多設定 lives in 「可以開始了」, which waits for the 範本 and the 課文.
    expect(screen.queryByRole("link", { name: /更多設定/ })).not.toBeInTheDocument();
    await pickSample(user);
    await attachLessonText(user, "The Umbrella Stand");
    await user.click(screen.getByRole("link", { name: /更多設定/ }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/create/mimic"));
    expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent("照我的學習單做");
  });

  it("has three cards: the sample, the lesson text, and 設定 with only 班級／程度 and the two objectives", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    await openMimic();
    // No 「來做一份」 before this tool's name; the switcher lists it first.
    expect(heading().textContent).toBe("照我的學習單做");
    expect(screen.getByText("上傳你以前的學習單，Manna 照它的樣式為新課文出題。")).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent)).toEqual([
      "你的學習單範本",
      "這節課的課文",
      "設定",
    ]);
    expect(sampleCard().getByText(SAMPLE_LINE)).toBeInTheDocument();
    // The privacy reminder is said once, with the sample (where the upload form is).
    expect(await sampleCard().findByRole("form", { name: "上傳檔案" })).toBeInTheDocument();
    expect(screen.getAllByText(/請不要上傳學生作業/)).toHaveLength(1);
    expect(sampleCard().getByText(/請不要上傳學生作業/)).toBeInTheDocument();
    expect(lessonCard().getByRole("button", { name: "用範例試試" })).toBeInTheDocument();
    expect(lessonCard().getByRole("button", { name: "上傳檔案" })).toBeInTheDocument();
    expect(lessonCard().getByRole("button", { name: "從教材挑選" })).toBeInTheDocument();

    const settings = within(screen.getByRole("region", { name: "設定" }));
    expect(settings.getByRole("combobox", { name: "班級／程度" })).toBeInTheDocument();
    expect(settings.getByRole("textbox", { name: "內容目標（選填）" })).toBeInTheDocument();
    expect(settings.getByRole("textbox", { name: "語言目標（選填）" })).toBeInTheDocument();
    for (const gone of ["認知層次（Bloom）", "題數", "題型"]) {
      expect(screen.queryByRole("group", { name: gone })).not.toBeInTheDocument();
    }
    expect(screen.queryByRole("combobox", { name: "版型" })).not.toBeInTheDocument();

    await user.click(within(heading()).getByRole("button", { name: "照我的學習單做" }));
    expect(
      within(screen.getByRole("group", { name: "換一種" }))
        .getAllByRole("link")
        .map((a) => a.textContent),
    ).toEqual(["照我的學習單做", "閱讀理解題", "差異化學習單", "課堂活動", "教學套件", "完整學習單"]);
  });

  it("完整學習單 keeps its 版型 select and links to 照我的學習單做, keeping what was filled in", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/create/worksheet");
    await waitFor(() => expect(heading()).toHaveTextContent("來做一份 完整學習單"));
    expect(await screen.findByRole("combobox", { name: "版型" })).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: "文章或主題" }), "Bees are busy.");
    const link = screen.getByRole("link", { name: "或上傳你的學習單範本" });
    expect(link).toHaveAttribute("href", "/create/mimic");
    await user.click(link);
    await waitFor(() => expect(router.state.location.pathname).toBe("/create/mimic"));
    expect(lessonCard().getByRole("textbox", { name: "這節課的課文" })).toHaveValue("Bees are busy.");
  });

  it("完整學習單 without templates still links to 照我的學習單做", async () => {
    mockApi(routes({ "GET /api/worksheet-templates": { templates: [] } }));
    renderApp("/create/worksheet");
    expect(await screen.findByRole("link", { name: "或上傳你的學習單範本" })).toHaveAttribute("href", "/create/mimic");
  });
});

// ---------------------------------------------------------------- the three ways to a sample

describe("照我的學習單做: the sample and the request", () => {
  it("上傳學習單 is right here (as a worksheet sample); 產生 waits for a sample, then for the text; the upload goes as template_material_id", async () => {
    const api = mockApi(
      routes({ "POST /api/materials/upload": detail(sampleMaterial({ id: 6, title: "期中學習單" })) }),
    );
    const user = userEvent.setup({ applyAccept: false });
    const { router } = await openMimic();

    // 從範本挑選 opens the picker; the upload form is in the card already.
    expect(sampleCard().getByRole("button", { name: "從範本挑選" })).toHaveAttribute("aria-haspopup", "dialog");
    expect(sampleCard().getByRole("region", { name: "上傳學習單" })).toBeInTheDocument();
    expect(generate()).toBeDisabled();
    expect(summaryText()).toBe("先放你的學習單範本");
    expect(generate()).toHaveAccessibleDescription("先放你的學習單範本");

    // The upload form is right here.
    const form = within(await sampleCard().findByRole("form", { name: "上傳檔案" }));
    await user.upload(form.getByLabelText("選擇檔案"), new File(["PK"], "midterm.docx"));
    await user.click(form.getByRole("button", { name: "上傳" }));
    expect(await sampleCard().findByRole("button", { name: "移除「期中學習單」" })).toBeInTheDocument();
    expect(sampleCard().queryByRole("button", { name: "從範本挑選" })).not.toBeInTheDocument();
    // A worksheet sample: it stays out of 我的教材.
    const upload = api.fetchMock.mock.calls.find(([url]) => String(url) === "/api/materials/upload");
    const sent = upload?.[1]?.body as FormData;
    expect(sent.get("purpose")).toBe("worksheet_sample");
    expect(generate()).toBeDisabled();
    expect(summaryText()).toBe("照「期中學習單」的樣式，先放這節課的課文");

    await user.click(lessonCard().getByRole("button", { name: "用範例試試" }));
    expect(lessonCard().getByRole("textbox", { name: "這節課的課文" })).toHaveValue(EXEMPLAR_TEXT);
    expect(summaryText()).toBe("照「期中學習單」的樣式");
    expect(generate()).toBeEnabled();

    await user.selectOptions(screen.getByRole("combobox", { name: "班級／程度" }), "高一 3 班");
    await user.type(screen.getByRole("textbox", { name: "內容目標（選填）" }), "學生能說出蜜蜂的重要");
    await user.click(generate());
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "create",
      kind: "worksheet",
      request: "學習單",
      material: { title: "", text: EXEMPLAR_TEXT },
      class_id: 3,
      template_material_id: 6,
      options: { content_objective: "學生能說出蜜蜂的重要" },
    });
  });

  it("從範本挑選 opens 平台範本 | 我的範本 | 我的收藏; a ready template's chip shows the title, the sections and 看版型內容; it goes as template_id", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    await openMimic();
    const dialog = await pickTemplate(user);
    expect(dialog.getAllByRole("tab").map((t) => [t.textContent, t.getAttribute("aria-selected")])).toEqual([
      ["平台範本", "true"],
      ["我的範本", "false"],
      ["我的收藏", "false"],
    ]);
    await user.click(dialog.getByRole("tab", { name: "我的範本" }));
    await waitFor(() =>
      expect(api.calls.filter((c) => c.path === "/api/browse/templates").map((c) => c.url)).toEqual([
        "/api/browse/templates?area=platform",
        "/api/browse/templates?area=mine",
      ]),
    );
    // Only ready templates can be used.
    expect(await dialog.findByRole("button", { name: "選用「還在讀的版型」" })).toBeDisabled();
    await user.click(dialog.getByRole("button", { name: "選用「L2 學習單版型」" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    const chip = sampleCard().getByRole("status");
    expect(chip).toHaveTextContent("L2 學習單版型· 3 區");
    const view = sampleCard().getByRole("link", { name: "看版型內容" });
    expect(view).toHaveAttribute("href", "/templates/9");
    expect(view).toHaveAttribute("target", "_blank");
    expect(summaryText()).toBe("照「L2 學習單版型」的樣式，先放這節課的課文");

    await user.type(lessonCard().getByRole("textbox", { name: "這節課的課文" }), "Bees are busy.");
    expect(summaryText()).toBe("照「L2 學習單版型」的樣式");
    await user.click(generate());
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "create",
      kind: "worksheet",
      request: "學習單",
      material: { title: "", text: "Bees are busy." },
      template_id: 9,
    });
  });

  it("removing the sample brings 從範本挑選 and the upload back", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    await openMimic();
    const dialog = await pickTemplate(user);
    await user.click(await dialog.findByRole("button", { name: "選用「L2 學習單版型」" }));
    await user.click(sampleCard().getByRole("button", { name: "移除「L2 學習單版型」" }));
    expect(sampleCard().getByRole("button", { name: "從範本挑選" })).toBeInTheDocument();
    expect(sampleCard().getByRole("region", { name: "上傳學習單" })).toBeInTheDocument();
    expect(generate()).toBeDisabled();
    expect(summaryText()).toBe("先放你的學習單範本");
  });

  it("從教材挑選 offers the lesson text (materials without text cannot be chosen); it goes as material_id beside the template_id", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    await openMimic();
    await user.click(await (await pickTemplate(user)).findByRole("button", { name: "選用「L2 學習單版型」" }));

    await user.click(lessonCard().getByRole("button", { name: "從教材挑選" }));
    const dialog = within(await screen.findByRole("dialog", { name: "從教材挑選" }));
    expect(await dialog.findByRole("button", { name: "選用「掃描檔」" })).toBeDisabled();
    await user.click(dialog.getByRole("button", { name: "選用「The Umbrella Stand」" }));
    expect(lessonCard().getByRole("button", { name: "移除「The Umbrella Stand」" })).toBeInTheDocument();
    expect(summaryText()).toBe("照「L2 學習單版型」的樣式");

    await user.click(generate());
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "create",
      kind: "worksheet",
      request: "學習單",
      material_id: 5,
      template_id: 9,
    });
  });

  it("?sample=<id> reads that material and makes it the sample; one without text says so", async () => {
    const api = mockApi(
      routes({
        "GET /api/materials/4": detail(sampleMaterial()),
        "GET /api/materials/8": detail(material({ id: 8, title: "掃描檔", text_status: "no_text" })),
      }),
    );
    const { router } = await openMimic("/create/mimic?sample=4");
    expect(await sampleCard().findByRole("button", { name: "移除「L2 學習單」" })).toBeInTheDocument();
    await waitFor(() => expect(router.state.location.search).toBe(""));
    expect(router.state.location.pathname).toBe("/create/mimic");
    expect(api.callsTo("GET", "/api/materials/4")).toHaveLength(1);

    await router.navigate("/create/mimic?sample=8");
    expect(await sampleCard().findByText(NO_TEXT_LINE)).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------- the notice

describe("a worksheet in the article slot", () => {
  it("on a create page: 照這份的樣式做 opens 照我的學習單做 with it as the sample, keeping the objective and class", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/create/comprehension");
    await waitFor(() => expect(heading()).toHaveTextContent("來做一份 閱讀理解題"));
    await user.type(screen.getByRole("textbox", { name: "內容目標（選填）" }), "學生能分析作者的論點");
    await user.selectOptions(screen.getByRole("combobox", { name: "班級／程度" }), "高一 3 班");
    await user.selectOptions(await screen.findByRole("combobox", { name: UNIT_PICK_LABEL }), "1");

    // A material without the mark shows no notice.
    await user.click(screen.getByRole("button", { name: "從教材挑選" }));
    await user.click(await screen.findByRole("button", { name: "選用「The Umbrella Stand」" }));
    expect(notice()).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "移除「The Umbrella Stand」" }));

    await user.click(screen.getByRole("button", { name: "從教材挑選" }));
    await user.click(await screen.findByRole("button", { name: "選用「L2 學習單」" }));
    const box = within(notice()!);
    // It never blocks generating with it as the article.
    expect(generate()).toBeEnabled();
    await user.click(box.getByRole("button", { name: "照這份的樣式做" }));

    await waitFor(() => expect(router.state.location.pathname).toBe("/create/mimic"));
    await waitFor(() => expect(router.state.location.search).toBe(""));
    expect(heading()).toHaveTextContent("照我的學習單做");
    expect(sampleCard().getByRole("button", { name: "移除「L2 學習單」" })).toBeInTheDocument();
    // It left the article slot; the objective and the class came along.
    expect(lessonCard().getByRole("textbox", { name: "這節課的課文" })).toHaveValue("");
    expect(lessonCard().queryByRole("button", { name: /^移除/ })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "內容目標（選填）" })).toHaveValue("學生能分析作者的論點");
    expect(screen.getByRole("combobox", { name: "班級／程度" })).toHaveDisplayValue("高一 3 班");
    expect(screen.getByRole("combobox", { name: UNIT_PICK_LABEL })).toHaveValue("1");
    expect(notice()).not.toBeInTheDocument();
    // The title came along: nothing more was asked for.
    expect(api.callsTo("GET", "/api/materials/4")).toHaveLength(0);

    await user.click(lessonCard().getByRole("button", { name: "用範例試試" }));
    await user.click(generate());
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "create",
      kind: "worksheet",
      request: "學習單",
      material: { title: "", text: EXEMPLAR_TEXT },
      class_id: 3,
      unit_id: 1,
      template_material_id: 4,
      options: { content_objective: "學生能分析作者的論點" },
    });
  });

  it("不用，當成課文 hides the notice for that material, and it goes as the article", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/create/activity");
    await waitFor(() => expect(heading()).toHaveTextContent("來做一份 課堂活動"));
    await user.click(screen.getByRole("button", { name: "從教材挑選" }));
    await user.click(await screen.findByRole("button", { name: "選用「L2 學習單」" }));
    await user.click(within(notice()!).getByRole("button", { name: "不用，當成課文" }));
    expect(notice()).not.toBeInTheDocument();

    // Taken away and chosen again: still no notice for it.
    await user.click(screen.getByRole("button", { name: "移除「L2 學習單」" }));
    await user.click(screen.getByRole("button", { name: "從教材挑選" }));
    await user.click(await screen.findByRole("button", { name: "選用「L2 學習單」" }));
    expect(notice()).not.toBeInTheDocument();

    await user.click(generate());
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({ entry: "create", kind: "activity", request: "課堂活動", material_id: 4 });
  });

  it("on /start/worksheet: 不用，當成課文 hides the card and keeps the material attached", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await screen.findByRole("region", { name: ARTICLE_Q });
    await attachFromLibrary(user, "L2 學習單");
    expect(notice()).toBeInTheDocument();
    await user.click(within(notice()!).getByRole("button", { name: "不用，當成課文" }));
    expect(notice()).not.toBeInTheDocument();
    // It is still the 文章: a row in 「已經決定的」, and the next card (Manna 讀完發現) is up.
    expect(screen.getByRole("button", { name: "改文章" })).toBeInTheDocument();
    expect(decided()).toHaveTextContent("L2 學習單（147 段）");
    expect(decided()).toHaveTextContent("這份檔案");
    expect(decided()).toHaveTextContent("當成課文");
    expect(screen.getByRole("region", { name: "這份課文有 147 段，要怎麼用？" })).toBeInTheDocument();
  });

  it("on /start/worksheet: 把它當範本 goes to /start/mimic with it as the 範本, asking for the 課文 next", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = renderApp("/start/worksheet");
    await screen.findByRole("region", { name: ARTICLE_Q });

    await attachFromLibrary(user, "The Umbrella Stand");
    expect(notice()).not.toBeInTheDocument();
    // Chosen again (改文章 reopens the card): a worksheet still asks.
    await user.click(screen.getByRole("button", { name: "改文章" }));
    await attachFromLibrary(user, "L2 學習單");
    const box = within(notice()!);
    // A button's name is its title; the hint is its description.
    expect(box.getAllByRole("button")).toHaveLength(2);
    expect(box.getByRole("button", { name: "把它當範本" })).toBeInTheDocument();
    expect(box.getByRole("button", { name: "不用，當成課文" })).toBeInTheDocument();
    await user.click(box.getByRole("button", { name: "把它當範本" }));

    await waitFor(() => expect(router.state.location.pathname).toBe("/start/mimic"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("照我的範本設計");
    // It came along as the 範本; the 課文 is asked for next.
    expect(screen.getByRole("button", { name: "改範本" })).toBeInTheDocument();
    expect(decided()).toHaveTextContent("L2 學習單");
    expect(screen.getByRole("region", { name: LESSON_Q })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "改課文" })).not.toBeInTheDocument();

    await attachLessonText(user, "The Umbrella Stand");
    await user.selectOptions(await screen.findByRole("combobox", { name: UNIT_PICK_LABEL }), "1");
    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "學習單",
      material_id: 5,
      template_material_id: 4,
      unit_id: 1,
    });
    // The title came along: nothing more was asked for.
    expect(api.callsTo("GET", "/api/materials/4")).toHaveLength(0);
  });
});

// ---------------------------------------------------------------- /start/mimic

const startCard = (question: string) => within(screen.getByRole("region", { name: question }));
const startOptions = (question: string) => within(screen.getByRole("group", { name: question }));
/** 「已經決定的」: one row per answered card, each with a 改 button. */
const decided = () => screen.getByRole("list", { name: DECIDED });
/** The request box in 「可以開始了」. */
const requestBox = () => screen.getByRole("textbox", { name: "還有要交代 Manna 的嗎？（可以不寫）" });

/** /start/mimic, waiting for its first card's question. */
async function openStart() {
  const rendered = renderApp("/start/mimic");
  await screen.findByRole("region", { name: SAMPLE_Q });
  return rendered;
}

/** 從範本挑選 on the 範本 card → 選用. */
async function pickSample(user: ReturnType<typeof userEvent.setup>, title = "L2 學習單版型") {
  await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
  const dialog = within(await screen.findByRole("dialog", { name: "從範本挑選" }));
  await user.click(await dialog.findByRole("button", { name: `選用「${title}」` }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
}

/** 從教材挑選 on the article card → 選用. */
async function attachLessonText(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(startOptions(LESSON_Q).getByRole("button", { name: "從教材挑選" }));
  const dialog = within(await screen.findByRole("dialog", { name: "從教材挑選" }));
  await user.click(await dialog.findByRole("button", { name: `選用「${title}」` }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
}

describe("照我的範本設計 on /start/mimic", () => {
  it("the 範本 card asks 要照哪一份學習單的樣式？ with 上傳檔案 and 從範本挑選; a dialog closes on Escape and focus returns to the button that opened it", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    await openStart();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("照我的範本設計");

    expect(startOptions(SAMPLE_Q).getAllByRole("button")).toHaveLength(2);
    expect(startOptions(SAMPLE_Q).getByRole("button", { name: "上傳檔案" })).toBeInTheDocument();
    expect(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" })).toBeInTheDocument();
    // The article card waits for the 範本.
    expect(screen.queryByRole("region", { name: LESSON_Q })).not.toBeInTheDocument();

    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
    await screen.findByRole("dialog", { name: "從範本挑選" });
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // No choice was made: the focus goes back to the option button that opened the dialog.
    expect(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" })).toHaveFocus();

    // Answered: the 課文 card comes next, with its own three ways.
    await pickSample(user);
    expect(startOptions(LESSON_Q).getAllByRole("button")).toHaveLength(3);
    expect(startOptions(LESSON_Q).getByRole("button", { name: "上傳檔案" })).toBeInTheDocument();
    expect(startOptions(LESSON_Q).getByRole("button", { name: "從教材挑選" })).toBeInTheDocument();
    expect(startOptions(LESSON_Q).getByRole("button", { name: "貼上文字" })).toBeInTheDocument();
  });

  it("上傳檔案: the uploaded worksheet is the 範本 (template_material_id), the pasted text the 課文", async () => {
    const api = mockApi(routes({ "POST /api/materials/upload": detail(sampleMaterial({ id: 6, title: "期中學習單" })) }));
    const user = userEvent.setup({ applyAccept: false });
    const { router } = await openStart();

    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "上傳檔案" }));
    const dialog = within(await screen.findByRole("dialog", { name: "上傳檔案" }));
    const form = within(await dialog.findByRole("form", { name: "上傳檔案" }));
    await user.upload(form.getByLabelText("選擇檔案"), new File(["PK"], "midterm.docx"));
    await user.click(form.getByRole("button", { name: "上傳" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "改範本" })).toBeInTheDocument();
    expect(decided()).toHaveTextContent("期中學習單");
    // Sent as a worksheet sample: it stays out of 我的教材.
    const upload = api.fetchMock.mock.calls.find(([url]) => String(url) === "/api/materials/upload");
    const sent = upload?.[1]?.body as FormData;
    expect(sent.get("purpose")).toBe("worksheet_sample");

    await user.click(startOptions(LESSON_Q).getByRole("button", { name: "貼上文字" }));
    const paste = within(await screen.findByRole("dialog", { name: "貼上文字" }));
    await user.type(paste.getByRole("textbox", { name: /教材標題/ }), "Bees");
    await user.type(paste.getByRole("textbox", { name: "貼上教材文字" }), "Bees are busy.");
    await user.click(paste.getByRole("button", { name: "附上" }));
    expect(decided()).toHaveTextContent("Bees");
    // A worksheet sample in its own slot is no reason for the notice.
    expect(notice()).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "學習單",
      material: { title: "Bees", text: "Bees are busy." },
      template_material_id: 6,
    });
  });

  it("從範本挑選: a 平台範本 is the 範本 (template_id) beside the 課文's material_id; the typed text is the request", async () => {
    const api = mockApi(
      routes({
        "GET /api/browse/templates": templateBrowse([
          templateCard({ id: 21, title: "三民 L3 閱讀學習單", scope: "platform", owner_label: "Manna 範本", section_count: 4 }),
        ]),
      }),
    );
    const user = userEvent.setup();
    const { router } = await openStart();

    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
    const dialog = within(await screen.findByRole("dialog", { name: "從範本挑選" }));
    // It opens on 平台範本, with the search field ready for typing.
    expect(dialog.getByRole("tab", { name: "平台範本" })).toHaveAttribute("aria-selected", "true");
    expect(dialog.getByRole("searchbox", { name: "搜尋平台範本" })).toHaveFocus();
    await user.click(await dialog.findByRole("button", { name: "選用「三民 L3 閱讀學習單」" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(decided()).toHaveTextContent("三民 L3 閱讀學習單");

    await attachLessonText(user, "The Umbrella Stand");
    expect(decided()).toHaveTextContent("The Umbrella Stand（4 段）");
    await user.type(requestBox(), "照這份的樣式，題目少一點、加一題寫作{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "照這份的樣式，題目少一點、加一題寫作",
      material_id: 5,
      template_id: 21,
    });
  });

  it("從範本挑選 → 我的範本: only ready ones can be chosen; the row shows the title; it goes as template_id", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = await openStart();
    // The templates are asked for only when 從範本挑選 opens.
    expect(api.callsTo("GET", "/api/browse/templates")).toHaveLength(0);

    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
    const dialog = within(await screen.findByRole("dialog", { name: "從範本挑選" }));
    await user.click(dialog.getByRole("tab", { name: "我的範本" }));
    const extracting = await dialog.findByRole("button", { name: "選用「還在讀的版型」" });
    expect(extracting).toBeDisabled();
    await user.click(dialog.getByRole("button", { name: "選用「L2 學習單版型」" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(decided()).toHaveTextContent("L2 學習單版型");

    await attachLessonText(user, "The Umbrella Stand");
    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "學習單",
      material_id: 5,
      template_id: 9,
    });
  });

  it("從範本挑選 → 我的收藏: explains how to save when empty, then converts and chooses a still-shared saved worksheet", async () => {
    const saved: CommunityCard = {
      id: 31,
      title: "雨傘架閱讀單",
      owner_name: "一位老師",
      shared_at: "2026-11-20T08:00:00Z",
      saves: 3,
      remixes: 0,
      is_mine: false,
      saved: true,
      allow_remix: false,
      output: "worksheet",
      levels: ["standard"],
      has_note: false,
      cover: null,
      saved_at: "2026-11-21T08:00:00Z",
    };
    const converted: WsTemplateDetail = {
      ...template({ id: 41, title: "雨傘架閱讀單（收藏範本）", section_count: 4 }),
      source_material: null,
      scope: "personal",
      category: "閱讀理解",
      tags: [],
      error: null,
      content: null,
      deletes_source_material: false,
    };
    const api = mockApi(
      routes({
        "GET /api/community/saves": { items: [saved], total: 1, limit: 24, offset: 0, unavailable: 1 },
        "POST /api/community/worksheets/31/template": converted,
      }),
    );
    const user = userEvent.setup();
    const { router } = await openStart();
    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
    const dialog = within(await screen.findByRole("dialog", { name: "從範本挑選" }));
    await user.click(dialog.getByRole("tab", { name: "我的收藏" }));
    expect(await dialog.findByText(/有 1 份收藏的學習單已經取消分享/)).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "選用「雨傘架閱讀單」" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(decided()).toHaveTextContent("雨傘架閱讀單（收藏範本）");

    await attachLessonText(user, "The Umbrella Stand");
    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ template_id: 41, material_id: 5 });
  });

  it("從範本挑選 without templates says so in each tab", async () => {
    mockApi(
      routes({
        "GET /api/browse/templates": templateBrowse([]),
        "GET /api/community/saves": { items: [], total: 0, limit: 24, offset: 0, unavailable: 0 },
      }),
    );
    const user = userEvent.setup();
    await openStart();
    await user.click(startOptions(SAMPLE_Q).getByRole("button", { name: "從範本挑選" }));
    const dialog = within(await screen.findByRole("dialog", { name: "從範本挑選" }));
    expect(await dialog.findByText("還沒有平台範本。")).toBeInTheDocument();
    await user.click(dialog.getByRole("tab", { name: "我的範本" }));
    expect(await dialog.findByText(/^還沒有我的範本。/)).toBeInTheDocument();
    await user.click(dialog.getByRole("tab", { name: "我的收藏" }));
    expect(await dialog.findByText(/在「社群」的「探索」看到喜歡的學習單/)).toBeInTheDocument();
  });

  it("開始產生 is not there before the 範本 and the 課文 are answered; with both, the typed request is sent", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const { router } = await openStart();
    expect(screen.queryByRole("button", { name: "開始產生" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    // A 範本 alone is not enough: the 課文 card comes, 開始產生 does not.
    await pickSample(user);
    expect(screen.getByRole("region", { name: LESSON_Q })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "開始產生" })).not.toBeInTheDocument();
    expect(api.callsTo("POST", SESSIONS)).toHaveLength(0);

    await attachLessonText(user, "The Umbrella Stand");
    await user.type(requestBox(), "題目少一點{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "題目少一點",
      material_id: 5,
      template_id: 9,
    });
  });

  it("the rows show the 範本's name and the 課文's title with its paragraph count; there is no × to take one off", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    await openStart();
    await pickSample(user);
    await attachLessonText(user, "The Umbrella Stand");

    expect(decided()).toHaveTextContent("範本");
    expect(decided()).toHaveTextContent("L2 學習單版型");
    expect(decided()).toHaveTextContent("課文");
    expect(decided()).toHaveTextContent("The Umbrella Stand（4 段）");
    // Nothing can be taken off: the only buttons are the two 改.
    expect(within(decided()).getByRole("button", { name: "改範本" })).toBeInTheDocument();
    expect(within(decided()).getByRole("button", { name: "改課文" })).toBeInTheDocument();
    expect(within(decided()).queryByRole("button", { name: /^移除/ })).not.toBeInTheDocument();
  });

  it("改課文 picking another 課文 makes the session with the new 課文 and the same 範本", async () => {
    const api = mockApi(
      routes({
        "GET /api/browse/materials": materialBrowse(
          [sampleMaterial(), material(), material({ id: 12, title: "The Bee Book" })].map((m) => cardOf(m)),
        ),
      }),
    );
    const user = userEvent.setup();
    const { router } = await openStart();
    await pickSample(user);
    await attachLessonText(user, "The Umbrella Stand");

    await user.click(screen.getByRole("button", { name: "改課文" }));
    await attachLessonText(user, "The Bee Book");
    expect(decided()).toHaveTextContent("The Bee Book");
    await user.click(startCard(LAST_Q).getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/prep/7"));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "worksheet",
      request: "學習單",
      material_id: 12,
      template_id: 9,
    });
  });
});

/** 從教材挑選 on the article card → 選用. */
async function attachFromLibrary(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(startOptions(ARTICLE_Q).getByRole("button", { name: "從教材挑選" }));
  const dialog = within(await screen.findByRole("dialog", { name: "從教材挑選" }));
  await user.click(await dialog.findByRole("button", { name: `選用「${title}」` }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
}

// ---------------------------------------------------------------- the session page

let turnId = 300;
const wsTurn = (overrides: Partial<PrepTurn> = {}): PrepTurn => prepTurn({
  id: ++turnId,
  kind: "worksheet",
  request: "學習單",
  status: "running",
  template: { id: 12, title: "期中學習單", status: "extracting" },
  created_at: "2026-11-16T08:00:00Z",
  finished_at: null,
  ...overrides,
});

const session = (turn: PrepTurn) => prepSession([turn], {
  id: created.id,
  title: created.title,
  material: { id: 5, title: "The Umbrella Stand" },
  template: turn.template ? { id: turn.template.id, title: turn.template.title } : null,
  last_kind: "worksheet",
  updated_at: created.updated_at,
  created_at: created.created_at,
});

const worksheet = (): WorksheetState => worksheetState({
  id: 11,
  title: "The Umbrella Stand",
  filename: "The Umbrella Stand_學習單",
  generated: true,
  levels: ["standard"],
  version_no: 1,
  created_at: "2026-11-16T08:00:00Z",
  updated_at: "2026-11-16T08:00:00Z",
  material: {
    title: "The Umbrella Stand",
    paragraphs: [{ id: "p1", text: "Mrs. Lin put an umbrella stand outside her shop." }],
    source: { kind: "library", lesson_id: null, material_version_no: null, note: "", material_id: 5 },
  },
  versions_count: 1,
  saved_at: "2026-11-16T08:00:00Z",
  content: worksheetContent([], { levels: ["standard"] }),
  prep_session_id: 7,
});

const sheet: WsSheet = wsSheet("student", {
  title: "The Umbrella Stand",
  level: "standard",
  blocks: [
    {
      id: "b1",
      kind: "activity",
      label: "A",
      title: "Paragraph 1: Find",
      instructions: "",
      steps: [],
      steps_lead: "",
      vocabulary: [],
      supports: [],
      items: [{ id: "i-1", no: 1, answer_format: "簡答題", prompt: "Why did Mrs. Lin start the stand?", options: [], lines: 2 }],
    },
  ],
});

describe("the session page with the teacher's worksheet", () => {
  it("says Manna is reading the worksheet, then shows the progress, then whose style the worksheet follows", async () => {
    const steps = [
      session(wsTurn()),
      session(wsTurn({ id: turnId, template: { id: 12, title: "期中學習單", status: "ready" }, worksheet: { id: 11, title: "U", version_no: 1, running: true } })),
      session(
        wsTurn({
          id: turnId,
          status: "done",
          template: { id: 12, title: "期中學習單", status: "ready" },
          worksheet: { id: 11, title: "U", version_no: 1, running: false },
          finished_at: "2026-11-16T08:01:00Z",
        }),
      ),
    ];
    let holdReading = true;
    let holdProgress = true;
    mockApi({
      ...baseRoutes(),
      [`GET ${S7}`]: () => {
        // The reading line (held until the test has seen it), then the progress (held until the test has seen it), then done.
        const at = holdReading ? 0 : holdProgress ? 1 : 2;
        return steps[at];
      },
      "GET /api/worksheets/11/jobs": {
        running: true,
        version_no: 1,
        jobs: [
          {
            id: 1,
            worksheet_id: 11,
            run_no: 1,
            step: "tasks",
            block_id: null,
            status: "running",
            outcome: null,
            phase: "正在讀第 1 段",
            message: null,
            interaction_id: null,
            context: [],
            started_at: "2026-11-16T08:00:00Z",
            finished_at: null,
          },
        ],
      },
      "GET /api/worksheets/11": worksheet(),
      "GET /api/worksheets/11/sheet": sheet,
    });
    renderApp("/prep/7");
    expect(await screen.findByText(READING)).toBeInTheDocument();
    expect(screen.queryByRole("status", { name: "產生進度" })).not.toBeInTheDocument();
    holdReading = false;

    expect(await screen.findByRole("status", { name: "產生進度" })).toBeInTheDocument();
    expect(screen.queryByText(READING)).not.toBeInTheDocument();
    holdProgress = false;

    const line = await screen.findByText((_, el) => el?.classList.contains("prep-ws-template") ?? false);
    expect(line).toHaveTextContent("照「期中學習單」的樣式");
    expect(within(line).getByRole("link", { name: "期中學習單" })).toHaveAttribute("href", "/templates/12");
    expect(await screen.findByRole("textbox", { name: "學習單標題" })).toHaveValue("The Umbrella Stand");
  });

  it("a worksheet without a template says nothing about a style", async () => {
    mockApi({
      ...baseRoutes(),
      [`GET ${S7}`]: session(
        wsTurn({ status: "done", template: null, worksheet: { id: 11, title: "U", version_no: 1, running: false } }),
      ),
      "GET /api/worksheets/11": worksheet(),
      "GET /api/worksheets/11/sheet": sheet,
    });
    renderApp("/prep/7");
    expect(await screen.findByRole("textbox", { name: "學習單標題" })).toBeInTheDocument();
    expect(screen.queryByText(/的樣式$/)).not.toBeInTheDocument();
    expect(document.querySelector(".prep-ws-template")).toBeNull();
  });

  it("when reading failed, the turn shows the template's error and 再試一次", async () => {
    const failed = session(
      wsTurn({
        status: "failed",
        error: "Manna 讀不出這份學習單的設計，請到版型頁再讀一次。",
        template: { id: 12, title: "期中學習單", status: "failed" },
        finished_at: "2026-11-16T08:01:00Z",
      }),
    );
    const api = mockApi({
      ...baseRoutes(),
      [`GET ${S7}`]: failed,
      [`POST ${S7}/turns`]: failed,
    });
    const user = userEvent.setup();
    renderApp("/prep/7");
    expect(await screen.findByText("Manna 讀不出這份學習單的設計，請到版型頁再讀一次。")).toBeInTheDocument();
    expect(screen.queryByText(READING)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "再試一次" }));
    await waitFor(() => expect(api.callsTo("POST", `${S7}/turns`)).toHaveLength(1));
    expect(api.lastBody("POST", `${S7}/turns`)).toEqual({ kind: "worksheet", request: "學習單" });
  });

  it("the session's template made after the page loaded still shows in the 照我的版型 chip", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheet-templates": { templates: [template()] },
      [`GET ${S7}`]: session(
        wsTurn({ status: "done", template: { id: 12, title: "期中學習單", status: "ready" }, worksheet: null }),
      ),
    });
    renderApp("/prep/7");
    const select = await screen.findByRole("combobox", { name: /照我的版型/ });
    expect(select).toHaveDisplayValue("期中學習單");
  });
});
