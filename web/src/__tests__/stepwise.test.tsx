// 我想逐步設計: the home page's chat window opens on it, the article card and the unit form that
// follow (an existing unit, a new unit, the attached article going in as step 1's material), the log's
// entry, and the lessons listed in 我的作品: 草稿, where each stands, and 刪除 (#344).
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import type { Lesson, StepwiseLesson } from "../api/types";
import { StepwiseForm } from "../components/home/StepwiseDialog";
import { pickedOf } from "../components/library/LibraryPicker";
import type { MaterialChoice } from "../components/material/MaterialChooser";
import { stepwiseProgress, stepwiseStanding } from "../lib/sop";
import { baseRoutes, mockApi, renderApp, respond, signIn, unit, unitWith } from "../test/mockApi";

const HOME = "今天想準備什麼？";
const ARTICLE = "這節課要讀哪一篇文章？";
const PREP = "/api/prep-sessions";

beforeEach(() => signIn());

const lesson = (overrides: Partial<Lesson> = {}): Lesson => ({
  id: 31,
  unit_id: 1,
  title: "第 2 課",
  lesson_date: null,
  class_description: "",
  created_at: "2026-11-15T08:00:00Z",
  my_example: "",
  ...overrides,
});

const row = (overrides: Partial<StepwiseLesson> = {}): StepwiseLesson => ({
  id: 31,
  title: "The Umbrella Stand",
  unit_id: 1,
  unit_title: "倒裝句單元",
  updated_at: "2026-11-15T09:00:00Z",
  steps_done: 3,
  next_step: 4,
  ...overrides,
});

const stepwiseForm = async () => within(await screen.findByRole("form", { name: "逐步設計" }));

describe("我想逐步設計 in the home chat window", () => {
  it("is a button of the seven steps, and pressing it asks the article question in place", async () => {
    mockApi(baseRoutes());
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    const tile = screen.getByRole("button", { name: /^我想逐步設計/ });
    expect(tile).toHaveTextContent("七個步驟慢慢來");
    await user.click(tile);
    expect(router.state.location.pathname).toBe("/");
    await screen.findByRole("heading", { name: ARTICLE, level: 2 });
  });

  it("holds the unit form on the page, not the generator: no session is made and 更多設定 is hidden", async () => {
    const api = mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/start/stepwise");
    await screen.findByRole("heading", { name: ARTICLE, level: 2 });
    expect(screen.queryByRole("link", { name: /更多設定/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "開始產生" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // Nothing needs to be typed or attached.
    await user.click(screen.getByRole("button", { name: "之後再放" }));
    expect(await stepwiseForm()).toBeTruthy();
    expect(screen.getByRole("button", { name: "開始逐步設計" })).toBeEnabled();
    expect(api.callsTo("POST", PREP)).toHaveLength(0);
  });

  it("an existing unit: the lesson is made there (entry home) and opens, with no material put in", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units": [unitWith({ id: 4, title: "新的單元", lesson_count: 0 }), unit],
      "POST /api/units/1/lessons": lesson({ id: 31, title: "第 2 課" }),
      "GET /api/lessons/31": respond(404, { error: { code: "not_found", message: "x" } }),
    });
    const user = userEvent.setup();
    const { router } = renderApp("/start/stepwise");
    await screen.findByRole("heading", { name: ARTICLE, level: 2 });
    await user.click(screen.getByRole("button", { name: "之後再放" }));
    const f = await stepwiseForm();
    await screen.findByRole("option", { name: "倒裝句單元" });
    await user.selectOptions(f.getByRole("combobox", { name: "單元" }), "1");
    // The default name continues the unit's count (the unit has one lesson).
    expect(f.getByRole("textbox", { name: "課例名稱" })).toHaveValue("第 2 課");
    await user.click(f.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/31"));
    expect(api.lastBody("POST", "/api/units/1/lessons")).toEqual({ title: "第 2 課", entry: "home" });
    expect(api.callsTo("POST", "/api/units")).toHaveLength(0);
    expect(api.callsTo("PUT", "/api/lessons/31/sop/material")).toHaveLength(0);
  });

  it("a new unit with a pasted article: the unit takes the article's title and the text goes in as step 1", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units": [unit],
      "POST /api/units": unitWith({ id: 9, title: "Umbrella" }),
      "POST /api/units/9/lessons": lesson({ id: 40, unit_id: 9, title: "Umbrella" }),
      "PUT /api/lessons/40/sop/material": {},
    });
    const user = userEvent.setup();
    const { router } = renderApp("/start/stepwise");
    await screen.findByRole("heading", { name: ARTICLE, level: 2 });
    await user.click(screen.getByRole("button", { name: "貼上文字" }));
    const paste = within(screen.getByRole("dialog", { name: "貼上文字" }));
    await user.type(paste.getByRole("textbox", { name: /教材標題/ }), "Umbrella");
    await user.type(paste.getByRole("textbox", { name: "貼上教材文字" }), "Mrs. Lin put a stand outside.");
    await user.click(paste.getByRole("button", { name: "附上" }));
    const f = await stepwiseForm();
    await user.click(await f.findByRole("radio", { name: "建立新單元" }));
    expect(f.getByRole("textbox", { name: "新單元的名稱" })).toHaveValue("Umbrella");
    expect(f.getByRole("textbox", { name: "課例名稱" })).toHaveValue("Umbrella");
    await user.click(f.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/40"));
    expect(api.lastBody("POST", "/api/units")).toEqual({ title: "Umbrella" });
    expect(api.lastBody("POST", "/api/units/9/lessons")).toEqual({ title: "Umbrella", entry: "home" });
    expect(api.lastBody("PUT", "/api/lessons/40/sop/material")).toEqual({
      title: "Umbrella",
      text: "Mrs. Lin put a stand outside.",
    });
  });

  it("a new unit needs a name when nothing is attached", async () => {
    const api = mockApi({ ...baseRoutes(), "GET /api/units": [] });
    const user = userEvent.setup();
    renderApp("/start/stepwise");
    await screen.findByRole("heading", { name: ARTICLE, level: 2 });
    await user.click(screen.getByRole("button", { name: "之後再放" }));
    const f = await stepwiseForm();
    // No units yet: only the new-unit choice is offered.
    const name = await f.findByRole("textbox", { name: "新單元的名稱" });
    await user.clear(name);
    await user.click(f.getByRole("button", { name: "開始逐步設計" }));
    expect(await f.findByText("請輸入單元名稱。")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/units")).toHaveLength(0);
  });
});

describe("the unit form with a library article", () => {
  it("puts the library material in as step 1 by its id; a failed material step does not make a second lesson", async () => {
    let failMaterial = true;
    const api = mockApi({
      "GET /api/units": [unit],
      "POST /api/units/1/lessons": lesson({ id: 50, title: "The Umbrella Stand" }),
      "PUT /api/lessons/50/sop/material": () => {
        if (failMaterial) {
          failMaterial = false;
          return respond(500, { error: { code: "internal", message: "教材放不進去。" } });
        }
        return {};
      },
    });
    const choice: MaterialChoice = {
      way: "library",
      picked: pickedOf({ id: 5, title: "The Umbrella Stand" }),
      title: "",
      text: "",
    };
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={["/"]}>
        <Routes>
          <Route path="/" element={<StepwiseForm choice={choice} onCancel={() => undefined} />} />
          <Route path="/lessons/:id" element={<p>課例頁</p>} />
        </Routes>
      </MemoryRouter>,
    );
    await user.click(await screen.findByRole("button", { name: "開始逐步設計" }));
    expect(await screen.findByText("教材放不進去。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "開始逐步設計" }));
    expect(await screen.findByText("課例頁")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/units/1/lessons")).toHaveLength(1);
    expect(api.lastBody("PUT", "/api/lessons/50/sop/material")).toEqual({ material_id: 5 });
  });
});

describe("我的作品 with 逐步設計 lessons", () => {
  const sessions = {
    sessions: [
      {
        id: 7,
        title: "暖身遊戲",
        material: null,
        topic: "暖身遊戲",
        class: null,
        template: null,
        turn_count: 1,
        last_kind: "activity",
        kinds: ["activity"],
        preview_worksheet: null,
        preview_text: null,
        updated_at: "2026-11-12T09:00:00Z",
        created_at: "2026-11-12T08:00:00Z",
      },
    ],
  };

  it("mixes lessons in by last update, each a link to its lesson, and the 逐步設計 chip shows only them", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions": sessions,
      "GET /api/worksheets": [],
      "GET /api/stepwise-lessons": [
        row({ id: 31, title: "The Umbrella Stand", updated_at: "2026-11-15T09:00:00Z" }),
        row({ id: 32, title: "做完的一課", next_step: null, steps_done: 7, updated_at: "2026-11-10T09:00:00Z" }),
      ],
    });
    const user = userEvent.setup();
    renderApp("/prep");
    const list = await screen.findByRole("list", { name: "我的作品" });
    const names = within(list)
      .getAllByRole("heading", { level: 3 })
      .map((h) => h.textContent);
    expect(names).toEqual(["The Umbrella Stand", "暖身遊戲", "做完的一課"]);
    const first = within(list).getByRole("link", { name: "The Umbrella Stand" });
    expect(first).toHaveAttribute("href", "/lessons/31");
    expect(within(list).getByRole("link", { name: "做完的一課" })).toHaveAttribute("href", "/lessons/32");

    // The 逐步設計 chip shows only the lessons.
    await user.click(screen.getByRole("button", { name: /^逐步設計/ }));
    expect(
      within(screen.getByRole("list", { name: "我的作品" }))
        .getAllByRole("heading", { level: 3 })
        .map((h) => h.textContent),
    ).toEqual(["The Umbrella Stand", "做完的一課"]);
  });
});

describe("我的作品: 逐步設計 lessons (#344)", () => {
  const sessions = { sessions: [] };
  const done = row({ id: 32, title: "做完的一課", next_step: null, steps_done: 7, updated_at: "2026-11-10T09:00:00Z" });
  const routes = (lessons: StepwiseLesson[], extra: Record<string, unknown> = {}) => ({
    ...baseRoutes(),
    "GET /api/prep-sessions": sessions,
    "GET /api/worksheets": [],
    "GET /api/stepwise-lessons": lessons,
    ...extra,
  });
  const list = () => screen.getByRole("list", { name: "我的作品" });
  const itemOf = (title: string) => within(list()).getByRole("link", { name: title }).closest("li") as HTMLElement;
  const showIn = (view: "cards" | "list") => {
    if (view === "list") window.localStorage.setItem("manna.mywork.view", "list");
  };
  const deleteButton = () => screen.getByRole("button", { name: "刪除 The Umbrella Stand" });
  const openDialog = async (user: ReturnType<typeof userEvent.setup>) => {
    await user.click(deleteButton());
    return screen.findByRole("alertdialog", { name: "刪除課例「The Umbrella Stand」？" });
  };
  const preview = { "GET /api/lessons/31/delete-preview": { worksheets: 2, runs: 1 } };

  it.each(["cards", "list"] as const)("a lesson with a step left says 草稿 beside 逐步設計 (%s)", async (view) => {
    showIn(view);
    mockApi(routes([row()]));
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const item = itemOf("The Umbrella Stand");
    // On a card both tags sit together in the preview's corner, inside the preview.
    const tags = view === "cards" ? (item.querySelector(".work-thumb .work-thumb-tags") as HTMLElement) : item;
    expect(within(tags).getByText("逐步設計")).toBeInTheDocument();
    expect(within(tags).getByText("草稿")).toHaveClass("mywork-tag", "is-draft");
  });

  it.each(["cards", "list"] as const)("a lesson with all seven steps has no 草稿 (%s)", async (view) => {
    showIn(view);
    mockApi(routes([done]));
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    expect(within(itemOf("做完的一課")).getByText("逐步設計")).toBeInTheDocument();
    expect(within(itemOf("做完的一課")).queryByText("草稿")).not.toBeInTheDocument();
  });

  it.each([
    { name: "steps left", lesson: row(), lines: ["已填 3／7 步", "下一步：逐段整合目標"] },
    { name: "all seven", lesson: done, lines: ["已完成", "七步都填好了"] },
  ])("a card says where the lesson stands once, on its preview ($name)", async ({ lesson, lines }) => {
    mockApi(routes([lesson]));
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const item = itemOf(lesson.title);
    expect(item.querySelector(".work-excerpt")?.textContent).toBe(lines.join("\n"));
    // The line under the title is the unit alone: no 「第 N 步」 said a second time.
    expect(item.querySelector(".work-card-detail")?.textContent).toBe("倒裝句單元");
    // The preview is decoration, but where the lesson stands is part of the link's description.
    expect(within(list()).getByRole("link", { name: lesson.title })).toHaveAccessibleDescription(
      new RegExp(`${lines[0]}\\s+${lines[1]} 倒裝句單元`),
    );
  });

  it.each(["cards", "list"] as const)("a lesson has 刪除, outside its link (%s)", async (view) => {
    showIn(view);
    mockApi(routes([row()]));
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const item = itemOf("The Umbrella Stand");
    const button = within(item).getByRole("button", { name: "刪除 The Umbrella Stand" });
    expect(button).toHaveTextContent("刪除");
    expect(within(item).getByRole("link").contains(button)).toBe(false);
  });

  it("刪除 says how many worksheets and 上課紀錄 go with it, and deletes nothing until 刪除課例", async () => {
    const api = mockApi(routes([row()], preview));
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const dialog = await openDialog(user);
    expect(await within(dialog).findByText("2 份學習單")).toBeInTheDocument();
    expect(within(dialog).getByText("1 次上課紀錄")).toBeInTheDocument();
    expect(within(dialog).getByText("會一起刪除：")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "取消" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(api.callsTo("DELETE", "/api/lessons/31")).toHaveLength(0);
  });

  it("after 刪除課例 the card is gone with its worksheets, the counts follow, and the focus is on the list", async () => {
    // A worksheet of the lesson's, listed on its own: the server deleted it with the lesson.
    const linked = {
      id: 21, title: "課例的學習單", filename: "x", class_id: null, generated: true, levels: ["standard"],
      version_no: 1, created_at: "2026-11-01T08:00:00Z", updated_at: "2026-11-01T09:00:00Z", prep_session_id: null,
      lesson: { id: 31, title: "The Umbrella Stand", unit_id: 1, unit_title: "倒裝句單元" },
    };
    const api = mockApi(
      routes([row(), done], {
        ...preview,
        "GET /api/worksheets": [linked],
        "DELETE /api/lessons/31": { ok: true, worksheets_deleted: 1 },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const chips = () =>
      within(screen.getByRole("group", { name: "作品類型" }))
        .getAllByRole("button")
        .map((b) => b.textContent);
    expect(chips()).toEqual(["全部 3", "學習單 1", "課堂活動 0", "問 Manna 0", "逐步設計 2"]);
    const dialog = await openDialog(user);
    await within(dialog).findByText("2 份學習單");
    await user.click(within(dialog).getByRole("button", { name: "刪除課例" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(api.callsTo("DELETE", "/api/lessons/31")).toHaveLength(1);
    expect(within(list()).queryByRole("link", { name: "The Umbrella Stand" })).not.toBeInTheDocument();
    expect(within(list()).queryByRole("link", { name: "課例的學習單" })).not.toBeInTheDocument();
    expect(chips()).toEqual(["全部 1", "學習單 0", "課堂活動 0", "問 Manna 0", "逐步設計 1"]);
    expect(list()).toHaveFocus();
  });

  it("a failed delete says why in the dialog, and after 取消 the card is still there with 刪除 focused", async () => {
    mockApi(routes([row()], { ...preview, "DELETE /api/lessons/31": respond(500, { error: { message: "刪不掉" } }) }));
    const user = userEvent.setup();
    renderApp("/prep");
    await screen.findByRole("list", { name: "我的作品" });
    const dialog = await openDialog(user);
    await within(dialog).findByText("2 份學習單");
    await user.click(within(dialog).getByRole("button", { name: "刪除課例" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("刪不掉");
    await user.click(within(dialog).getByRole("button", { name: "取消" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(itemOf("The Umbrella Stand")).toBeInTheDocument();
    expect(deleteButton()).toHaveFocus();
  });

  it.each([
    [3, 4, "已填 3／7 步\n下一步：逐段整合目標"],
    [0, 1, "已填 0／7 步\n下一步：閱讀教材"],
    [7, null, "已完成\n七步都填好了"],
  ])("a card says where a lesson stands in words: stepwiseStanding(%s, %s)", (stepsDone, nextStep, words) => {
    expect(stepwiseStanding(stepsDone, nextStep)).toBe(words);
  });

  it.each([
    [1, "第 1 步：閱讀教材"],
    [7, "第 7 步：Exit ticket"],
    [null, "已完成"],
  ])("the list says where a lesson stands in words: stepwiseProgress(%s)", (nextStep, words) => {
    expect(stepwiseProgress(nextStep)).toBe(words);
  });
});
