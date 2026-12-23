// 找歷屆試題例句 (#643): searching and ticking on the two cards and on the settings page, and what is sent.
// Every sentence here is made up.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { ExamGroup, ExamHit, ExamSentenceResult, RealExample, SaveWorksheetRequest } from "../api/types";
import { emptyHomeDraft, loadHomeDraft, saveHomeDraft, type HomeDraft } from "../lib/longMaterial";
import { ruleNote } from "../lib/realExamples";
import { emptySettings } from "../lib/worksheet";
import { mockWorksheetApi, prepSession } from "../test/fixtures/prep";
import { worksheetState } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const SEARCH = "/api/exam-sentences";
const SESSIONS = "/api/prep-sessions";
const RULE = "/api/pattern-rule";
const TEXT = "We should not waste water.";
const FIND = "找歷屆試題";

const hit = (material_id: number, before: string, found: string, after: string, more: Partial<ExamHit> = {}): ExamHit => ({
  material_id,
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
  ...more,
});

const WASTE = hit(12, "The ", "wasteful", " use of water worries many towns.");
const BLANK = hit(13, "Do not ", "waste", " the __6__ we share.", { blank: true, no: "" });
const GIVE_UP = hit(14, "She did not ", "give up", " after the long race.", {
  kind: "question",
  label: "113 學測",
  no: "第 31–34 題",
});

const answer = (groups: ExamGroup[], message: string | null = null): ExamSentenceResult => ({
  papers: 24,
  message,
  groups,
});
const forWords = answer([
  { word: "waste", more: 3, hits: [WASTE, BLANK] },
  { word: "give up", more: 0, hits: [GIVE_UP] },
  { word: "reuse", more: 0, hits: [] },
]);
const forPattern = (hits: ExamHit[]) => answer([{ word: null, more: 0, hits }]);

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
    let finish: (value: ExamSentenceResult) => void = () => {};
    mockApi(routes({ [`POST ${SEARCH}`]: () => new Promise<ExamSentenceResult>((r) => (finish = r)) }));
    const user = userEvent.setup();
    open({ words: "waste" });
    await pick(user, FIND);
    expect(screen.getByRole("status")).toHaveTextContent("正在找歷屆試題…");
    expect(screen.getByRole("button", { name: FIND })).toBeDisabled();
    const message = "平台教材裡還沒有學測或統測的英文試題。";
    finish(answer([{ word: "waste", more: 0, hits: [] }], message));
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
    mockApi(routes({ [`POST ${SEARCH}`]: answer([{ word: "waste", more: 0, hits: many }]) }));
    const user = userEvent.setup();
    open({ words: "waste", realPicks: many.slice(0, 19).map(({ parts: _parts, ...h }) => ({ ...h, word: "waste", source: "exam" })) });
    await pick(user, FIND);
    await waitFor(() => expect(rows()).toHaveLength(21));
    expect(screen.getByText("已選 19 句")).toBeInTheDocument();
    await user.click(await row(many[19]!.text));
    expect(screen.getByText("已選 20 句，最多選 20 句")).toBeInTheDocument();
    expect(await row(many[20]!.text)).toBeDisabled();
    expect(await row(many[0]!.text)).toBeEnabled();
  });

  it("sends only material_id, text and word, keeps the ticks through 改 and a reload, and drops removed words", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const view = open({ words: "waste\ngive up\nreuse" });
    await pick(user, FIND);
    await user.click(await row(WASTE.text));
    await user.click(await row(GIVE_UP.text));
    await pick(user, "好了");
    expect(rowOf("要教的字")).toHaveTextContent("歷屆試題 2 句");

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
    expect(rowOf("要教的字")).toHaveTextContent("歷屆試題 1 句");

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
    expect(rowOf("要教的字")).toHaveTextContent("歷屆試題 1 句");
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
    await screen.findByRole("group", { name: "歷屆試題例句" });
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
    expect(rowOf("句型")).toHaveTextContent("歷屆試題 1 句");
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
  const stored = (h: ExamHit, word?: string): RealExample => {
    const { parts: _parts, ...rest } = h;
    return { ...rest, ...(word ? { word } : {}), source: "exam" };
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

describe("the rule card's note", () => {
  const none = "這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。";

  it("follows the sentences ticked or unticked after the rule was written", () => {
    expect(ruleNote(none, 0, 0)).toBe(none);
    const exams = "這篇文章裡沒有這個句型，會用你選的歷屆試題句子。";
    expect(ruleNote(none, 2, 0)).toBe(exams);
    expect(ruleNote(none, 2, 1)).toBe("這篇文章裡沒有這個句型，會用你貼的課本例句和選的歷屆試題句子。");
    expect(ruleNote(exams, 0, 0)).toBe("這篇文章裡沒有這個句型。");
    // Anything else is left as it is.
    expect(ruleNote("Manna 現在很忙，請再試一次。", 2, 0)).toBe("Manna 現在很忙，請再試一次。");
    expect(ruleNote(null, 2, 0)).toBeNull();
  });
});
