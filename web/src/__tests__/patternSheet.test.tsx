// 句型學習單 (#642): the two cards in 「Manna 幫我設計」, what is sent, the follow-ups, the settings page and
// the editor's notes.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { PatternRuleResult, PatternSuggestionResult, SaveWorksheetRequest, WorksheetState } from "../api/types";
import { OUTPUT_LABEL } from "../lib/bloom";
import { draftFromSession, emptyHomeDraft, loadHomeDraft, saveHomeDraft, type HomeDraft } from "../lib/longMaterial";
import { KIND_LABEL, NEXT_LABEL, isWorksheetKind } from "../lib/prep";
import { emptySettings } from "../lib/worksheet";
import { prepSession, prepTurn, mockWorksheetApi } from "../test/fixtures/prep";
import { wsBlock, worksheetContent, worksheetState } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";
import { outputLabel } from "../components/community/labels";

const SESSIONS = "/api/prep-sessions";
const SUGGEST = "/api/pattern-suggestions";
const RULE = "/api/pattern-rule";
const PATTERN = "這次要教哪個句型？";
const CHECK = "句型的規則這樣寫對嗎？";
const LAST = "可以開始了";
const TEXT = "The box was so heavy that I could not lift it.";

type User = ReturnType<typeof userEvent.setup>;

const ruleAnswer = (change: Partial<PatternRuleResult> = {}): PatternRuleResult => ({
  status: "shown",
  message: null,
  form: "Put so before an adjective, then add that and a full sentence.",
  meaning: "One thing is so strong that another thing happens.",
  function: "We use this pattern to say what happens because of something.",
  article_sentences: [TEXT],
  in_article: true,
  ...change,
});
const suggestions: PatternSuggestionResult = {
  status: "shown",
  message: null,
  patterns: [
    { pattern: "so + adj. + that", sentences: [TEXT], reason_zh: "說明結果很常用" },
    { pattern: "could not + V", sentences: ["I could not lift it."], reason_zh: "表達做不到" },
  ],
};

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  "POST /api/materials/split-preview": { paragraph_count: 1 },
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  [`POST ${SUGGEST}`]: suggestions,
  [`POST ${RULE}`]: ruleAnswer(),
  ...extra,
});

const pasted: HomeDraft = {
  ...emptyHomeDraft(),
  clicked: { tool: "worksheet" },
  choice: { way: "paste", picked: null, title: "", text: TEXT },
};

function open(draft: Partial<HomeDraft> = {}) {
  saveHomeDraft("default", { ...pasted, sheetKind: "pattern", ...draft });
  return renderApp("/");
}

const heading = (name: string) => screen.findByRole("heading", { name });
const patternBox = () => screen.getByRole("textbox", { name: "句型" });
const field = (name: string) => screen.getByRole("textbox", { name });
const rowOf = (label: string) => screen.getByRole("button", { name: `改${label}` }).closest("li")!;
const pick = async (user: User, name: string) => user.click(await screen.findByRole("button", { name }));
const formValue = () => field("形式（form）");

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  signIn();
});

describe("from the article to the request", () => {
  it("sends the pattern, the confirmed rule and 自己找規則, and nothing of the other sheets", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    saveHomeDraft("default", { ...pasted, count: "10", formats: ["選擇題"], words: "waste" });
    renderApp("/");
    const kinds = within(await screen.findByRole("region", { name: "這次要做哪一種？" }));
    expect(kinds.getAllByRole("button").map((b) => b.textContent)).toEqual([
      expect.stringContaining("閱讀學習單"),
      expect.stringContaining("單字學習單"),
      expect.stringContaining("句型學習單"),
    ]);
    expect(kinds.getByRole("button", { name: "句型學習單" })).toHaveAccessibleDescription("教一個句型，從例句找規則到自己用");
    await pick(user, "句型學習單");
    expect(await heading(PATTERN)).toHaveFocus();
    expect(screen.getByText("第 3 題，共 4 題")).toBeInTheDocument();
    expect(patternBox()).toHaveAttribute("placeholder", "例如 so + adj. + that…");
    expect(screen.getByRole("radio", { name: "自己找規則" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "自己找規則" })).toHaveAccessibleDescription("先看例句，自己寫出規則，再對照");
    await user.type(patternBox(), "so + adj. + that");
    await user.type(field("課本例句（可以不貼）"), "It was so hot that we swam.\n\n");
    await pick(user, "好了");

    expect(await heading(CHECK)).toHaveFocus();
    await waitFor(() => expect(formValue()).toHaveValue("Put so before an adjective, then add that and a full sentence."));
    expect(api.lastBody("POST", RULE)).toEqual({
      material: { title: "", text: TEXT },
      pattern: "so + adj. + that",
      examples: ["It was so hot that we swam."],
    });
    expect(within(screen.getByRole("list", { name: "文章裡的句子" })).getByText(TEXT)).toBeInTheDocument();
    await user.clear(field("意思（meaning）"));
    await user.type(field("意思（meaning）"), "so much that something happens");
    await pick(user, "就用這個");

    expect(await heading(LAST)).toHaveFocus();
    expect(rowOf("句型")).toHaveTextContent("so + adj. + that");
    expect(rowOf("規則")).toHaveTextContent("已確認");
    expect(rowOf("做法")).toHaveTextContent("自己找規則");
    const settings = within(screen.getByRole("list", { name: "這次的設定" }));
    for (const label of ["題數", "思考層次（Bloom）", "題型", "需要配圖", "加選活動"]) {
      expect(settings.queryByText(label)).not.toBeInTheDocument();
    }
    expect(screen.getByRole("textbox", { name: /還有要交代/ })).toHaveAttribute("placeholder", "例如：例句多用校園生活的情境");
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toEqual({
      entry: "home",
      kind: "pattern",
      request: "句型學習單",
      material: { title: "", text: TEXT },
      options: {
        pattern: {
          pattern: "so + adj. + that",
          examples: ["It was so hot that we swam."],
          form: "Put so before an adjective, then add that and a full sentence.",
          meaning: "so much that something happens",
          function: "We use this pattern to say what happens because of something.",
          approach: "discover",
        },
      },
    });
    expect(api.callsTo("POST", "/api/objective-drafts")).toHaveLength(0);
  });

  it("sends 先看規則再練習, chosen again through the 做法 row without asking again", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open({ pattern: "so … that", patternDone: true });
    await waitFor(() => expect(formValue()).not.toHaveValue(""));
    await pick(user, "就用這個");
    await pick(user, "改做法");
    await user.click(screen.getByRole("radio", { name: "先看規則再練習" }));
    await pick(user, "好了");
    expect(await heading(LAST)).toBeInTheDocument();
    expect(rowOf("做法")).toHaveTextContent("先看規則再練習");
    await pick(user, "開始產生");
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ options: { pattern: { approach: "rule_first", examples: [] } } });
    expect(api.callsTo("POST", RULE)).toHaveLength(1);
  });

  it("says why 好了 is refused, also by Enter", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    open();
    await pick(user, "好了");
    expect(screen.getByRole("alert")).toHaveTextContent("請先填這次要教的句型。");
    await user.type(patternBox(), "假設語氣{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("句型要有英文字母");
    expect(screen.queryByRole("heading", { name: CHECK })).not.toBeInTheDocument();
  });
});

describe("請 Manna 從文章挑 a pattern", () => {
  it("offers them as radios and fills the input with the picked one", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    open();
    await pick(user, "請 Manna 從文章挑");
    const list = within(await screen.findByRole("group", { name: "Manna 挑的句型" }));
    expect(api.lastBody("POST", SUGGEST)).toEqual({ material: { title: "", text: TEXT } });
    expect(list.getByText("說明結果很常用")).toBeInTheDocument();
    expect(list.getByText("I could not lift it.")).toBeInTheDocument();
    await user.click(list.getByRole("radio", { name: "could not + V" }));
    expect(patternBox()).toHaveValue("could not + V");
    await user.click(list.getByRole("radio", { name: "so + adj. + that" }));
    expect(patternBox()).toHaveValue("so + adj. + that");
  });

  it.each([
    [{ status: "shown", message: "這篇文章找不到適合教的句型，請自己填。", patterns: [] }, "status"],
    [{ status: "timeout", message: "Manna 這次花太久了。", patterns: [] }, "alert"],
  ] as const)("shows the message of $status, and typing still works", async (result, role) => {
    mockApi(routes({ [`POST ${SUGGEST}`]: result }));
    const user = userEvent.setup();
    open();
    await pick(user, "請 Manna 從文章挑");
    expect(await screen.findByRole(role)).toHaveTextContent(result.message);
    expect(screen.queryByRole("group", { name: "Manna 挑的句型" })).not.toBeInTheDocument();
    await user.type(patternBox(), "so that{Enter}");
    expect(await heading(CHECK)).toBeInTheDocument();
  });

  it("drops a late answer when the article changes; the typed pattern stays", async () => {
    let finish: (value: PatternSuggestionResult) => void = () => {};
    mockApi(routes({ [`POST ${SUGGEST}`]: () => new Promise<PatternSuggestionResult>((r) => (finish = r)) }));
    const user = userEvent.setup();
    open({ pattern: "so that" });
    await pick(user, "請 Manna 從文章挑");
    expect(screen.getByRole("status")).toHaveTextContent("Manna 正在讀文章…");
    await pick(user, "改文章");
    await pick(user, "用範例試試");
    await heading(PATTERN);
    finish(suggestions);
    await waitFor(() => expect(screen.queryByRole("status")).not.toBeInTheDocument());
    expect(screen.queryByRole("group", { name: "Manna 挑的句型" })).not.toBeInTheDocument();
    expect(patternBox()).toHaveValue("so that");
  });
});

describe("the rule card", () => {
  const atRule = { pattern: "so that", patternDone: true };

  it("says Manna is working, and that the article does not have the pattern", async () => {
    let finish: (value: PatternRuleResult) => void = () => {};
    mockApi(routes({ [`POST ${RULE}`]: () => new Promise<PatternRuleResult>((r) => (finish = r)) }));
    open(atRule);
    expect(await screen.findByRole("status")).toHaveTextContent("Manna 正在整理這個句型…");
    const message = "這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。";
    finish(ruleAnswer({ message, in_article: false, article_sentences: [] }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(message));
    expect(screen.queryByRole("list", { name: "文章裡的句子" })).not.toBeInTheDocument();
  });

  it.each([
    [ruleAnswer({ status: "error", message: "Manna 這次出錯了。" }), "Manna 這次出錯了。"],
    [respond(500, { error: { code: "internal", message: "伺服器出錯了" } }), "伺服器出錯了"],
  ])("leaves empty fields to fill in by hand when Manna fails", async (answer, message) => {
    mockApi(routes({ [`POST ${RULE}`]: answer }));
    const user = userEvent.setup();
    open(atRule);
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(formValue()).toHaveValue("");
    await pick(user, "就用這個");
    expect(screen.getByText("形式、意思、用法都要填。")).toHaveAttribute("role", "alert");
    await user.type(formValue(), "so that");
    await user.type(field("意思（meaning）"), "a purpose");
    await user.type(field("用法（function）"), "say why");
    await pick(user, "就用這個");
    expect(await heading(LAST)).toBeInTheDocument();
  });

  it("asks again for another pattern or other sentences, not otherwise, and 重新整理 replaces", async () => {
    let n = 0;
    const api = mockApi(routes({ [`POST ${RULE}`]: () => ruleAnswer({ form: `form ${++n}` }) }));
    const user = userEvent.setup();
    open(atRule);
    await waitFor(() => expect(formValue()).toHaveValue("form 1"));
    await user.clear(formValue());
    await user.type(formValue(), "my form");
    await pick(user, "就用這個");

    // Opened and left without a change.
    await pick(user, "改句型");
    await pick(user, "好了");
    await pick(user, "改規則");
    expect(formValue()).toHaveValue("my form");
    await pick(user, "不改了");
    expect(api.callsTo("POST", RULE)).toHaveLength(1);

    // Other textbook sentences: asked again, what the teacher wrote stays.
    await pick(user, "改句型");
    await user.type(field("課本例句（可以不貼）"), "We left so that we could rest.");
    await pick(user, "好了");
    await waitFor(() => expect(api.callsTo("POST", RULE)).toHaveLength(2));
    await waitFor(() => expect(formValue()).toBeEnabled());
    expect(formValue()).toHaveValue("my form");

    await pick(user, "重新整理");
    await waitFor(() => expect(formValue()).toHaveValue("form 3"));
    await pick(user, "就用這個");

    // Another pattern replaces them.
    await pick(user, "改句型");
    await user.type(patternBox(), " we can");
    await pick(user, "好了");
    await waitFor(() => expect(formValue()).toHaveValue("form 4"));
  });

  it("drops the answer about a pattern since changed", async () => {
    const finish: Array<(value: PatternRuleResult) => void> = [];
    mockApi(routes({ [`POST ${RULE}`]: () => new Promise<PatternRuleResult>((r) => finish.push(r)) }));
    const user = userEvent.setup();
    open(atRule);
    await screen.findByRole("status");
    await pick(user, "改句型");
    await user.type(patternBox(), " we can");
    await pick(user, "好了");
    await waitFor(() => expect(finish).toHaveLength(2));
    finish[1]!(ruleAnswer({ form: "new" }));
    await waitFor(() => expect(formValue()).toHaveValue("new"));
    finish[0]!(ruleAnswer({ form: "old" }));
    await new Promise((r) => setTimeout(r, 0));
    expect(formValue()).toHaveValue("new");
  });
});

describe("drafts", () => {
  it("keeps everything through a switch of kind and a fresh visit of the entry", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    const view = open({ pattern: "so that", patternDone: true, examples: "A.", approach: "rule_first" });
    await waitFor(() => expect(formValue()).not.toHaveValue(""));
    await user.type(formValue(), " too");
    await pick(user, "就用這個");
    await pick(user, "改種類");
    await pick(user, "單字學習單");
    await pick(user, "改種類");
    await pick(user, "句型學習單");
    expect(await heading(LAST)).toBeInTheDocument();
    expect(loadHomeDraft("default")).toMatchObject({
      pattern: "so that",
      examples: "A.",
      approach: "rule_first",
      patternRule: { form: "Put so before an adjective, then add that and a full sentence. too", confirmed: true },
    });
    view.unmount();
    renderApp("/");
    expect(await heading(LAST)).toBeInTheDocument();
    expect(api.callsTo("POST", RULE)).toHaveLength(1);
  });

  it("rebuilds the steps from a conversation", () => {
    const ask = { pattern: "so that", examples: ["A."], form: "f", meaning: "m", function: "u", approach: "rule_first" as const };
    const session = prepSession([prepTurn({ kind: "pattern", request: "句型學習單" })], {
      material: { id: 5, title: "Bees" },
      options: { pattern: ask },
    });
    expect(draftFromSession(session)).toMatchObject({
      text: "",
      sheetKind: "pattern",
      pattern: "so that",
      examples: "A.",
      approach: "rule_first",
      patternDone: true,
      patternRule: { form: "f", confirmed: true },
    });
  });
});

describe("接下來可以 on all three kinds", () => {
  const at = (kind: "worksheet" | "vocabulary" | "pattern") =>
    mockApi({
      ...routes(),
      [`GET ${SESSIONS}/7`]: prepSession(
        [prepTurn({ kind, worksheet: { id: 11, title: "U", version_no: 1, running: false } })],
        { material: { id: 5, title: "Bees" }, material_paragraphs: 3 },
      ),
      "GET /api/worksheets/11": worksheetState({ id: 11, generated: true, settings: { ...emptySettings(), output: kind } }),
      "GET /api/worksheets/11/sheet": {},
    });
  const chipsOf = async () => within(await screen.findByRole("group", { name: "接下來可以" }));

  it.each([
    ["worksheet", ["用同一篇做單字學習單", "用同一篇做句型學習單"]],
    ["vocabulary", ["用同一篇做閱讀學習單", "用同一篇做句型學習單"]],
    ["pattern", ["用同一篇做閱讀學習單", "用同一篇做單字學習單"]],
  ] as const)("after a %s sheet", async (kind, names) => {
    at(kind);
    renderApp("/prep/7");
    const chips = await chipsOf();
    await chips.findByRole("button", { name: names[0] });
    expect(chips.getAllByRole("button").map((b) => b.textContent).filter((t) => t?.startsWith("用同一篇"))).toEqual(names);
  });

  it("goes to the pattern card with the article answered", async () => {
    at("worksheet");
    const user = userEvent.setup();
    renderApp("/prep/7");
    await user.click(await (await chipsOf()).findByRole("button", { name: "用同一篇做句型學習單" }));
    expect(await heading(PATTERN)).toBeInTheDocument();
    expect(rowOf("種類")).toHaveTextContent("句型學習單");
  });
});

const WS = "/api/worksheets/5";
const ask = { pattern: "so that", examples: [], form: "f", meaning: "m", function: "u", approach: "discover" as const };
const server = (state: WorksheetState) =>
  mockWorksheetApi({
    ...baseRoutes(),
    "GET /api/worksheets": [],
    [`GET ${WS}`]: state,
    [`PUT ${WS}`]: state,
    [`POST ${WS}/generate`]: state,
  });

describe("the settings page of a 句型學習單", () => {
  const state = worksheetState({ settings: { ...emptySettings(), output: "pattern", pattern: ask } });

  it("edits the pattern, the sentences, the rule and 做法 only", async () => {
    const api = server(state);
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const what = within(await screen.findByRole("region", { name: "要做什麼" }));
    expect(what.getByText("句型學習單")).toBeInTheDocument();
    for (const name of ["學習目標", "Bloom 認知層次", "作答方式", "學生任務", "需要配圖"]) {
      expect(screen.queryByRole("region", { name })).not.toBeInTheDocument();
    }
    await user.type(field("課本例句（可以不貼）"), "A.");
    await user.type(formValue(), "g");
    await user.click(screen.getByRole("radio", { name: "先看規則再練習" }));
    await pick(user, "產生句型學習單");
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    expect((api.lastBody("PUT", WS) as SaveWorksheetRequest).settings?.pattern).toEqual({
      ...ask,
      examples: ["A."],
      form: "fg",
      approach: "rule_first",
    });
  });

  it("does not generate without a pattern or a whole rule", async () => {
    const api = server(state);
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("region", { name: "要做什麼" });
    await user.clear(formValue());
    await pick(user, "產生句型學習單");
    expect(screen.getByRole("alert")).toHaveTextContent("請先確認句型的形式、意思和用法。");
    await user.type(formValue(), "f");
    await user.clear(patternBox());
    await pick(user, "產生句型學習單");
    expect(screen.getByRole("alert")).toHaveTextContent("請先填這次要教的句型。");
    expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(0);
  });
});

describe("the editor of a 自己找規則 sheet", () => {
  const NOTE = "學生寫出規則以後才看這一頁，印出來會自成一頁，可以晚一點發。";
  const OBJECTIVES = "自己找規則：學生版不印學習目標，免得先看到句型。";
  const sheet = (approach: "discover" | "rule_first") =>
    worksheetState({
      generated: true,
      settings: { ...emptySettings(), output: "pattern", pattern: { ...ask, approach } },
      content: worksheetContent([wsBlock("r", { pattern_step: "rule", instructions: "The Rule" })]),
    });

  it("says when the rule page is read and why the students get no objectives", async () => {
    server(sheet("discover"));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await screen.findByText(NOTE)).toBeInTheDocument();
    await pick(user, "顯示");
    expect(screen.getByText(OBJECTIVES)).toBeInTheDocument();
  });

  it("says neither when the rule comes first", async () => {
    server(sheet("rule_first"));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await pick(user, "顯示");
    expect(screen.queryByText(NOTE)).not.toBeInTheDocument();
    expect(screen.queryByText(OBJECTIVES)).not.toBeInTheDocument();
  });
});

describe("names", () => {
  it("calls the kind 句型學習單 wherever kinds are named, also in the community", () => {
    expect(OUTPUT_LABEL.pattern).toBe("句型學習單");
    expect(KIND_LABEL.pattern).toBe("句型學習單");
    expect(NEXT_LABEL.pattern).toBe("句型學習單");
    expect(isWorksheetKind("pattern")).toBe(true);
    expect(outputLabel("pattern")).toBe("句型學習單");
  });
});
