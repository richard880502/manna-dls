// 找例句 (#643, #674): searching and ticking on the two cards and on the settings page, what is sent, and
// hiding a sentence. Every sentence here is made up.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type {
  ExampleCredit,
  ExampleGroup,
  ExampleHit,
  ExampleResults,
  ExampleShelf,
  ExampleSource,
  RealExample,
  SaveWorksheetRequest,
} from "../api/types";
import { emptyHomeDraft, loadHomeDraft, saveHomeDraft, type HomeDraft } from "../lib/longMaterial";
import { ruleNote } from "../lib/realExamples";
import { emptySettings } from "../lib/worksheet";
import { mockWorksheetApi, prepSession } from "../test/fixtures/prep";
import { worksheetState } from "../test/fixtures/worksheet";
import { baseRoutes, kbManager, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const SEARCH = "/api/example-sentences";
const HIDDEN = "/api/admin/hidden-examples";
const SESSIONS = "/api/prep-sessions";
const RULE = "/api/pattern-rule";
const TEXT = "We should not waste water.";
const FIND = "找例句";

const hit = (material_id: number, before: string, found: string, after: string, more: Partial<ExampleHit> = {}): ExampleHit => ({
  source: "exam",
  material_id,
  key: "",
  text: `${before}${found}${after}`,
  parts: [
    { text: before, hit: false },
    { text: found, hit: true },
    { text: after, hit: false },
  ],
  kind: "sentence",
  blank: false,
  label: "114 統測",
  no: "第 12 題",
  credit: null,
  level: null,
  before: null,
  after: null,
  ...more,
});

const credit = (more: Partial<ExampleCredit> = {}): ExampleCredit => ({
  site: "Tatoeba",
  title: null,
  author: "CK",
  url: "https://tatoeba.org/en/sentences/show/1276",
  licence: "CC BY 2.0 FR",
  licence_url: "https://creativecommons.org/licenses/by/2.0/fr/",
  attribution: true,
  ...more,
});
/** A sentence of 日常短句 or 文章. */
const corpus = (key: string, before: string, found: string, after: string, more: Partial<ExampleHit> = {}) =>
  hit(0, before, found, after, {
    source: key.split(":")[0] as ExampleSource,
    key,
    label: `label of ${key}`,
    no: "",
    credit: credit(),
    level: 3,
    ...more,
  });

const WASTE = hit(12, "The ", "wasteful", " use of water worries many towns.");
const BLANK = hit(13, "Do not ", "waste", " the __6__ we share.", { blank: true, no: "" });
const GIVE_UP = hit(14, "She did not ", "give up", " after the long race.", {
  kind: "question",
  label: "113 學測",
  no: "第 31–34 題",
});
const DAILY = corpus("tatoeba:1276", "Please do not ", "waste", " food.");
const ARTICLE = corpus("gum:news:4", "Cities ", "waste", " a lot of heat.", {
  level: null,
  before: "Winter is long.",
  after: "Pipes could save it.",
  credit: credit({
    site: "Wikinews",
    title: "Heat in the city",
    author: "Wikinews",
    url: "https://en.wikinews.org/wiki/Heat",
    licence: "CC BY 2.5",
  }),
});

const VOICES = corpus("global_voices:832660:1", "Farms ", "waste", " water.", {
  credit: credit({
    site: "Global Voices",
    title: "Saving water",
    author: "Ann Lee",
    url: "https://globalvoices.org/2024/01/02/saving-water/",
    licence: "CC BY 3.0",
    licence_url: "https://creativecommons.org/licenses/by/3.0/",
  }),
});
const VOA = corpus("voa:7040276:1", "Rockets ", "waste", " much fuel.", {
  credit: credit({
    site: "VOA Learning English",
    title: "NASA Announces Moon Mission Astronauts",
    author: "VOA Learning English",
    url: "https://learningenglish.voanews.com/a/nasa-announces-moon-mission-astronauts/7040276.html",
    licence: "Public domain",
    licence_url: null,
  }),
});
const BOOK = corpus("gutenberg:11:2", "You might ", "waste", " less time.", {
  credit: credit({
    site: "gutenberg.org",
    title: "Alice's Adventures in Wonderland",
    author: "Lewis Carroll",
    url: "https://www.gutenberg.org/ebooks/11",
    licence: "Public domain",
    licence_url: null,
    attribution: false,
  }),
});

const shelves = (hits: Partial<Record<ExampleShelf, ExampleHit[]>>, more: Partial<Record<ExampleShelf, number>> = {}, exam: string | null = null) =>
  (["exam", "daily", "articles", "stories"] as const).map((shelf) => ({
    shelf,
    message: shelf === "exam" ? exam : null,
    more: more[shelf] ?? 0,
    hits: hits[shelf] ?? [],
  }));
const answer = (groups: ExampleGroup[], message: string | null = null): ExampleResults => ({ message, groups });
const forWords = answer([
  { word: "waste", shelves: shelves({ exam: [WASTE, BLANK], daily: [DAILY], articles: [ARTICLE] }, { exam: 3 }) },
  { word: "give up", shelves: shelves({ exam: [GIVE_UP] }) },
  { word: "reuse", shelves: shelves({}) },
]);
const onExams = (word: string, hits: ExampleHit[]) => answer([{ word, shelves: shelves({ exam: hits }) }]);
const forPattern = (hits: ExampleHit[]) => answer([{ word: null, shelves: shelves({ exam: hits }) }]);

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  "POST /api/materials/split-preview": { paragraph_count: 1 },
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  [`POST ${SEARCH}`]: forWords,
  [`POST ${RULE}`]: {
    status: "shown",
    message: null,
    form: "f",
    meaning: "m",
    function: "u",
    article_sentences: [],
    in_article: false,
  },
  ...extra,
});

const pasted: HomeDraft = {
  ...emptyHomeDraft(),
  clicked: { tool: "worksheet" },
  choice: { way: "paste", picked: null, title: "", text: TEXT },
};
const open = (draft: Partial<HomeDraft>) => {
  saveHomeDraft("default", { ...pasted, sheetKind: "vocabulary", ...draft });
  return renderApp("/");
};

type User = ReturnType<typeof userEvent.setup>;
const pick = async (user: User, name: string) => user.click(await screen.findByRole("button", { name }));
const box = () => screen.getByRole("textbox", { name: "要教的字" });
const row = (text: string) => screen.findByRole("checkbox", { name: text });
const rows = () => screen.queryAllByRole("checkbox");
const shelf = (name: RegExp) => screen.getByRole("radio", { name });
const rowOf = (label: string) => screen.getByRole("button", { name: `改${label}` }).closest("li")!;

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  signIn();
});

describe("the words card", () => {
  it("searches the words and shows a group each with sources, the empty and the more lines", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({ words: "waste\ngive up\nreuse" });
    await pick(user, FIND);
    const waste = within(await screen.findByRole("group", { name: "waste" }));
    expect(api.lastBody("POST", SEARCH)).toEqual({ words: ["waste", "give up", "reuse"] });
    const box1 = waste.getByRole("checkbox", { name: WASTE.text });
    expect(box1).toHaveAccessibleDescription("114 統測 第 12 題");
    expect(box1).not.toBeChecked();
    expect(waste.getByRole("checkbox", { name: BLANK.text })).toHaveAccessibleDescription("114 統測・這句有挖空");
    expect(waste.getByText("wasteful").tagName).toBe("MARK");
    expect(waste.getByText("還有 3 句沒列出來。")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: GIVE_UP.text })).toHaveAccessibleDescription("113 學測 第 31–34 題・整題");
    expect(screen.getByText("歷屆試題沒有出現「reuse」。")).toBeInTheDocument();
    expect(screen.queryByText(/已選/)).not.toBeInTheDocument();
  });

  it("asks nothing without a word, or with something that is not one", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({});
    await pick(user, FIND);
    expect(screen.getByRole("alert")).toHaveTextContent("請至少填一個字，或請 Manna 從文章挑。");
    await user.type(box(), "浪費");
    await pick(user, FIND);
    expect(screen.getByRole("alert")).toHaveTextContent("「浪費」不是英文單字或片語。");
    expect(api.callsTo("POST", SEARCH)).toHaveLength(0);
  });

  it("says it is searching, then shows the server's message alone", async () => {
    let finish: (value: ExampleResults) => void = () => {};
    mockApi(routes({ [`POST ${SEARCH}`]: () => new Promise<ExampleResults>((r) => (finish = r)) }));
    const user = userEvent.setup();
    open({ words: "waste" });
    await pick(user, FIND);
    expect(screen.getByRole("status")).toHaveTextContent("正在找例句…");
    expect(screen.getByRole("button", { name: FIND })).toBeDisabled();
    const message = "平台教材裡還沒有學測或統測的英文試題。";
    finish(answer([{ word: "waste", shelves: shelves({}, {}, message) }]));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(message));
    expect(screen.queryByText(/歷屆試題沒有出現/)).not.toBeInTheDocument();
  });

  it("says why a search failed", async () => {
    mockApi(routes({ [`POST ${SEARCH}`]: respond(500, { error: { code: "internal", message: "伺服器出錯了" } }) }));
    const user = userEvent.setup();
    open({ words: "waste" });
    await pick(user, FIND);
    expect(await screen.findByRole("alert")).toHaveTextContent("伺服器出錯了");
    expect(rows()).toHaveLength(0);
  });

  it("stops at 20 ticks", async () => {
    const many = Array.from({ length: 21 }, (_, i) => hit(i + 1, "Never ", "waste", ` item number ${i}.`));
    mockApi(routes({ [`POST ${SEARCH}`]: onExams("waste", many) }));
    const user = userEvent.setup();
    open({ words: "waste", realPicks: many.slice(0, 19).map(({ parts: _parts, ...h }) => ({ ...h, word: "waste", source: "exam" })) });
    await pick(user, FIND);
    // The 19 ticked ones stay in sight; the two others are behind 再看.
    await pick(user, "再看 2 句");
    await waitFor(() => expect(rows().filter((r) => r.closest("fieldset"))).toHaveLength(21));
    expect(screen.getByText("已選 19 句")).toBeInTheDocument();
    await user.click(await row(many[19]!.text));
    expect(screen.getByText("已選 20 句，最多選 20 句")).toBeInTheDocument();
    expect(await row(many[20]!.text)).toBeDisabled();
    expect(await row(many[0]!.text)).toBeEnabled();
  });

  it("sends an exam pick as before, keeps the ticks through 改 and a reload, and drops removed words", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const view = open({ words: "waste\ngive up\nreuse" });
    await pick(user, FIND);
    await user.click(await row(WASTE.text));
    await user.click(await row(GIVE_UP.text));
    await pick(user, "好了");
    expect(rowOf("要教的字")).toHaveTextContent("例句 2 句");

    view.unmount();
    renderApp("/");
    await screen.findByRole("heading", { name: "可以開始了" });
    await pick(user, "改要教的字");
    expect(await row(WASTE.text)).toBeChecked();
    expect(screen.getByText("已選 2 句")).toBeInTheDocument();

    await user.clear(box());
    await user.type(box(), "waste\nreuse");
    expect(screen.queryByRole("checkbox", { name: GIVE_UP.text })).not.toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: WASTE.text })).toBeChecked();
    expect(screen.getByText("已選 1 句")).toBeInTheDocument();
    await pick(user, "好了");
    expect(rowOf("要教的字")).toHaveTextContent("例句 1 句");

    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({
      options: { words: ["waste", "reuse"] },
    });
    expect((api.lastBody("POST", SESSIONS) as { options: { real_examples: unknown } }).options.real_examples).toEqual([
      { material_id: 12, text: WASTE.text, word: "waste" },
    ]);
  });

  it("puts the ticks back with 不改了", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open({ words: "waste" });
    await pick(user, FIND);
    await user.click(await row(WASTE.text));
    await pick(user, "好了");
    await pick(user, "改要教的字");
    await user.click(await row(BLANK.text));
    await pick(user, "不改了");
    expect(rowOf("要教的字")).toHaveTextContent("例句 1 句");
  });
});

describe("the pattern card", () => {
  const FOUND = hit(21, "They ", "found that", " the bridge was closed.");

  it("searches the pattern, ticks at most 6, and drops the ticks of another pattern", async () => {
    const many = Array.from({ length: 7 }, (_, i) => hit(i + 1, "We ", "found that", ` door ${i} was shut.`));
    const api = mockApi(routes({ [`POST ${SEARCH}`]: forPattern(many) }));
    const user = userEvent.setup();
    open({ sheetKind: "pattern", pattern: "found  that" });
    await pick(user, FIND);
    await screen.findByRole("group", { name: "例句" });
    expect(api.lastBody("POST", SEARCH)).toEqual({ pattern: "found that" });
    for (const h of many.slice(0, 6)) await user.click(await row(h.text));
    expect(screen.getByText("已選 6 句，最多選 6 句")).toBeInTheDocument();
    expect(await row(many[6]!.text)).toBeDisabled();

    await user.type(screen.getByRole("textbox", { name: "句型" }), " it");
    expect(rows()).toHaveLength(0);
    expect(screen.queryByText(/已選/)).not.toBeInTheDocument();
  });

  it("says the pattern has no hit, and asks nothing without a pattern", async () => {
    const api = mockApi(routes({ [`POST ${SEARCH}`]: forPattern([]) }));
    const user = userEvent.setup();
    open({ sheetKind: "pattern" });
    await pick(user, FIND);
    expect(screen.getByRole("alert")).toHaveTextContent("請先填這次要教的句型。");
    expect(api.callsTo("POST", SEARCH)).toHaveLength(0);
    await user.type(screen.getByRole("textbox", { name: "句型" }), "found that");
    await pick(user, FIND);
    expect(await screen.findByText("歷屆試題沒有出現這個句型。")).toBeInTheDocument();
  });

  it("tells the rule and the request how many and which were picked", async () => {
    const api = mockApi(routes({ [`POST ${SEARCH}`]: forPattern([FOUND]) }));
    const user = userEvent.setup();
    open({ sheetKind: "pattern", pattern: "found that" });
    await pick(user, FIND);
    await user.click(await row(FOUND.text));
    await pick(user, "好了");
    await screen.findByDisplayValue("f");
    expect(api.lastBody("POST", RULE)).toMatchObject({ pattern: "found that", real_examples: 1 });
    await pick(user, "就用這個");
    expect(rowOf("句型")).toHaveTextContent("例句 1 句");
    expect(loadHomeDraft("default")?.realPicks).toHaveLength(1);
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect((api.lastBody("POST", SESSIONS) as { options: { real_examples: unknown } }).options.real_examples).toEqual([
      { material_id: 21, text: FOUND.text },
    ]);
  });
});

describe("the settings page", () => {
  const WS = "/api/worksheets/5";
  const stored = (h: ExampleHit, word?: string): RealExample => {
    const { parts: _parts, level: _level, before: _before, after: _after, ...rest } = h;
    return { ...rest, ...(word ? { word } : {}) };
  };
  const server = (settings: Parameters<typeof worksheetState>[0], extra: Record<string, unknown> = {}) => {
    const state = worksheetState(settings);
    return mockWorksheetApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state,
      [`PUT ${WS}`]: state,
      [`POST ${WS}/generate`]: state,
      [`POST ${SEARCH}`]: forWords,
      ...extra,
    });
  };
  const saved = (api: ReturnType<typeof server>) => (api.lastBody("PUT", WS) as SaveWorksheetRequest).settings;

  it("shows the stored picks ticked and saves what she changes", async () => {
    const api = server({
      settings: { ...emptySettings(), output: "vocabulary", words: ["waste"], real_examples: [stored(WASTE, "waste")] },
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await row(WASTE.text)).toBeChecked();
    expect(await row(WASTE.text)).toHaveAccessibleDescription("114 統測 第 12 題");
    await pick(user, FIND);
    await user.click(await row(BLANK.text));
    await pick(user, "產生單字學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    expect(saved(api)?.real_examples).toEqual([
      { material_id: 12, text: WASTE.text, word: "waste" },
      { material_id: 13, text: BLANK.text, word: "waste" },
    ]);
  });

  it("saves an empty list when the last one is unticked", async () => {
    const api = server({
      settings: { ...emptySettings(), output: "vocabulary", words: ["waste"], real_examples: [stored(WASTE, "waste")] },
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await user.click(await row(WASTE.text));
    expect(await row(WASTE.text)).not.toBeChecked();
    await pick(user, "產生單字學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    expect(saved(api)?.real_examples).toEqual([]);
  });

  it("does not send the old pattern's picks with another pattern", async () => {
    const found = hit(21, "They ", "found that", " the bridge was closed.");
    const ask = { pattern: "found that", examples: [], form: "f", meaning: "m", function: "u", approach: "discover" as const };
    const api = server({
      settings: { ...emptySettings(), output: "pattern", pattern: ask, real_examples: [stored(found)] },
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await row(found.text)).toBeChecked();
    await user.type(screen.getByRole("textbox", { name: "句型" }), " it");
    expect(rows().filter((r) => r.closest(".real-examples"))).toHaveLength(0);
    await pick(user, "產生句型學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    expect(saved(api)?.real_examples).toEqual([]);
  });
});

describe("the four shelves", () => {
  const WS_WORDS = { words: "waste" };
  const eleven = Array.from({ length: 11 }, (_, i) => corpus(`tatoeba:${i + 1}`, "They ", "waste", ` thing number ${i}.`));

  it("shows the first shelf with a hit, switches without asking again and keeps the choice", async () => {
    const api = mockApi(routes({ [`POST ${SEARCH}`]: answer([{ word: "waste", shelves: shelves({ daily: [DAILY], articles: [ARTICLE] }) }]) }));
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    expect(await screen.findByRole("radiogroup", { name: "例句來源" })).toBeInTheDocument();
    expect(shelf(/日常短句/)).toBeChecked();
    expect(shelf(/歷屆試題/)).toHaveAccessibleName("歷屆試題（0）");
    expect(await row(DAILY.text)).toHaveAccessibleDescription("CK・Tatoeba・用字到第 3 級");
    expect(screen.getByRole("link", { name: "授權條款：CC BY 2.0 FR" })).toHaveAttribute("href", DAILY.credit!.licence_url);
    expect(screen.getByText("級別依大考中心高中英文參考詞彙表比對，不是官方的難度評定。")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: ARTICLE.text })).not.toBeInTheDocument();

    await user.click(shelf(/歷屆試題/));
    expect(screen.getByText("歷屆試題沒有出現「waste」。")).toBeInTheDocument();
    expect(screen.queryByText(/級別依大考中心/)).not.toBeInTheDocument();
    await user.click(shelf(/文章/));
    // The author that is the site is said once; no level, none said.
    expect(await row(ARTICLE.text)).toHaveAccessibleDescription("Heat in the city・Wikinews");
    expect(api.callsTo("POST", SEARCH)).toHaveLength(1);

    await pick(user, FIND);
    await waitFor(() => expect(api.callsTo("POST", SEARCH)).toHaveLength(2));
    await waitFor(() => expect(screen.queryByText("正在找例句…")).not.toBeInTheDocument());
    expect(shelf(/文章/)).toBeChecked();
  });

  it("has 文章 for Global Voices and VOA and 文學 for books, each with its title and terms", async () => {
    const found = shelves({ articles: [ARTICLE, VOICES, VOA], stories: [BOOK] });
    const api = mockApi(routes({ [`POST ${SEARCH}`]: answer([{ word: "waste", shelves: found }]) }));
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    const tabs = within(await screen.findByRole("radiogroup", { name: "例句來源" })).getAllByRole("radio");
    expect(tabs.map((tab) => tab.closest("label")!.textContent)).toEqual([
      "歷屆試題（0）",
      "日常短句（0）",
      "文章（3）",
      "文學（1）",
    ]);
    expect(await row(VOICES.text)).toHaveAccessibleDescription("Saving water・Ann Lee・Global Voices・用字到第 3 級");
    expect(screen.getByRole("link", { name: "授權條款：CC BY 3.0" })).toBeInTheDocument();
    expect(await row(VOA.text)).toHaveAccessibleDescription(
      "NASA Announces Moon Mission Astronauts・VOA Learning English・Public domain・用字到第 3 級",
    );
    await user.click(await row(VOICES.text));
    await user.click(await row(VOA.text));

    await user.click(shelf(/文學/));
    expect(await row(BOOK.text)).toHaveAccessibleDescription(
      "Alice's Adventures in Wonderland・Lewis Carroll・gutenberg.org・Public domain・用字到第 3 級",
    );
    await user.click(await row(BOOK.text));
    expect(screen.getByText("已選 3 句（文章 2、文學 1）")).toBeInTheDocument();
    // The book asks for no source; VOA does, though it is in the public domain.
    expect(screen.getByRole("checkbox", { name: "加入來源註記" })).toHaveAccessibleDescription(/選了 2 句/);

    await pick(user, "好了");
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect((api.lastBody("POST", SESSIONS) as { options: { real_examples: unknown } }).options.real_examples).toEqual([
      { source: "global_voices", key: VOICES.key, text: VOICES.text, word: "waste" },
      { source: "voa", key: VOA.key, text: VOA.text, word: "waste" },
      { source: "gutenberg", key: BOOK.key, text: BOOK.text, word: "waste" },
    ]);
  });

  it("shows an answer of three shelves kept in a draft: nothing on the missing one", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    const three = shelves({ daily: [DAILY] }).slice(0, 3);
    open({
      words: "waste",
      exampleSearch: { pattern: null, message: null, failed: false, groups: [{ word: "waste", shelves: three }] },
    });
    expect(await row(DAILY.text)).toBeInTheDocument();
    await user.click(shelf(/文學/));
    expect(shelf(/文學/)).toHaveAccessibleName("文學（0）");
    expect(screen.getByText("文學沒有出現「waste」。")).toBeInTheDocument();
  });

  it("lists 8, then the rest with 再看 N 句 and the focus on the first of them", async () => {
    mockApi(routes({ [`POST ${SEARCH}`]: answer([{ word: "waste", shelves: shelves({ daily: eleven }, { daily: 5 }) }]) }));
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    expect(await screen.findByRole("radio", { name: "日常短句（16）" })).toBeChecked();
    expect(rows()).toHaveLength(8);
    expect(screen.getByText("還有 5 句沒列出來。")).toBeInTheDocument();
    await pick(user, "再看 3 句");
    expect(rows()).toHaveLength(11);
    expect(await row(eleven[8]!.text)).toHaveFocus();
    expect(screen.queryByRole("button", { name: /再看/ })).not.toBeInTheDocument();
  });

  it("counts the picks of two shelves and sends each as the server reads it", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    await user.click(await row(WASTE.text));
    expect(screen.getByText("已選 1 句")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "加入來源註記" })).not.toBeInTheDocument();

    await user.click(shelf(/日常短句/));
    expect(screen.queryByRole("checkbox", { name: WASTE.text })).not.toBeInTheDocument();
    await user.click(await row(DAILY.text));
    expect(screen.getByText("已選 2 句（歷屆試題 1、日常短句 1）")).toBeInTheDocument();
    const note = screen.getByRole("checkbox", { name: "加入來源註記" });
    expect(note).not.toBeChecked();
    expect(note).toHaveAccessibleDescription(
      "選了 1 句需要註明出處的例句，發給學生或公開分享時，請勾選「加入來源註記」。",
    );
    await user.click(note);
    expect(note).not.toHaveAccessibleDescription();
    // Ticked later: the note is taken too.
    await user.click(shelf(/文章/));
    await user.click(await row(ARTICLE.text));
    expect(note).toBeChecked();
    expect(screen.getByText("已選 3 句（歷屆試題 1、日常短句 1、文章 1）")).toBeInTheDocument();

    await pick(user, "好了");
    expect(rowOf("要教的字")).toHaveTextContent("例句 3 句");
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect((api.lastBody("POST", SESSIONS) as { options: { real_examples: unknown } }).options.real_examples).toEqual([
      { material_id: 12, text: WASTE.text, word: "waste" },
      { source: "tatoeba", key: "tatoeba:1276", text: DAILY.text, word: "waste", note: true },
      { source: "gum", key: "gum:news:4", text: ARTICLE.text, word: "waste", note: true },
    ]);
  });

  it("has a page link and the sentences around, neither of which ticks", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    await user.click(await screen.findByRole("radio", { name: /文章/ }));
    const link = screen.getByRole("link", { name: `看原文：${ARTICLE.text}` });
    expect(link).toHaveAttribute("href", "https://en.wikinews.org/wiki/Heat");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener");
    expect(link.closest("label")).toBeNull();
    const around = screen.getByText("看前後文");
    expect(around.closest("label")).toBeNull();
    await user.click(around);
    expect(around.closest("details")).toHaveAttribute("open");
    expect(around.closest("details")!.querySelector("p")).toHaveTextContent(
      `Winter is long. ${ARTICLE.text} Pipes could save it.`,
    );
    expect(await row(ARTICLE.text)).not.toBeChecked();
    expect(screen.queryByRole("button", { name: /^隱藏/ })).not.toBeInTheDocument();
  });

  it("lets a knowledge-base manager hide a sentence, which unticks it, and bring it back", async () => {
    const api = mockApi(
      routes({
        "GET /api/me": kbManager,
        [`PUT ${HIDDEN}`]: (call: { body: unknown }) => call.body,
      }),
    );
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    await screen.findByRole("group", { name: "waste" });
    // Exam sentences cannot be hidden.
    expect(screen.queryByRole("button", { name: /^隱藏/ })).not.toBeInTheDocument();
    await user.click(shelf(/日常短句/));
    await user.click(await row(DAILY.text));
    await pick(user, `隱藏：${DAILY.text}`);
    expect(await screen.findByText("已隱藏，老師找不到這一句了。")).toBeInTheDocument();
    expect(api.lastBody("PUT", HIDDEN)).toEqual({ key: "tatoeba:1276", hidden: true });
    expect(await row(DAILY.text)).not.toBeChecked();
    expect(await row(DAILY.text)).toBeDisabled();
    expect(screen.queryByText(/已選/)).not.toBeInTheDocument();
    await pick(user, `復原：${DAILY.text}`);
    await waitFor(() => expect(screen.queryByText("已隱藏，老師找不到這一句了。")).not.toBeInTheDocument());
    expect(api.lastBody("PUT", HIDDEN)).toEqual({ key: "tatoeba:1276", hidden: false });
    expect(await row(DAILY.text)).toBeEnabled();
  });

  it("says at the row why hiding failed", async () => {
    mockApi(
      routes({
        "GET /api/me": kbManager,
        [`PUT ${HIDDEN}`]: respond(404, { error: { code: "not_found", message: "找不到這個例句。" } }),
      }),
    );
    const user = userEvent.setup();
    open(WS_WORDS);
    await pick(user, FIND);
    await user.click(await screen.findByRole("radio", { name: /日常短句/ }));
    await pick(user, `隱藏：${DAILY.text}`);
    expect(await screen.findByRole("alert")).toHaveTextContent("找不到這個例句。");
  });

  it("reads a draft of the old shape: picks are exams', the old answer is dropped", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    const old = { material_id: 12, text: WASTE.text, word: "waste", kind: "sentence", blank: false, label: "114 統測", no: "" };
    open({
      words: "waste",
      realPicks: [old as RealExample],
      exampleSearch: { pattern: null, message: null, failed: false, groups: [{ word: "waste", more: 0, hits: [WASTE] }] } as never,
    });
    expect(await row(WASTE.text)).toBeChecked();
    expect(rows()).toHaveLength(1);
    expect(screen.queryByRole("radiogroup", { name: "例句來源" })).not.toBeInTheDocument();
    expect(loadHomeDraft("default")?.realPicks?.[0]?.source).toBe("exam");
    await user.click(await row(WASTE.text));
    expect(await row(WASTE.text)).not.toBeChecked();
  });
});

describe("the settings page with corpus picks", () => {
  const WS = "/api/worksheets/5";
  const stored = (h: ExampleHit, note: boolean): RealExample => {
    const { parts: _parts, level: _level, before: _before, after: _after, ...rest } = h;
    return { ...rest, word: "waste", note };
  };

  it.each([
    [true, true],
    [false, false],
  ])("shows the stored 來源註記 (second noted: %s)", async (second, ticked) => {
    const settings = {
      ...emptySettings(),
      output: "vocabulary" as const,
      words: ["waste"],
      real_examples: [stored(DAILY, true), stored(ARTICLE, second)],
    };
    const state = worksheetState({ settings });
    const api = mockWorksheetApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state,
      [`PUT ${WS}`]: state,
      [`POST ${WS}/generate`]: state,
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const note = await screen.findByRole("checkbox", { name: "加入來源註記" });
    expect(note).toHaveProperty("checked", ticked);
    // Before a search every ticked one is listed, whatever its shelf.
    expect(await row(DAILY.text)).toBeChecked();
    expect(await row(ARTICLE.text)).toBeChecked();
    await user.click(note);
    await pick(user, "產生單字學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    const sent = (api.lastBody("PUT", WS) as SaveWorksheetRequest).settings?.real_examples;
    const wire = (h: ExampleHit) => ({
      source: h.source,
      key: h.key,
      text: h.text,
      word: "waste",
      ...(ticked ? {} : { note: true }),
    });
    expect(sent).toEqual([wire(DAILY), wire(ARTICLE)]);
  });
});

describe("the rule card's note", () => {
  const none = "這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。";

  it("follows the sentences ticked or unticked after the rule was written", () => {
    expect(ruleNote(none, 0, 0)).toBe(none);
    const exams = "這篇文章裡沒有這個句型，會用你選的例句。";
    expect(ruleNote(none, 2, 0)).toBe(exams);
    expect(ruleNote(none, 2, 1)).toBe("這篇文章裡沒有這個句型，會用你貼的課本例句和選的例句。");
    expect(ruleNote(exams, 0, 0)).toBe("這篇文章裡沒有這個句型。");
    // Anything else is left as it is.
    expect(ruleNote("Manna 現在很忙，請再試一次。", 2, 0)).toBe("Manna 現在很忙，請再試一次。");
    expect(ruleNote(null, 2, 0)).toBeNull();
  });
});
