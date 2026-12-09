// 課堂活動 (#351): one part of an activity turn is edited and saved on its own — the PUT carries that
// part's `before` and `after`, the card shows the saved plan at once, and a part the teacher changed
// elsewhere (409) is not overwritten.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { ActivityPlan, ActivityStep, PlanPartRef, PlanPartValue, PrepTurn } from "../api/types";
import { planPartValue } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { baseRoutes, mockApi, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const S7 = "/api/prep-sessions/7";
const PLAN_API = `${S7}/turns/101/plan`;
const CONFLICT = "這一部分剛剛被改過了，請看過最新的內容再改。";

/** A small version 4 plan: one goal of each kind, two steps, 課前準備 and 複習與評量. */
const plan: ActivityPlan = {
  title: "The Umbrella Stand：一節課的活動",
  goals: [
    {
      kind: "content",
      zh: "學生能說出林太太設置傘架的原因",
      en: "Students can tell why Mrs. Lin set up the umbrella stand.",
      curriculum_codes: ["5-IV-2"],
    },
    {
      kind: "language",
      zh: "學生能用 because 說明原因",
      en: "Students can use because to give a reason.",
      curriculum_codes: [],
      supports: 1,
      relation: "學生要用 because 說明原因，才能說出林太太設置傘架的原因",
    },
  ],
  steps: [
    {
      phase: "引起動機",
      title: "雨天經驗",
      minutes: 5,
      idea: "從學生自己的雨天經驗帶入。",
      options: [{ title: "看圖猜", idea: "展示一張傘架照片。", script: [], minutes: 3 }],
      script: [],
      stuck_tip: "",
    },
    {
      phase: "發展活動",
      title: "逐段找原因",
      minutes: 25,
      idea: "每段找一個原因。",
      options: [],
      script: [],
      stuck_tip: "",
    },
  ],
  curriculum: [{ code: "5-IV-2", text: "能讀懂簡易故事的主要內容" }],
  key_vocabulary: [{ word: "trust", zh: "信任" }],
  review: "用字卡複習 trust。",
  assessment: "exit ticket 寫出一個原因。",
};

const activityTurn = (result: ActivityPlan = plan): PrepTurn =>
  prepTurn({ id: 101, kind: "activity", request: "規劃教學活動", result });

/** The plan the server has after a save: `after` replaces that one part. */
function afterSave(body: Record<string, unknown>): ActivityPlan {
  const next = structuredClone(plan) as unknown as Record<string, unknown>;
  const after = body.after as Record<string, unknown>;
  if (body.part === "goals") {
    const goals = after as unknown as Array<Record<string, string>>;
    next.goals = (plan.goals as unknown as Array<Record<string, unknown>>).map((g, i) => ({
      ...g,
      zh: goals[i]?.zh ?? g.zh,
      en: goals[i]?.en ?? g.en,
    }));
  } else if (body.part === "prepare") {
    next.key_vocabulary = after.key_vocabulary;
    next.materials = after.materials;
    next.higher_order_questions = after.higher_order_questions;
    next.background = after.background;
  } else if (body.part === "review") {
    next.review = after.review;
    next.assessment = after.assessment;
  } else {
    (next.steps as ActivityStep[])[Number(body.index)] = after as unknown as ActivityStep;
  }
  return next as unknown as ActivityPlan;
}

/** How many times the page read the session, and the last save it sent. */
let reads = 0;
let lastPut: MockCall | undefined;

/** The prep page with one finished activity turn; `save` answers a save (by default the part is saved). */
function openSession(save?: (call: MockCall) => unknown) {
  reads = 0;
  lastPut = undefined;
  let current = plan;
  mockApi({
    ...baseRoutes(),
    [`GET ${S7}`]: () => {
      reads += 1;
      return prepSession([activityTurn(current)], { last_kind: "activity" });
    },
    [`PUT ${PLAN_API}`]: (call: MockCall) => {
      lastPut = call;
      if (save) return save(call);
      current = afterSave(call.body as Record<string, unknown>);
      return activityTurn(current);
    },
  });
  signIn();
  renderApp("/prep/7");
}

/** 編輯 button's name, the field's label, the new text, how to read it out of `after`, and the 編輯 button's name after the save. */
const PARTS: Array<[string, number | undefined, string, string, string, (after: PlanPartValue) => string, string]> = [
  ["goals", undefined, "編輯學習目標", "中文", "學生能讀出課文的大意", (after) => (after as { zh: string }[])[0]!.zh, "編輯學習目標"],
  ["prepare", undefined, "編輯課前準備", "背景連結", "上課前先貼出傘架的照片。", (after) => (after as { background: string }).background, "編輯課前準備"],
  ["step", 1, "編輯第 2 步「逐段找原因」", "步驟名稱", "分組找原因", (after) => (after as { title: string }).title, "編輯第 2 步「分組找原因」"],
  ["review", undefined, "編輯複習與評量", "評量", "同儕互評一個原因。", (after) => (after as { assessment: string }).assessment, "編輯複習與評量"],
];

describe("課堂活動的一部分", () => {
  it.each(PARTS)("%s：改一部分就自己儲存", async (part, index, button, label, text, read, savedButton) => {
    openSession();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: button }));
    const form = await screen.findByRole("form", { name: button });
    const field = within(form).getAllByLabelText(label)[0]!;
    await user.clear(field);
    await user.type(field, text);
    await user.click(within(form).getByRole("button", { name: "儲存" }));

    const ref = (index === undefined ? { part } : { part, index }) as PlanPartRef;

    await waitFor(() =>
      expect(lastPut?.body).toMatchObject({
        ...ref,
        before: planPartValue(plan, ref),
      }),
    );
    expect(lastPut && "index" in (lastPut.body as object)).toBe(index !== undefined);
    const sent = lastPut?.body as { after: PlanPartValue } | undefined;
    expect(sent && read(sent.after)).toBe(text);
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    await waitFor(() => expect(screen.getByRole("button", { name: savedButton })).toHaveFocus());
  });

  it("一部分被別人先改過（409）：不蓋掉，告诉老師看最新的內容", async () => {
    openSession(() => respond(409, { error: { code: "conflict", message: CONFLICT } }));
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "編輯學習目標" }));
    const form = await screen.findByRole("form", { name: "編輯學習目標" });
    const field = within(form).getAllByLabelText("中文")[0]!;
    await user.clear(field);
    await user.type(field, "學生能讀出課文的大意");
    await user.click(within(form).getByRole("button", { name: "儲存" }));

    await waitFor(() => expect(screen.queryByRole("form", { name: "編輯學習目標" })).toBeNull());
    expect(screen.getByText(CONFLICT)).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(1));
  });

  it("取消或 Escape 關閉編輯區；編輯時其他部分的「編輯」不能按", async () => {
    const user = userEvent.setup();
    openSession();
    await user.click(await screen.findByRole("button", { name: "編輯學習目標" }));
    expect(screen.getByRole("button", { name: "編輯課前準備" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "編輯第 2 步「逐段找原因」" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "編輯複習與評量" })).toBeDisabled();

    await user.click(within(screen.getByRole("form", { name: "編輯學習目標" })).getByRole("button", { name: "取消" }));
    expect(screen.queryByRole("form", { name: "編輯學習目標" })).toBeNull();
    expect(screen.getByRole("button", { name: "編輯學習目標" })).toHaveFocus();
    expect(lastPut).toBeUndefined();

    await user.click(screen.getByRole("button", { name: "編輯課前準備" }));
    const form = await screen.findByRole("form", { name: "編輯課前準備" });
    await user.click(within(form).getByLabelText("背景連結"));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("form", { name: "編輯課前準備" })).toBeNull();
    expect(lastPut).toBeUndefined();
  });
});
