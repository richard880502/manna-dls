// 單字學習單 (#642): 種類 in 「Manna 幫我設計」, the words card, what is sent, the follow-up, and the
// settings page of the worksheet.
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { SaveWorksheetRequest, WordSuggestionResult, WorksheetState, WsBlock, WsWordStep } from "../api/types";
import { emptyHomeDraft, loadHomeDraft, saveHomeDraft, type HomeDraft } from "../lib/longMaterial";
import { OUTPUT_LABEL } from "../lib/bloom";
import { KIND_LABEL, NEXT_LABEL, isWorksheetKind } from "../lib/prep";
import { loadWordCount } from "../lib/storage";
import { prepSession, prepTurn, mockWorksheetApi } from "../test/fixtures/prep";
import { editorState, worksheetContent, worksheetState, wsBlock, wsItem } from "../test/fixtures/worksheet";
import { settleWorksheet } from "../test/fixtures/worksheetServer";
import { emptySettings } from "../lib/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const SESSIONS = "/api/prep-sessions";
const SUGGEST = "/api/word-suggestions";
const KIND = "這次要做哪一種？";
const WORDS = "這次要教哪些字？";
const MODE = "學生什麼時候做？";
const LAST = "可以開始了";
const TEXT = "Do not waste food.";

type User = ReturnType<typeof userEvent.setup>;

const suggestion = (word: string, level: number | null = 4) => ({
  word,
  level,
  pos: "v.",
  sentence: `Do not ${word} food.`,
  reason_zh: `${word} 很常用`,
});
const answer = (words = [suggestion("waste"), suggestion("recycle", null)]): WordSuggestionResult => ({
  status: "shown",
  message: null,
  words,
});

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  "POST /api/materials/split-preview": { paragraph_count: 1 },
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  [`POST ${SUGGEST}`]: answer(),
  ...extra,
});

const pasted: HomeDraft = {
  ...emptyHomeDraft(),
  clicked: { tool: "worksheet" },
  choice: { way: "paste", picked: null, title: "", text: TEXT },
};

/** The window on 「Manna 幫我設計」 with a pasted article (and whatever else the draft answers). */
function open(draft: Partial<HomeDraft> = {}) {
  saveHomeDraft("default", { ...pasted, ...draft });
  return renderApp("/");
}

const card = async (name: string) => within(await screen.findByRole("region", { name }));
const box = () => screen.getByRole("textbox", { name: "要教的字" });
/** `n` different words: letters only, as the box takes them. */
const manyWords = (n: number) =>
  Array.from({ length: n }, (_, i) => `w${String.fromCharCode(97 + Math.floor(i / 26), 97 + (i % 26))}`).join(",");
const rowOf = (label: string) => screen.getByRole("button", { name: `改${label}` }).closest("li")!;
const pick = async (user: User, name: string) => user.click(await screen.findByRole("button", { name }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  signIn();
});

describe("這次要做哪一種？", () => {
  it("asks after the article, and 閱讀 goes on to 學生什麼時候做", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open();
    const kind = await card(KIND);
    expect(screen.getByText("第 2 題，共 3 題")).toBeInTheDocument();
    expect(kind.getByRole("button", { name: "閱讀學習單" })).toHaveAccessibleDescription("讀懂課文，邊讀邊做或讀完再做");
    expect(kind.getByRole("button", { name: "單字學習單" })).toHaveAccessibleDescription("教你選的字，從猜意思到自己造句");
    await pick(user, "閱讀學習單");
    expect(await screen.findByRole("heading", { name: MODE })).toHaveFocus();
    expect(rowOf("種類")).toHaveTextContent("閱讀學習單");
  });

  it("單字 asks for the words, then can start; the kind can be switched without losing either answer", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open();
    await pick(user, "單字學習單");
    expect(await screen.findByRole("heading", { name: WORDS })).toHaveFocus();
    expect(screen.getByText("第 3 題，共 3 題")).toBeInTheDocument();
    expect(box()).toHaveAccessibleDescription("一行一個，或用逗號分開");
    await user.type(box(), "waste, recycle, reuse, reduce, pollute");
    await pick(user, "好了");
    expect(await screen.findByRole("heading", { name: LAST })).toHaveFocus();
    expect(rowOf("要教的字")).toHaveTextContent("waste、recycle、reuse、reduce 等 5 個字");
    const settings = within(screen.getByRole("list", { name: "這次的設定" }));
    for (const label of ["題數", "思考層次（Bloom）", "題型", "需要配圖", "加選活動"]) {
      expect(settings.queryByText(label)).not.toBeInTheDocument();
    }

    await pick(user, "改種類");
    await pick(user, "閱讀學習單");
    await pick(user, "邊讀邊做");
    await pick(user, "改種類");
    await pick(user, "單字學習單");
    expect(await screen.findByRole("heading", { name: LAST })).toBeInTheDocument();
    expect(rowOf("要教的字")).toHaveTextContent("等 5 個字");
    expect(loadHomeDraft("default")).toMatchObject({
      sheetKind: "vocabulary",
      mode: "during",
      words: "waste, recycle, reuse, reduce, pollute",
    });
  });

  it("不改了 puts the words back as they were", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary", words: "waste", wordsDone: true });
    await pick(user, "改要教的字");
    await user.clear(box());
    await pick(user, "不改了");
    expect(rowOf("要教的字")).toHaveTextContent("waste");
  });

  it("says why 好了 is refused", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await pick(user, "好了");
    expect(screen.getByRole("alert")).toHaveTextContent("請至少填一個字，或請 Manna 從文章挑。");
    await user.type(box(), "浪費");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await pick(user, "好了");
    expect(screen.getByRole("alert")).toHaveTextContent("「浪費」不是英文單字或片語。");
    await user.clear(box());
    await user.click(box());
    await user.paste(manyWords(61));
    await pick(user, "好了");
    expect(screen.getByRole("alert")).toHaveTextContent(
      "一份最多 60 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。",
    );
    expect(screen.queryByRole("heading", { name: LAST })).not.toBeInTheDocument();
  });
});

describe("請 Manna 從文章挑", () => {
  it("lists what Manna suggests, none ticked, and ticking edits the box", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary", words: "apple" });
    await pick(user, "請 Manna 從文章挑");
    const list = within(await screen.findByRole("list", { name: "Manna 挑的字" }));
    expect(api.lastBody("POST", SUGGEST)).toEqual({ material: { title: "", text: TEXT }, count: 8 });
    const [waste, recycle] = list.getAllByRole("checkbox");
    expect(waste).toHaveAccessibleName("waste");
    expect(waste).not.toBeChecked();
    expect(list.getByText("第 4 級")).toBeInTheDocument();
    expect(list.getAllByText(/第 .* 級/)).toHaveLength(1);
    expect(list.getByText("Do not waste food.")).toBeInTheDocument();
    expect(list.getByText("recycle 很常用")).toBeInTheDocument();

    await user.click(waste!);
    expect(box()).toHaveValue("apple\nwaste");
    await user.type(box(), "\npear");
    await user.click(recycle!);
    await user.click(waste!);
    expect(box()).toHaveValue("apple\npear\nrecycle");
    await pick(user, "全部都選");
    expect(box()).toHaveValue("apple\npear\nrecycle\nwaste");
    expect(waste).toBeChecked();
  });

  it("sends 自己填 17 and remembers it", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await user.selectOptions(await screen.findByRole("combobox", { name: "要挑幾個字？" }), "自己填");
    await user.type(screen.getByRole("spinbutton", { name: "字數" }), "17");
    await pick(user, "請 Manna 從文章挑");
    await screen.findByRole("list", { name: "Manna 挑的字" });
    expect(api.lastBody("POST", SUGGEST)).toEqual({ material: { title: "", text: TEXT }, count: 17 });
    expect(loadWordCount()).toBe(17);
  });

  it.each([0, 31])("refuses 自己填 %s and sends nothing", async (bad) => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await user.selectOptions(await screen.findByRole("combobox", { name: "要挑幾個字？" }), "自己填");
    await user.type(screen.getByRole("spinbutton", { name: "字數" }), String(bad));
    await pick(user, "請 Manna 從文章挑");
    expect(screen.getByRole("alert")).toHaveTextContent("請填 1 到 30 的數字。");
    expect(api.callsTo("POST", SUGGEST)).toHaveLength(0);
  });

  it("accepts 13 words and shows the long-sheet note", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await screen.findByRole("heading", { name: WORDS });
    await user.click(box());
    await user.paste(manyWords(13));
    expect(screen.getByRole("status")).toHaveTextContent("學習單會比較長，也可以分成兩份。");
    await pick(user, "好了");
    expect(await screen.findByRole("heading", { name: LAST })).toHaveFocus();
  });

  it("says Manna is reading, and keeps the list through 改 of another row", async () => {
    let finish: (value: WordSuggestionResult) => void = () => {};
    mockApi(routes({ [`POST ${SUGGEST}`]: () => new Promise<WordSuggestionResult>((r) => (finish = r)) }));
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await pick(user, "請 Manna 從文章挑");
    expect(screen.getByRole("status")).toHaveTextContent("Manna 正在讀文章…");
    await pick(user, "改種類");
    finish(answer());
    await pick(user, "不改了");
    expect(await screen.findByRole("checkbox", { name: "waste" })).toBeInTheDocument();
  });

  it.each([
    [{ status: "shown", message: "這篇文章找不到適合教的字，請自己填。", words: [] }, "status"],
    [{ status: "timeout", message: "Manna 這次花太久了。", words: [] }, "alert"],
  ] as const)("shows the message of $status, and typing still works", async (result, role) => {
    mockApi(routes({ [`POST ${SUGGEST}`]: result }));
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await pick(user, "請 Manna 從文章挑");
    expect(await screen.findByRole(role)).toHaveTextContent(result.message);
    expect(screen.queryByRole("list", { name: "Manna 挑的字" })).not.toBeInTheDocument();
    await user.type(box(), "waste");
    await pick(user, "好了");
    expect(await screen.findByRole("heading", { name: LAST })).toBeInTheDocument();
  });

  it("shows a failed request", async () => {
    mockApi(routes({ [`POST ${SUGGEST}`]: respond(500, { error: { code: "internal", message: "伺服器出錯了" } }) }));
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary" });
    await pick(user, "請 Manna 從文章挑");
    expect(await screen.findByRole("alert")).toHaveTextContent("伺服器出錯了");
  });

  it("drops the suggestions, and a late answer, when the article changes; the typed words stay", async () => {
    let finish: (value: WordSuggestionResult) => void = () => {};
    let calls = 0;
    mockApi(
      routes({
        [`POST ${SUGGEST}`]: () => (++calls === 1 ? answer() : new Promise<WordSuggestionResult>((r) => (finish = r))),
      }),
    );
    const user = userEvent.setup();
    open({ sheetKind: "vocabulary", words: "apple" });
    await pick(user, "請 Manna 從文章挑");
    await screen.findByRole("checkbox", { name: "waste" });
    // A second request is still out when the article is changed.
    await pick(user, "請 Manna 從文章挑");
    await pick(user, "改文章");
    await pick(user, "用範例試試");
    await screen.findByRole("heading", { name: WORDS });
    finish(answer([suggestion("late")]));
    await waitFor(() => expect(screen.queryByRole("status")).not.toBeInTheDocument());
    expect(screen.queryByRole("list", { name: "Manna 挑的字" })).not.toBeInTheDocument();
    expect(box()).toHaveValue("apple");
  });
});

describe("開始產生", () => {
  it("sends the kind, the words and the extras, and nothing of the reading sheet", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    // What was chosen for a reading sheet before switching is kept, and not sent.
    open({
      sheetKind: "vocabulary",
      words: "waste\nWaste, give up",
      wordsDone: true,
      count: "10",
      bloom: "balanced",
      formats: ["選擇題"],
      pictures: [{ place: "tasks", what: "" }],
    });
    const extras = within(await screen.findByRole("group", { name: "加選活動" }));
    await user.click(extras.getByRole("checkbox", { name: "概念圖" }));
    await user.click(extras.getByRole("checkbox", { name: "同反義" }));
    await user.click(extras.getByRole("checkbox", { name: "本義和比喻義" }));
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "vocabulary",
      request: "單字學習單",
      material: { title: "", text: TEXT },
      options: { words: ["waste", "give up"], word_extras: ["synonyms", "relation_map", "literal"] },
    });
    expect(api.callsTo("POST", "/api/objective-drafts")).toHaveLength(0);
  });
});

describe("加選活動 on 可以開始了", () => {
  const ready = { sheetKind: "vocabulary", words: "waste", wordsDone: true } as const;
  const extras = async () => within(await screen.findByRole("group", { name: "加選活動" }));
  const ALIKE = "這兩個活動內容相近，可以只選一個。";
  const UNRELATED = "這份材料是不相關的單句，字之間可能沒有共同主題，不適合做心智圖或概念圖。";

  it("lists every activity with what it is for, none chosen, without another click", async () => {
    mockApi(routes());
    open(ready);
    const list = await extras();
    for (const [name, hint] of [
      ["同反義", "Manna 建議相似字和相反字，由你挑選後加入"],
      ["分類", "把字分到意思清楚的類別"],
      ["心智圖", "整理同一個主題的字"],
      ["概念圖", "說明字和字之間的關係"],
      ["本義和比喻義", "比較同一個字在兩句話裡的意思，找出相通點"],
    ]) {
      expect(list.getByRole("checkbox", { name })).not.toBeChecked();
      expect(list.getByRole("checkbox", { name })).toHaveAccessibleDescription(hint);
    }
    expect(screen.queryByText(UNRELATED)).not.toBeInTheDocument();
  });

  it("says 分類 and 心智圖 are alike, and keeps both", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open(ready);
    const list = await extras();
    await user.click(list.getByRole("checkbox", { name: "分類" }));
    expect(screen.queryByText(ALIKE)).not.toBeInTheDocument();
    await user.click(list.getByRole("checkbox", { name: "心智圖" }));
    expect(list.getByRole("status")).toHaveTextContent(ALIKE);
    await waitFor(() => expect(loadHomeDraft("default")?.wordExtras).toEqual(["sorting", "mind_map"]));
  });

  it("warns about both maps when the material is a section of vocabulary questions", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open({ ...ready, selection: ["p1"], selectionLabel: "詞彙題（第 1–10 題）" });
    const list = await extras();
    expect(list.getByText(UNRELATED)).toBeInTheDocument();
    const map = list.getByRole("checkbox", { name: "概念圖" });
    expect(map).toHaveAccessibleDescription(`說明字和字之間的關係 ${UNRELATED}`);
    await user.click(map);
    expect(map).toBeChecked();
  });
});

describe("drafts", () => {
  it("reads one kept before 種類 existed: an answered mode was a reading sheet", async () => {
    mockApi(routes());
    open({ modeDone: true, mode: "after" });
    expect(await screen.findByRole("heading", { name: LAST })).toBeInTheDocument();
    expect(rowOf("種類")).toHaveTextContent("閱讀學習單");
  });

  it("asks the kind of an old draft that had not answered the mode", async () => {
    mockApi(routes());
    open();
    expect(await screen.findByRole("heading", { name: KIND })).toBeInTheDocument();
  });
});

describe("接下來可以：用同一篇做…", () => {
  const sheet = (output: "worksheet" | "vocabulary") =>
    worksheetState({ id: 11, generated: true, settings: { ...emptySettings(), output } });

  const session = (kind: "worksheet" | "vocabulary", material: { id: number; title: string } | null) =>
    prepSession([prepTurn({ kind, worksheet: { id: 11, title: "U", version_no: 1, running: false } })], {
      material,
      material_paragraphs: 3,
    });

  const at = (kind: "worksheet" | "vocabulary", material: { id: number; title: string } | null) =>
    mockApi({
      ...routes(),
      [`GET ${SESSIONS}/7`]: session(kind, material),
      "GET /api/worksheets/11": sheet(kind),
      "GET /api/worksheets/11/sheet": {},
    });

  it.each([
    ["worksheet", "用同一篇做單字學習單", WORDS, "單字學習單"],
    ["vocabulary", "用同一篇做閱讀學習單", MODE, "閱讀學習單"],
  ] as const)("after a %s sheet: %s, with the article and the kind answered", async (kind, chip, next, label) => {
    at(kind, { id: 5, title: "Bees" });
    const user = userEvent.setup();
    const { router } = renderApp("/prep/7");
    const chips = within(await screen.findByRole("group", { name: "接下來可以" }));
    expect(chips.getByRole("button", { name: "依這份學習單做課堂活動" })).toBeInTheDocument();
    await user.click(await chips.findByRole("button", { name: chip }));
    expect(await screen.findByRole("heading", { name: next })).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/");
    expect(rowOf("文章")).toHaveTextContent("Bees（3 段）");
    expect(rowOf("種類")).toHaveTextContent(label);
  });

  it("is not offered without a library material", async () => {
    at("worksheet", null);
    renderApp("/prep/7");
    const chips = within(await screen.findByRole("group", { name: "接下來可以" }));
    expect(chips.getAllByRole("button")).toHaveLength(1);
  });
});

describe("the settings page of a 單字學習單", () => {
  const WS = "/api/worksheets/5";
  const state = worksheetState({
    settings: { ...emptySettings(), output: "vocabulary", words: ["waste", "give up"] },
  });
  const server = (extra: Record<string, unknown> = {}) =>
    mockWorksheetApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state,
      [`PUT ${WS}`]: { ...state, saved_at: state.saved_at },
      [`POST ${WS}/generate`]: state,
      ...extra,
    });

  it("asks only for the words, the extras and the request", async () => {
    const api = server();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const what = within(await screen.findByRole("region", { name: "要做什麼" }));
    expect(what.getByText("單字學習單")).toBeInTheDocument();
    expect(what.getByText("教你選的字：自評、猜意思、字形、搭配詞、造句到口頭分享")).toBeInTheDocument();
    expect(box()).toHaveValue("waste\ngive up");
    for (const name of ["學習目標", "Bloom 認知層次", "作答方式", "學生任務", "需要配圖"]) {
      expect(screen.queryByRole("region", { name })).not.toBeInTheDocument();
    }
    expect(screen.getByRole("region", { name: "給 Manna 的要求" })).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "分類" }));
    await user.type(box(), "\nreuse");
    await pick(user, "產生單字學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    const saved = (api.lastBody("PUT", WS) as SaveWorksheetRequest).settings;
    expect(saved?.words).toEqual(["waste", "give up", "reuse"]);
    expect(saved?.word_extras).toEqual(["sorting"]);
    expect(saved?.bloom_counts ?? null).toBeNull();
  });

  it("does not generate without words, or with something that is not one", async () => {
    const api = server();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("region", { name: "要做什麼" });
    await user.clear(box());
    await pick(user, "產生單字學習單");
    expect(screen.getByRole("alert")).toHaveTextContent("請先填這次要教的字。");
    await user.type(box(), "浪費");
    await pick(user, "產生單字學習單");
    expect(screen.getByRole("alert")).toHaveTextContent("「浪費」不是英文單字或片語。");
    expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(0);
  });
});

describe("加選活動 under a finished sheet", () => {
  const WS = "/api/worksheets/5";
  const part = (id: string, word_step: WsWordStep, extra: Partial<WsBlock> = {}) =>
    wsBlock(id, { title: `Part of ${id}`, word_step, ...extra });
  const made = (blocks: WsBlock[], extra: Partial<WorksheetState> = {}) =>
    editorState(worksheetContent(blocks, { levels: ["standard"] }), {
      settings: { ...emptySettings(), output: "vocabulary", words: ["waste"] },
      ...extra,
    });
  const serve = (state: WorksheetState, extra: Record<string, unknown> = {}) =>
    mockWorksheetApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state,
      [`PUT ${WS}`]: state,
      [`POST ${WS}/word-extras`]: state,
      ...extra,
    });

  it("offers the activities the sheet does not have, and has only those made", async () => {
    const api = serve(made([part("a", "rate"), part("b", "sorting", { enabled: false }), part("c", "write")]));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const region = within(await screen.findByRole("region", { name: "加選活動" }));
    expect(region.getAllByRole("checkbox").map((c) => c.getAttribute("aria-labelledby"))).toHaveLength(4);
    expect(region.queryByRole("checkbox", { name: "分類" })).not.toBeInTheDocument();
    const add = region.getByRole("button", { name: "加入" });
    expect(add).toBeDisabled();
    // 分類 is on the sheet already, so the mind map is like something it has.
    await user.click(region.getByRole("checkbox", { name: "心智圖" }));
    await user.click(region.getByRole("checkbox", { name: "本義和比喻義" }));
    expect(region.getByRole("status")).toHaveTextContent("這兩個活動內容相近，可以只選一個。");
    await user.click(add);
    await waitFor(() => expect(api.callsTo("POST", `${WS}/word-extras`)).toHaveLength(1));
    expect(api.lastBody("POST", `${WS}/word-extras`)).toEqual({ extras: ["mind_map", "literal"] });
  });

  it("saves a confirmed selection without the other suggestions or teacher review", async () => {
    const pending = part("syn", "synonyms", {
      enabled: false,
      items: [],
      scaffolds: [],
      synonym_review: [{
        word: "potential", level: 4, meaning_zh: "潛在的", context: "She is a potential leader.",
        similar: [{word: "possible", level: 1, meaning_zh: "可能的", verified: true}],
        opposite: [{word: "actual", level: 3, meaning_zh: "實際的", verified: true}],
      }],
    });
    const api = serve(made([pending, part("write", "write")]));
    renderApp("/worksheets/5");
    fireEvent.click(await screen.findByRole("checkbox", { name: /possible/ }));
    fireEvent.click(screen.getByRole("button", { name: "加入勾選的字" }));
    await settleWorksheet();
    const saved = (api.lastBody("PUT", WS) as SaveWorksheetRequest).content?.blocks[0];
    expect(saved?.enabled).toBe(true);
    expect(saved?.synonym_review).toBeUndefined();
    expect(saved?.scaffolds.map((s) => s.content)).toEqual(["possible"]);
    expect(saved?.items[0]?.answer).toBe("potential: possible");
    expect(JSON.stringify(saved)).not.toContain("actual");
  });

  it("waits while a generation runs", async () => {
    serve(made([part("a", "rate")], { running: true }));
    renderApp("/worksheets/5");
    const region = within(await screen.findByRole("region", { name: "加選活動" }));
    for (const box of region.getAllByRole("checkbox")) expect(box).toBeDisabled();
    expect(region.getByRole("button", { name: "加入" })).toBeDisabled();
  });

  it("is not there on a sheet that has them all, or on another kind", async () => {
    serve(
      made([part("a", "synonyms"), part("b", "sorting"), part("c", "mind_map"), part("d", "relation_map"), part("e", "literal")]),
    );
    const { unmount } = renderApp("/worksheets/5");
    await screen.findByRole("article", { name: /學生版/ });
    expect(screen.queryByRole("region", { name: "加選活動" })).not.toBeInTheDocument();
    unmount();
    serve(made([wsBlock("a", { title: "Before you read" })], { settings: emptySettings() }));
    renderApp("/worksheets/5");
    await screen.findByRole("article", { name: /學生版/ });
    expect(screen.queryByRole("region", { name: "加選活動" })).not.toBeInTheDocument();
  });
});

describe("the phrases of a finished sheet", () => {
  it("lets the teacher add, change and take out a phrase and a pair", async () => {
    const WS = "/api/worksheets/5";
    const list = "waste one's time — Do not waste my time.\ndepend on — We depend on rain.";
    const gaps = "Which word goes in each gap? Write its letter.\n1. ______ one's time\n2. ______ on";
    const pairs = wsItem("p-1", gaps, {
      answer_format: "配對題", options: ["depend", "waste"], answer: "1 → waste, 2 → depend", levels: ["standard"],
    });
    const phrases = {
      id: "p-s1", type: "instructional" as const, kind: "提示", content: list, levels: ["standard" as const],
      steps: [], auto: true, origin: "ai" as const, heading: "Phrases",
    };
    const block = wsBlock("p", { title: "Part D", word_step: "chunks", items: [pairs], scaffolds: [phrases] });
    const state = editorState(worksheetContent([block], { levels: ["standard"] }), {
      settings: { ...emptySettings(), output: "vocabulary", words: ["waste", "depend"] },
    });
    const api = mockWorksheetApi({
      ...baseRoutes(), "GET /api/worksheets": [], [`GET ${WS}`]: state, [`PUT ${WS}`]: state,
    });
    renderApp("/worksheets/5");
    const box = (name: string | RegExp) => screen.getByRole("textbox", { name });
    const write = (field: HTMLElement, value: string) => fireEvent.change(field, { target: { value } });
    const changed = "depend on — We depend on rain.\nsuffer from — They suffer from cold.";
    write(await screen.findByRole("textbox", { name: /^提示（/ }), changed);
    write(box("題目 1"), `${gaps}\n3. ______ from`);
    fireEvent.click(screen.getByRole("button", { name: "加一個選項（題目 1）" }));
    write(box("選項 C（題目 1）"), "suffer");
    fireEvent.click(screen.getByRole("button", { name: "刪除選項 B（題目 1）" }));
    await settleWorksheet();
    const made = (api.lastBody("PUT", WS) as SaveWorksheetRequest).content?.blocks[0];
    expect(made?.scaffolds[0]?.content).toBe(changed);
    expect(made?.items[0]?.prompt).toBe(`${gaps}\n3. ______ from`);
    expect(made?.items[0]?.options).toEqual(["depend", "suffer"]);
  });
});

describe("names", () => {
  it("calls the kind 單字學習單 wherever kinds are named", () => {
    expect(OUTPUT_LABEL.vocabulary).toBe("單字學習單");
    expect(KIND_LABEL.vocabulary).toBe("單字學習單");
    expect(NEXT_LABEL.vocabulary).toBe("單字學習單");
    expect(isWorksheetKind("vocabulary")).toBe(true);
  });
});
