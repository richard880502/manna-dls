// 課堂活動 (#351): 「問 Manna」 about one part of an activity — Manna's answer is offered under that
// part, 採用 saves it on its own (the PUT carries `from_ask`), 「改一改再存」 opens the editor with the
// proposal, and 「不要」 rejects the interaction.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { ActivityPlan, ActivityStep, PlanPartValue, PrepTurn } from "../api/types";
import { planPartValue } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { baseRoutes, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const S7 = "/api/prep-sessions/7";
const PLAN_API = `${S7}/turns/101/plan`;
const ASK_API = `${PLAN_API}/ask`;
const DECISION_API = "/api/ai/55/decision";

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

/** Manna's answer about 複習與評量: a reply, the part as it is now, and a proposal. */
const ANSWER = {
  reply: "評量可以再加一個同儕互評，讓學生互相找原因。",
  before: planPartValue(plan, { part: "review" }),
  after: { review: "用字卡複習 trust，並請學生互相找原因。", assessment: "同儕互評一個原因。" },
  interaction_id: 55,
};

/** What the teacher asks about 複習與評量. */
const REQUEST = "評量可以怎麼再改進？";

/** Manna's answer about 課前準備: a reply, the part as it is now, and a proposal with a new 背景連結. */
const PREPARE_ANSWER = {
  reply: "背景連結可以連到學生家里下大雨的經驗。",
  before: planPartValue(plan, { part: "prepare" }),
  after: {
    key_vocabulary: [{ word: "trust", zh: "信任" }],
    materials: [],
    higher_order_questions: [],
    background: "從學生家里下大雨的經驗帶入。",
  },
  interaction_id: 55,
};

/** What the teacher asks about 課前準備. */
const PREPARE_REQUEST = "背景連結可以怎麼寫？";

/** How many times the page read the session and sent a decision, and the last ask, save and decision it sent. */
let reads = 0;
let decisions = 0;
let lastAsk: MockCall | undefined;
let lastPut: MockCall | undefined;
let lastDecision: MockCall | undefined;
/** What the ask route answers; a test changes it before asking again. */
let answer: unknown = ANSWER;

/** The prep page with one finished activity turn; a save puts `after` in that one part. */
function openSession() {
  reads = 0;
  decisions = 0;
  lastAsk = undefined;
  lastPut = undefined;
  lastDecision = undefined;
  answer = ANSWER;
  let current = plan;
  mockApi({
    ...baseRoutes(),
    [`GET ${S7}`]: () => {
      reads += 1;
      return prepSession([activityTurn(current)], { last_kind: "activity" });
    },
    [`PUT ${PLAN_API}`]: (call: MockCall) => {
      lastPut = call;
      current = afterSave(call.body as Record<string, unknown>);
      return activityTurn(current);
    },
    [`POST ${ASK_API}`]: (call: MockCall) => {
      lastAsk = call;
      return answer;
    },
    [`POST ${DECISION_API}`]: (call: MockCall) => {
      decisions += 1;
      lastDecision = call;
      return { ok: true };
    },
  });
  signIn();
  renderApp("/prep/7");
}

/** Open 「問 Manna」 for one part, ask `request`, and leave Manna's answer on screen. */
async function askAbout(user: UserEvent, part: string, request: string) {
  await user.click(await screen.findByRole("button", { name: `問 Manna：${part}` }));
  const box = await screen.findByRole("form", { name: `問 Manna：${part}` });
  await user.type(within(box).getByLabelText("想問 Manna 什麼，或請它怎麼改這一部分？"), request);
  await user.click(within(box).getByRole("button", { name: "送出" }));
}

describe("課堂活動的一部分，問 Manna", () => {
  it("採用建議：自己存回去，焦点回到 「問 Manna」", async () => {
    openSession();
    const user = userEvent.setup();
    await askAbout(user, "複習與評量", REQUEST);
    expect(await screen.findByText(ANSWER.reply)).toBeInTheDocument();
    expect(lastAsk?.body).toEqual({ part: "review", request: REQUEST });
    await user.click(screen.getByRole("button", { name: "採用" }));

    await waitFor(() =>
      expect(lastPut?.body).toMatchObject({
        part: "review",
        before: ANSWER.before,
        after: ANSWER.after,
        from_ask: { interaction_id: 55, edited: false },
      }),
    );
    expect(await screen.findByText(ANSWER.after.review)).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    await waitFor(() => expect(screen.getByRole("button", { name: "問 Manna：複習與評量" })).toHaveFocus());
  });

  it("「改一改再存」：編輯區帶著建議打開，改一個欄位就存回去", async () => {
    openSession();
    answer = PREPARE_ANSWER;
    const user = userEvent.setup();
    await askAbout(user, "課前準備", PREPARE_REQUEST);
    await user.click(await screen.findByRole("button", { name: "改一改再存" }));

    const form = await screen.findByRole("form", { name: "編輯課前準備" });
    const field = within(form).getByLabelText("背景連結");
    expect(field).toHaveValue(PREPARE_ANSWER.after.background);
    await user.clear(field);
    await user.type(field, "從學生家里下大雨的經驗帶入。");
    await user.click(within(form).getByRole("button", { name: "儲存" }));

    await waitFor(() =>
      expect(lastPut?.body).toMatchObject({
        part: "prepare",
        before: PREPARE_ANSWER.before,
        from_ask: { interaction_id: 55, edited: true },
      }),
    );
    const sent = lastPut?.body as { after: PlanPartValue };
    expect((sent.after as { background: string }).background).toBe("從學生家里下大雨的經驗帶入。");
  });

  it("「不要」 拒絕那次互動；沒有建議的回答只有回覆和 「知道了」", async () => {
    openSession();
    const user = userEvent.setup();
    await askAbout(user, "複習與評量", REQUEST);
    await user.click(screen.getByRole("button", { name: "不要" }));
    await waitFor(() => expect(lastDecision?.body).toEqual({ decision: "reject" }));
    expect(screen.queryByRole("button", { name: "採用" })).toBeNull();

    // Esc 有建議時和 「不要」 一樣：拒絕那次互動，再關掉問 Manna。
    await askAbout(user, "複習與評量", REQUEST);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(decisions).toBe(2));
    expect(screen.queryByRole("form", { name: "問 Manna：複習與評量" })).toBeNull();

    answer = { ...ANSWER, after: null };
    await askAbout(user, "複習與評量", REQUEST);
    expect(await screen.findByText(ANSWER.reply)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "知道了" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "採用" })).toBeNull();
  });
});
