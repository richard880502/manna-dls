// 單元頁: lessons as ruled rows with one filled action, the page's main content, and 單元想法
// (CoRe) as one summary line that opens on click and never blocks.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Lesson, LessonRun, WorksheetSummary } from "../api/types";
import {
  baseRoutes,
  classRef,
  coreVersion,
  focus,
  mockApi,
  renderApp,
  schoolClass,
  signIn,
  unitWith,
} from "../test/mockApi";

const lesson = (id: number, title: string): Lesson => ({
  id,
  unit_id: 1,
  title,
  lesson_date: null,
  class_description: "",
  created_at: "2026-11-10T08:00:00Z",
  my_example: "",
});

const taught = (lessonId: number, className: string): LessonRun => ({
  id: 40 + lessonId,
  lesson_id: lessonId,
  lesson_title: "",
  unit_id: 1,
  unit_title: "倒裝句單元",
  started_at: "2026-11-12T01:00:00Z",
  ended_at: "2026-11-12T02:00:00Z",
  review_completed_at: null,
  good_count: 0,
  stuck_count: 0,
  class_id: 3,
  class_name: className,
});

describe("unit page", () => {
  it("lists the lessons with who has had them, and leads with the next lesson to prepare", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1/lessons": [lesson(7, "第 1 節 讀懂故事"), lesson(8, "第 2 節 精讀")],
      "GET /api/units/1/core": coreVersion([]),
      "GET /api/runs": [taught(7, "高一 3 班")],
    });
    renderApp("/units/1");

    expect(await screen.findByRole("heading", { name: "倒裝句單元", level: 1 })).toBeInTheDocument();
    const rows = within(screen.getByRole("region", { name: "課例" })).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[0] as HTMLElement).getByRole("link", { name: "第 1 節 讀懂故事" })).toHaveAttribute("href", "/lessons/7");
    expect(await within(rows[0] as HTMLElement).findByText("高一 3 班上過")).toBeInTheDocument();
    expect(within(rows[1] as HTMLElement).getByText("還沒上")).toBeInTheDocument();

    // The one filled action: carry on with the first lesson not taught yet.
    await waitFor(() =>
      expect(screen.getByRole("link", { name: "繼續備課：第 2 節 精讀" })).toHaveAttribute("href", "/lessons/8"),
    );
    expect(document.querySelectorAll(".primary-button")).toHaveLength(1);
  });

  it("shows 單元想法 as one line, 「寫了 2/8 題」, that opens on click to the eight questions", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1/lessons": [lesson(7, "第 1 節")],
      "GET /api/units/1/core": coreVersion([
        focus(11, 1, "用倒裝句強調", {
          Q1: { answer: "用倒裝句強調，不只讀懂字面。", status: "filled" },
          Q4: { answer: "助動詞要搬到主詞前面。", status: "filled" },
          Q5: { answer: "", status: "no_idea" },
        }),
      ]),
    });
    const user = userEvent.setup();
    renderApp("/units/1");

    const summary = await screen.findByText("：寫了 2/8 題");
    const details = summary.closest("details") as HTMLDetailsElement;
    expect(details.open).toBe(false);
    // The lessons come first; 單元想法 follows them.
    const lessons = screen.getByRole("region", { name: "課例" });
    expect(lessons.compareDocumentPosition(details) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await user.click(summary);
    expect(details.open).toBe(true);
    const ideas = within(details);
    // CoRe stays in small print; nothing here is required.
    expect(ideas.getByText("CoRe")).toBeInTheDocument();
    expect(ideas.getByText("你寫下的想法，Manna 設計學習單時會參考。寫一點就好，沒有對錯。")).toBeInTheDocument();
    expect(ideas.getByText("要學會什麼：用倒裝句強調，不只讀懂字面。")).toBeInTheDocument();
    expect(ideas.getByText("可能哪裡難教：助動詞要搬到主詞前面。")).toBeInTheDocument();
    expect(ideas.getByRole("link", { name: "Q2 為什麼重要：寫一點" })).toHaveAttribute("href", "/units/1/core");
    expect(ideas.getByRole("link", { name: "Q8 怎麼知道學生懂了：寫一點" })).toBeInTheDocument();
    expect(ideas.getAllByRole("link", { name: /寫一點$/ })).toHaveLength(6);
    expect(ideas.getByRole("link", { name: "打開單元想法" })).toHaveAttribute("href", "/units/1/core");
    expect(ideas.queryByRole("button")).not.toBeInTheDocument();
  });

  it("keeps to the lessons: no prep menu, class profile or materials on the unit page", async () => {
    signIn();
    const c = schoolClass();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1": unitWith({ class_profile: "單元自己的班級特性", classes: [classRef(c)] }),
      "GET /api/units/1/lessons": [lesson(7, "第 1 節")],
      "GET /api/units/1/core": coreVersion([]),
    });
    renderApp("/units/1");
    expect(await screen.findByRole("heading", { name: "倒裝句單元", level: 1 })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "課例", level: 2 })).toBeInTheDocument();
    for (const gone of [/備課菜單/, /班級特性/, /單元教材/, /候選學習重點/, /順序只是建議/]) {
      expect(screen.queryByText(gone)).not.toBeInTheDocument();
    }
    expect(screen.queryByRole("textbox", { name: /班級特性/ })).not.toBeInTheDocument();
  });

  it("does not create a CoRe version just by looking: an untouched unit says nothing is written yet", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units/1": unitWith({ core_status: "none", lesson_count: 0 }),
      "GET /api/units/1/lessons": [],
    });
    const user = userEvent.setup();
    renderApp("/units/1");

    expect(await screen.findByText("：還沒寫")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "開始寫單元想法（8 題）" })).toHaveAttribute("href", "/units/1/core");
    expect(api.callsTo("GET", "/api/units/1/core")).toHaveLength(0);

    // With no lesson yet, adding one is the page's filled action; it opens a dialog. The class
    // profile is not asked for per lesson any more: only a title and a date.
    const add = screen.getByRole("button", { name: "新增一節課例" });
    expect(add).toHaveClass("primary-button");
    expect(document.querySelectorAll(".primary-button")).toHaveLength(1);
    await user.click(add);
    const dialog = within(await screen.findByRole("dialog", { name: "新增一節課例" }));
    await user.type(dialog.getByLabelText("課例名稱"), "第 1 節");
    expect(dialog.queryByLabelText(/班級描述/)).not.toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "建立課例" })).toHaveClass("primary-button");
  });

  it("creates a lesson with a title and a date only", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units/1/lessons": [],
      "GET /api/units/1/core": coreVersion([]),
      "POST /api/units/1/lessons": lesson(9, "第 1 節"),
    });
    const user = userEvent.setup();
    renderApp("/units/1");
    const add = await screen.findByRole("button", { name: "新增一節課例" });
    await user.click(add);
    await user.type(await screen.findByLabelText("課例名稱"), "第 1 節");
    await user.click(screen.getByRole("button", { name: "建立課例" }));
    await waitFor(() => expect(api.callsTo("POST", "/api/units/1/lessons")).toHaveLength(1));
    expect(api.lastBody("POST", "/api/units/1/lessons")).toEqual({ title: "第 1 節" });
    expect(await screen.findByRole("link", { name: "第 1 節" })).toHaveAttribute("href", "/lessons/9");
    // Done: the dialog closed and focus is back on the button that opened it.
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "新增一節課例" })).toHaveFocus();
  });

  it("closes the 新增一節課例 dialog with Esc or 取消, and asks before dropping typed input", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1/lessons": [],
      "GET /api/units/1/core": coreVersion([]),
    });
    const user = userEvent.setup();
    renderApp("/units/1");
    const add = await screen.findByRole("button", { name: "新增一節課例" });
    await user.click(add);
    expect(await screen.findByRole("dialog", { name: "新增一節課例" })).toHaveAttribute("aria-modal", "true");
    expect(screen.getByLabelText("課例名稱")).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(add).toHaveFocus();

    await user.click(add);
    await user.type(await screen.findByLabelText("課例名稱"), "第 2 節");
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(screen.getByText("要放棄剛才輸入的內容嗎？")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "繼續編輯" }));
    expect(screen.getByLabelText("課例名稱")).toHaveValue("第 2 節");
    await user.click(screen.getByRole("button", { name: "取消" }));
    await user.click(screen.getByRole("button", { name: "放棄並關閉" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(add).toHaveFocus();
  });

  it("adds a worksheet already made in 我的備課 as a lesson that opens the worksheet", async () => {
    signIn();
    const made = (id: number, title: string, extra: Partial<WorksheetSummary> = {}): WorksheetSummary => ({
      id,
      title,
      filename: "x",
      lesson: null,
      class_id: null,
      generated: true,
      shared: false,
      levels: ["standard"],
      version_no: 1,
      created_at: "2026-11-10T08:00:00Z",
      updated_at: "2026-11-10T09:00:00Z",
      prep_session_id: null,
      ...extra,
    });
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units/1/lessons": [lesson(7, "第 1 節 讀懂故事")],
      "GET /api/units/1/core": coreVersion([]),
      "GET /api/worksheets": [
        made(21, "CNN Magazine: Camp David", { updated_at: "2026-12-16T09:00:00Z" }),
        made(22, "還沒做好的", { generated: false }),
        made(23, "已在課例裡的", {
          lesson: { id: 7, title: "第 1 節 讀懂故事", unit_id: 1, unit_title: "倒裝句單元" },
        }),
        made(24, "較舊的學習單", { prep_session_id: 5 }),
      ],
      "POST /api/units/1/worksheets": {
        ...lesson(9, "CNN Magazine: Camp David"),
        worksheets: [{ id: 21, title: "CNN Magazine: Camp David" }],
        planned: false,
      },
    });
    const user = userEvent.setup();
    renderApp("/units/1");
    const pick = await screen.findByRole("button", { name: "加入已做好的學習單" });
    expect(pick).toHaveClass("text-link");
    await user.click(pick);
    const dialog = within(await screen.findByRole("dialog", { name: "加入已做好的學習單" }));
    // Only made worksheets in no lesson, newest first.
    expect(
      dialog.getAllByRole("button", { name: /^把「.*」加入這個單元$/ }).map((b) => b.getAttribute("aria-label")),
    ).toEqual(["把「CNN Magazine: Camp David」加入這個單元", "把「較舊的學習單」加入這個單元"]);
    await user.click(dialog.getByRole("button", { name: "把「CNN Magazine: Camp David」加入這個單元" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.lastBody("POST", "/api/units/1/worksheets")).toEqual({ worksheet_id: 21 });
    // The rows themselves (a row's meta line is a list of its own).
    const rows = Array.from(screen.getByRole("region", { name: "課例" }).querySelectorAll("ol.rows > li"));
    expect(rows).toHaveLength(2);
    expect(within(rows[1] as HTMLElement).getByRole("link", { name: "CNN Magazine: Camp David" })).toHaveAttribute(
      "href",
      "/worksheets/21",
    );
    expect(within(rows[1] as HTMLElement).getByText("學習單")).toBeInTheDocument();
    expect(within(rows[0] as HTMLElement).getByRole("link", { name: "第 1 節 讀懂故事" })).toHaveAttribute(
      "href",
      "/lessons/7",
    );
    expect(screen.getByText("已把「CNN Magazine: Camp David」加入這個單元。")).toBeInTheDocument();
    expect(pick).toHaveFocus();
  });

  it("opens 加入已做好的學習單 from the class page's link, and says when nothing is left to add", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/units/1/lessons": [], "GET /api/worksheets": [] });
    renderApp("/units/1?add=worksheet");
    const dialog = within(await screen.findByRole("dialog", { name: "加入已做好的學習單" }));
    expect(await dialog.findByText(/我的備課裡沒有還沒放進單元的學習單。/)).toBeInTheDocument();
    expect(dialog.getByRole("link", { name: "到我的備課" })).toHaveAttribute("href", "/prep");
    expect(screen.getByText("這個單元還沒有課例。課例是單元裡的一節課，建立第一節課例開始備課，或把已做好的學習單放進來。")).toBeInTheDocument();
  });
});
