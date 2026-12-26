// 差異化學習單 (#632): one button on a finished worksheet. The worksheet itself is the 一般版 and stays
// as it is; the button adds a 基礎版 and a 進階版 with their own wording, 怎麼開始 and 怎麼分享.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type {
  SaveWorksheetRequest,
  WorksheetContent,
  WorksheetState,
  WsItem,
  WsItemTier,
  WsLevel,
  WsSheet,
} from "../api/types";
import { AGAIN_QUESTION, FIRST_NOTE } from "../components/worksheet/VersionsRow";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { versionLabel } from "../components/worksheet/VersionHistory";
import { editorBlockText } from "../lib/blockText";
import { prepConfig } from "../lib/prep";
import { autosaveConfig } from "../lib/useAutosave";
import {
  decideSuggestions,
  emptySettings,
  levelWithCode,
  madeTier,
  projectSheet,
  versionCode,
  versionOptions,
  waitingSuggestions,
} from "../lib/worksheet";
import { worksheetContent, worksheetState, wsBlock, wsItem, wsSheet } from "../test/fixtures/worksheet";
import { worksheetServer } from "../test/fixtures/worksheetServer";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { baseRoutes, renderApp, signIn, type MockCall } from "../test/mockApi";

const WS = "/api/worksheets/5";

beforeEach(() => {
  signIn();
  autosaveConfig.delayMs = 20;
  worksheetConfig.pollMs = 20;
  prepConfig.pollMs = 20;
});

const PROMPT = "What would you count, and how could the numbers help?";
const OPTIONS = ["Noise", "Light", "Chairs"];

/** The teacher's worksheet: one 選擇題 with her own frame and no hint. */
const standardItem = (extra: Partial<WsItem> = {}): WsItem =>
  wsItem("q1", PROMPT, {
    answer_format: "選擇題",
    options: [...OPTIONS],
    answer: "Noise",
    levels: ["standard"],
    frame: "We could count ___.",
    ...extra,
  });

const tier = (level: WsLevel, extra: Partial<WsItemTier>): WsItemTier => ({
  level,
  support_kind: "none",
  model_sentence: "",
  support: [],
  word_bank: [],
  answer: "Noise",
  scoring: "",
  ...extra,
});

/** The same question after the button: what the server saves. */
const differentiatedItem = (): WsItem =>
  standardItem({
    frame: "",
    levels: ["basic", "standard", "advanced"],
    suggested_start: "Think about what Wei-ting counted.",
    suggested_share: "I'd like to share. We could count ___.",
    tiers: [
      tier("basic", {
        prompt: "What can you count?",
        options: ["Loud sound", "Light", "Chairs"],
        start: ["What did Wei-ting count?", "What is the problem?"],
        share: "Hello, everyone. We could count ___. Thank you.",
      }),
      tier("advanced", { prompt: "What data would you collect?", share: "Here is my idea: ___. Thank you for listening." }),
    ],
  });

function content(item: WsItem, extra: Partial<Omit<WorksheetContent, "blocks">> = {}): WorksheetContent {
  return worksheetContent([wsBlock("b1", { title: "Think", items: [item] })], { levels: ["standard"], ...extra });
}
const oneVersion = () => content(standardItem());
// Stored out of order on purpose: the tabs keep their own.
const threeVersions = () =>
  content(differentiatedItem(), {
    levels: ["advanced", "standard", "basic"],
    student_order: ["advanced", "basic", "standard"],
    differentiated_from: 1,
  });

function state(c: WorksheetContent, extra: Partial<WorksheetState> = {}): WorksheetState {
  return worksheetState({
    id: 5,
    generated: true,
    levels: c.levels,
    version_no: 1,
    settings: emptySettings(),
    content: c,
    request: "",
    ...extra,
  });
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 120));
const tabs = () => within(screen.getByRole("tablist", { name: "版本" }));
const button = () => screen.getByRole("button", { name: "差異化學習單" });
const box = (name: string) => screen.getByRole("textbox", { name });
const lastItem = (saves: SaveWorksheetRequest[]) => saves[saves.length - 1]?.content?.blocks[0]?.items[0];

describe("差異化學習單: the button", () => {
  const origins: Array<[string, Partial<WorksheetState>]> = [
    ["a worksheet of one version", {}],
    [
      "a worksheet from 初稿檢核",
      { draft_review: { id: 3, title: "初稿", version_no: 1 } as unknown as WorksheetState["draft_review"] },
    ],
    ["a worksheet from 逐步設計", { lesson: { id: 2, title: "L1", unit_id: 1, unit_title: "U1" } }],
  ];

  it.each(origins)("%s has it, with a note that the 一般版 stays", async (_name, extra) => {
    const c = oneVersion();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state(c, extra),
      [`POST ${WS}/differentiate`]: state(threeVersions(), { version_no: 2 }),
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("article", { name: "一般版 學生版" });
    expect(screen.queryByRole("tablist", { name: "版本" })).not.toBeInTheDocument();
    expect(screen.getByText(FIRST_NOTE)).toBeInTheDocument();

    // No question to ask: the first press sends, with no confirmation.
    await user.click(button());
    await waitFor(() => expect(api.callsTo("POST", `${WS}/differentiate`)).toHaveLength(1));
    // The answer is shown, and the sheet stays on 一般版.
    await waitFor(() => expect(tabs().getByRole("tab", { name: "一般版（C）" })).toHaveAttribute("aria-selected", "true"));
    expect(box("題目 1")).toHaveValue(PROMPT);
  });

  it("saves pending edits before it sends", async () => {
    const srv = worksheetServer(state(oneVersion()), {
      [`POST ${WS}/differentiate`]: () => state(threeVersions(), { version_no: 3 }),
    });
    autosaveConfig.delayMs = 10_000;
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await user.type(await screen.findByRole("textbox", { name: "題目 1" }), " Why?");
    await user.click(button());
    await waitFor(() => expect(srv.api.callsTo("POST", `${WS}/differentiate`)).toHaveLength(1));
    const writes = srv.api.calls.filter((c) => c.method !== "GET").map((c) => `${c.method} ${c.path}`);
    expect(writes.indexOf(`PUT ${WS}`)).toBeLessThan(writes.indexOf(`POST ${WS}/differentiate`));
    expect(lastItem(srv.saves)?.prompt).toBe(`${PROMPT} Why?`);
  });

  it("asks before making the versions again", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state(threeVersions()),
      [`POST ${WS}/differentiate`]: state(threeVersions(), { version_no: 2 }),
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    expect(screen.queryByText(FIRST_NOTE)).not.toBeInTheDocument();
    await user.click(button());
    expect(screen.getByText(AGAIN_QUESTION)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(api.callsTo("POST", `${WS}/differentiate`)).toHaveLength(0);
    await user.click(button());
    await user.click(screen.getByRole("button", { name: "重新做" }));
    await waitFor(() => expect(api.callsTo("POST", `${WS}/differentiate`)).toHaveLength(1));
  });

  it("is off while the run goes on, which the progress line names", async () => {
    const running = state(oneVersion(), {
      running: true,
      jobs: [
        {
          id: 1,
          worksheet_id: 5,
          run_no: 2,
          step: "differentiate",
          block_id: null,
          status: "running",
          outcome: null,
          phase: "",
          message: null,
          interaction_id: null,
          context: [],
          started_at: null,
          finished_at: null,
        },
      ],
    });
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: running,
      [`GET ${WS}/jobs`]: { running: true, jobs: running.jobs, progress: null },
    });
    renderApp("/worksheets/5");
    expect(await screen.findByText("寫基礎版和進階版")).toBeInTheDocument();
    expect(button()).toBeDisabled();
  });

  it("says why it could not start", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state(oneVersion()),
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("article", { name: "一般版 學生版" });
    await user.click(button());
    expect(await screen.findByRole("alert")).toBeInTheDocument();
  });

  it("is not offered for a worksheet without a question", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state(worksheetContent([wsBlock("b1", { instructions: "Read." })], { levels: ["standard"] })),
    });
    renderApp("/worksheets/5");
    await screen.findByRole("article", { name: "一般版 學生版" });
    expect(screen.queryByRole("button", { name: "差異化學習單" })).not.toBeInTheDocument();
  });
});

describe("差異化學習單: the three versions", () => {
  it("tabs are 基礎、一般、進階, open on 一般版, and each version shows its own words", async () => {
    worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    expect(tabs().getAllByRole("tab").map((t) => t.textContent)).toEqual(["基礎版（B）", "一般版（C）", "進階版（A）"]);
    expect(tabs().getByRole("tab", { name: "一般版（C）" })).toHaveAttribute("aria-selected", "true");
    expect(box("題目 1")).toHaveValue(PROMPT);
    expect(box("選項 A（題目 1）")).toHaveValue("Noise");
    // Nothing of its own yet: each line waits behind its 加.
    expect(screen.getByRole("button", { name: "加怎麼分享 1" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "加怎麼開始 1" })).toBeInTheDocument();

    await user.click(tabs().getByRole("tab", { name: "基礎版（B）" }));
    expect(box("題目 1")).toHaveValue("What can you count?");
    expect(box("選項 A（題目 1）")).toHaveValue("Loud sound");
    expect(box("怎麼開始 1")).toHaveValue("What did Wei-ting count?\nWhat is the problem?");
    expect(box("怎麼分享 1")).toHaveValue("Hello, everyone. We could count ___. Thank you.");
    // Choices are added or removed on 一般版 only; no 克漏字 unless she asks.
    expect(screen.queryByRole("button", { name: "加一個選項（題目 1）" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "支持形式 1" })).not.toBeInTheDocument();
    expect(screen.queryByText(/AI 建議/)).not.toBeInTheDocument();

    await user.click(tabs().getByRole("tab", { name: "進階版（A）" }));
    expect(box("題目 1")).toHaveValue("What data would you collect?");
    // No wording of its own for the choices: the question's.
    expect(box("選項 A（題目 1）")).toHaveValue("Noise");
    expect(box("怎麼分享 1")).toHaveValue("Here is my idea: ___. Thank you for listening.");
    expect(screen.queryByRole("textbox", { name: "怎麼開始 1" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "加怎麼開始 1" })).toBeInTheDocument();
    // Not limited to the open formats.
    expect(within(screen.getByRole("combobox", { name: "作答方式 1" })).getByRole("option", { name: "選擇題" })).toBeInTheDocument();
  });

  // 句型學習單: the server words these questions once and adds the program's own help (#689).
  it("a fixed step asked in the same words still shows its help in every version", async () => {
    const all: WsLevel[] = ["basic", "standard", "advanced"];
    const sheet = worksheetContent(
      [
        wsBlock("ps-find", {
          title: "Part C · Find the Rule",
          pattern_step: "find",
          items: [
            wsItem("f1", "What is missing in the last sentence?", {
              answer_format: "簡答題",
              levels: all,
              suggested_start: "Read a correct one.",
              suggested_share: "Here is my answer. The last sentence needs ___.",
              tiers: [
                tier("basic", { start: ["What does it say?", "How do the others say it?"], share: "Hi, class. It needs ___." }),
                tier("advanced", { share: "Here is my idea. It needs ___." }),
              ],
            }),
          ],
        }),
      ],
      { levels: all, differentiated_from: 1 },
    );
    worksheetServer(state(sheet));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await screen.findByText("Read a correct one.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "加入怎麼分享建議 1" })).toBeInTheDocument();
    expect(waitingSuggestions(sheet)).toBe(2);

    await user.click(tabs().getByRole("tab", { name: /^基礎版/ }));
    expect(box("題目 1")).toHaveValue("What is missing in the last sentence?");
    expect(box("怎麼開始 1")).toHaveValue("What does it say?\nHow do the others say it?");
    expect(box("怎麼分享 1")).toHaveValue("Hi, class. It needs ___.");
    await user.click(tabs().getByRole("tab", { name: /^進階版/ }));
    expect(box("題目 1")).toHaveValue("What is missing in the last sentence?");
    expect(box("怎麼分享 1")).toHaveValue("Here is my idea. It needs ___.");
  });

  it("editing a version leaves the 一般版 as it was", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    await user.click(tabs().getByRole("tab", { name: "基礎版（B）" }));
    await user.type(box("題目 1"), " Why?");
    await user.type(box("選項 B（題目 1）"), "s");
    await user.type(box("怎麼分享 1"), " Bye.");
    await user.click(screen.getByRole("radio", { name: "教師版" }));
    await user.type(box("參考答案 1"), "!");
    await settle();
    const item = lastItem(srv.saves)!;
    expect(item.prompt).toBe(PROMPT);
    expect(item.options).toEqual(OPTIONS);
    expect(item.answer).toBe("Noise");
    expect(item.tiers?.find((t) => t.level === "basic")).toMatchObject({
      prompt: "What can you count? Why?",
      options: ["Loud sound", "Lights", "Chairs"],
      share: "Hello, everyone. We could count ___. Thank you. Bye.",
      answer: "Noise!",
    });
    expect(item.tiers?.find((t) => t.level === "advanced")?.prompt).toBe("What data would you collect?");
  });

  it("克漏字 and 字庫 are the teacher's choice, every form in every version", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    await user.click(tabs().getByRole("tab", { name: "進階版（A）" }));
    await user.click(screen.getByRole("button", { name: "加克漏字或字庫 1" }));
    const kind = screen.getByRole("combobox", { name: "支持形式 1" });
    expect(within(kind).getAllByRole("option")).toHaveLength(5);
    await user.selectOptions(kind, "word_bank");
    await user.type(box("字庫 1（用逗號分開）"), "noise");
    await settle();
    expect(lastItem(srv.saves)?.tiers?.find((t) => t.level === "advanced")).toMatchObject({
      support_kind: "word_bank",
      word_bank: ["noise"],
    });
  });

  it("removing a choice on 一般版 removes the same one from a version's wording", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await user.click(await screen.findByRole("button", { name: "刪除選項 A（題目 1）" }));
    await settle();
    expect(lastItem(srv.saves)?.options).toEqual(["Light", "Chairs"]);
    expect(lastItem(srv.saves)?.tiers?.find((t) => t.level === "basic")?.options).toEqual(["Light", "Chairs"]);
  });

  it("加入 takes a suggestion into the 一般版, 不用 drops it", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await screen.findByText("Think about what Wei-ting counted.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "加入怎麼開始建議 1" }));
    expect(box("怎麼開始 1")).toHaveValue("Think about what Wei-ting counted.");
    await user.click(screen.getByRole("button", { name: "不用怎麼分享建議 1" }));
    expect(screen.queryByText(/AI 建議/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "加怎麼分享 1" })).toBeInTheDocument();
    await settle();
    const item = lastItem(srv.saves)!;
    expect(item.hint).toBe("Think about what Wei-ting counted.");
    expect(item.suggested_start).toBeUndefined();
    expect(item.suggested_share).toBeUndefined();
    expect(item.frame).toBe("");
  });

  it("全部加入 takes every waiting suggestion in one saved change and keeps the focus", async () => {
    const two = threeVersions();
    two.blocks[0]!.items.push({ ...differentiatedItem(), id: "q2", frame: "We think ___." });
    const srv = worksheetServer(state(two));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    expect(await screen.findByText(/還有 3 個建議沒有加入。/)).toBeInTheDocument();
    // On 一般版 only.
    await user.click(tabs().getByRole("tab", { name: "基礎版（B）" }));
    expect(screen.queryByRole("button", { name: "全部加入" })).not.toBeInTheDocument();
    await user.click(tabs().getByRole("tab", { name: "一般版（C）" }));
    await user.click(screen.getByRole("button", { name: "全部加入" }));
    expect(screen.queryByText(/個建議沒有加入/)).not.toBeInTheDocument();
    expect(screen.queryByText(/AI 建議/)).not.toBeInTheDocument();
    expect(tabs().getByRole("tab", { name: "一般版（C）" })).toHaveFocus();
    await settle();
    expect(srv.saves.filter((s) => s.content)).toHaveLength(1);
    const items = srv.saves[0]!.content!.blocks[0]!.items;
    expect(items.map((i) => [i.hint, i.frame])).toEqual([
      ["Think about what Wei-ting counted.", "I'd like to share. We could count ___."],
      ["Think about what Wei-ting counted.", "We think ___."],
    ]);
    expect(items[0]!.suggested_start).toBeUndefined();
    expect(items[0]!.suggested_share).toBeUndefined();
  });

  it("全部不用 drops them all in one saved change", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await user.click(await screen.findByRole("button", { name: "全部不用" }));
    expect(screen.queryByText(/個建議沒有加入/)).not.toBeInTheDocument();
    await settle();
    expect(srv.saves.filter((s) => s.content)).toHaveLength(1);
    const item = lastItem(srv.saves)!;
    expect([item.hint ?? "", item.frame]).toEqual(["", ""]);
    expect(item.suggested_start).toBeUndefined();
    expect(item.suggested_share).toBeUndefined();
  });

  it("匯出 says what waits on 一般版 and can take it first", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    await user.click(screen.getByRole("button", { name: "匯出" }));
    const dialog = within(screen.getByRole("dialog", { name: /^匯出/ }));
    expect(dialog.getByText(/一般版還有 2 個建議沒有加入，匯出的檔案不會有這些內容。/)).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "全部加入" }));
    expect(dialog.queryByText(/個建議沒有加入/)).not.toBeInTheDocument();
    await settle();
    expect(lastItem(srv.saves)?.hint).toBe("Think about what Wei-ting counted.");
  });

  it("a question added later has no parts: every version shows the 一般版", async () => {
    const srv = worksheetServer(state(threeVersions()));
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await user.click(await screen.findByRole("button", { name: "加一題" }));
    await user.type(box("題目 2"), "Why?");
    await user.click(tabs().getByRole("tab", { name: "進階版（A）" }));
    expect(box("題目 2")).toHaveValue("Why?");
    expect(screen.getByRole("button", { name: "加怎麼分享 2" })).toBeInTheDocument();
    await settle();
    expect(srv.saves[srv.saves.length - 1]?.content?.blocks[0]?.items[1]?.tiers).toBeUndefined();
  });

  it("the print preview shows Start and Share as the server sends them", async () => {
    const sheet = (call: MockCall): WsSheet => {
      const level = (new URL(call.url, "http://x").searchParams.get("level") ?? "standard") as WsLevel;
      return wsSheet("student", {
        level,
        version_code: "B",
        blocks: [
          {
            id: "b1",
            kind: "activity",
            label: "A",
            title: "Think",
            instructions: "",
            steps: [],
            steps_lead: "",
            vocabulary: [],
            supports: [],
            items: [
              {
                id: "q1",
                no: 1,
                answer_format: "簡答題",
                prompt: PROMPT,
                options: [],
                lines: 3,
                ...(level === "basic"
                  ? { start: ["What did Wei-ting count?", "What is the problem?"], share: "We could count ___." }
                  : {}),
              },
            ],
          },
        ],
      });
    };
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: state(threeVersions()),
      [`GET ${WS}/sheet`]: sheet,
    });
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    await screen.findByRole("tablist", { name: "版本" });
    await user.click(tabs().getByRole("tab", { name: "基礎版（B）" }));
    await user.click(screen.getByRole("button", { name: "預覽" }));
    const dialog = within(await screen.findByRole("dialog", { name: "列印樣式預覽" }));
    const basic = await dialog.findByRole("article", { name: "基礎版（B） 學生版" });
    expect(basic).toHaveTextContent("Start: What did Wei-ting count? What is the problem?");
    expect(basic).toHaveTextContent("Share: We could count ___.");
  });
});

describe("差異化學習單: rules", () => {
  it("names the versions by level and code", () => {
    expect(versionCode(["basic", "standard", "advanced"], "basic")).toBe("A");
    expect(versionCode(["standard"], "standard")).toBeNull();
    const order = ["advanced", "basic", "standard"] as const;
    expect(versionCode(["basic", "standard", "advanced"], "basic", order)).toBe("B");
    expect(versionCode(["basic", "standard", "advanced"], "basic", ["advanced", "basic"])).toBe("A");
    expect(levelWithCode("basic", "A")).toBe("基礎版（A）");
    expect(levelWithCode("standard", null)).toBe("一般版");
  });

  it("tells a version the button made from the old three-version support", () => {
    const made = differentiatedItem();
    expect(madeTier(made, "basic")?.prompt).toBe("What can you count?");
    expect(madeTier(made, "standard")).toBeUndefined();
    const old = standardItem({
      tiers: [tier("basic", {}), tier("standard", {}), tier("advanced", {})],
    });
    expect(madeTier(old, "basic")).toBeUndefined();
  });

  it("counts only the suggestions the 一般版 shows", () => {
    expect(waitingSuggestions(threeVersions())).toBe(2);
    // A frame of her own, and a question whose 一般版 has the old support: nothing waits there.
    const item = differentiatedItem();
    const mixed = threeVersions();
    mixed.blocks[0]!.items = [
      { ...item, frame: "We think ___." },
      { ...item, id: "q2", tiers: [...item.tiers!, tier("standard", { support_kind: "sentence_starter" })] },
    ];
    // A block switched off is not on the sheet.
    mixed.blocks.push(wsBlock("b2", { enabled: false, items: [{ ...item, id: "q3" }] }));
    expect(waitingSuggestions(mixed)).toBe(1);
    const after = decideSuggestions(mixed, true);
    expect(after.blocks[0]!.items[0]!.hint).toBe("Think about what Wei-ting counted.");
    expect(after.blocks[0]!.items[1]).toBe(mixed.blocks[0]!.items[1]);
    expect(after.blocks[1]!.items[0]).toBe(mixed.blocks[1]!.items[0]);
  });

  it("a version's choices saved with their letters show them once", () => {
    const item = standardItem();
    const lettered = tier("basic", { options: ["(A) pay for", "(B) look after", "(A) and (B)"] });
    // Only the letter of that very position goes.
    expect(versionOptions(item, lettered)).toEqual(["pay for", "look after", "(A) and (B)"]);
  });

  it("複製 copies the words of the version shown", () => {
    const c = threeVersions();
    const view = projectSheet(c, "basic", "student").blocks[0]!;
    const text = editorBlockText(view, "basic");
    expect(text).toContain("1. What can you count?");
    expect(text).toContain("(A) Loud sound");
    expect(text).toContain("Start: What did Wei-ting count? What is the problem?");
    expect(text).toContain("Share: Hello, everyone. We could count ___. Thank you.");
    expect(editorBlockText(view, "standard")).toContain(`1. ${PROMPT}`);
  });

  it("版本紀錄 names the run", () => {
    const row = { cause: "differentiate", source: { cause: "differentiate" }, version_no: 2, empty: false };
    expect(versionLabel(row, false)).toBe("差異化學習單");
    const added = { ...row, cause: "regenerate", source: { cause: "add_activities" } };
    expect(versionLabel(added, false)).toBe("加入活動");
  });
});

describe("the retired generator", () => {
  it.each(["/create/tiered", "/create/tiered?material=31", "/start/tiered"])("%s says to make a 一般版 first", async (path) => {
    mockApi({ ...baseRoutes() });
    const { router } = renderApp(path);
    expect(await screen.findByRole("heading", { level: 1, name: "差異化學習單" })).toBeInTheDocument();
    expect(screen.getByText(/打開後按「差異化學習單」/)).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/create/tiered");
    expect(screen.getByRole("link", { name: "先做一份一般版" })).toHaveAttribute("href", "/start/worksheet");
    expect(screen.getByRole("link", { name: "打開做好的學習單" })).toHaveAttribute("href", "/prep");
    expect(screen.queryByRole("button", { name: "產生" })).not.toBeInTheDocument();
  });
});
