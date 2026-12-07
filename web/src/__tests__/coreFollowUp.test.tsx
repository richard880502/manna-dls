import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CoreAssistRequest, CoreDraftRequest, CoreFollowUp, QuestionId } from "../api/types";
import {
  baseRoutes,
  coreVersion,
  focus,
  mockApi,
  renderApp,
  signIn,
  type MockCall,
} from "../test/mockApi";

const CORE = "/api/units/1/core";
const DRAFT = "/api/units/1/core/draft";
const ASSIST = "/api/core/assist";
const FOLLOW_UPS = "/api/units/1/core/follow-ups";
const FOLLOW_UP = "/api/core/follow-ups/7";
const OPEN = "/api/core/follow-ups/7/open";
const DISMISS = "/api/core/follow-ups/7/dismiss";

/** Manna's one question about the cell the teacher just wrote. */
const QUESTION = "你寫的「先讀懂題目」是指哪一種讀法？";

/** A `CoreFollowUp` as the API returns it: everything after `offered_at` starts null. */
function followUp(overrides: Partial<CoreFollowUp> = {}): CoreFollowUp {
  return {
    id: 7,
    unit_id: 1,
    focus_id: 11,
    question_id: "Q1",
    offered_at: "2026-11-20T08:00:00Z",
    opened_at: null,
    question: null,
    answer: null,
    answered_at: null,
    dismissed_at: null,
    ...overrides,
  };
}

function coreRoutes(extra: Record<string, unknown> = {}, cfg = {}) {
  const version = coreVersion([
    // Q3 already holds an answer from the server; the teacher never touches it.
    focus(11, 1, "倒裝句的語意功能", {
      Q3: { answer: "先讀懂題目，再找出句子的重點。", status: "filled" },
    }),
  ]);
  return {
    ...baseRoutes(cfg),
    [`GET ${CORE}`]: version,
    [`PUT ${DRAFT}`]: (call: MockCall) => {
      const body = call.body as CoreDraftRequest;
      return coreVersion(
        body.focuses.map((f, i) => focus(f.id ?? 900 + i, f.position, f.big_idea)),
      );
    },
    // The offer belongs to the cell that was written; the same answer gets the same row back.
    [`POST ${FOLLOW_UPS}`]: (call: MockCall) => {
      const body = call.body as { focus_id: number; question_id: QuestionId };
      return followUp({ focus_id: body.focus_id, question_id: body.question_id });
    },
    [`POST ${ASSIST}`]: (call: MockCall) => {
      const req = call.body as CoreAssistRequest;
      return {
        interaction_id: 103,
        status: "shown",
        message: null,
        output: { level: req.level, text: QUESTION },
        sources: [],
      };
    },
    [`POST ${OPEN}`]: followUp({ opened_at: "2026-11-20T08:05:00Z", question: QUESTION }),
    [`PUT ${FOLLOW_UP}`]: (call: MockCall) => {
      const body = call.body as { answer: string };
      return followUp({
        opened_at: "2026-11-20T08:05:00Z",
        question: QUESTION,
        answer: body.answer,
        answered_at: "2026-11-20T08:06:00Z",
      });
    },
    [`POST ${DISMISS}`]: followUp({ dismissed_at: "2026-11-20T08:06:00Z" }),
    ...extra,
  };
}

/** CoRe fieldsets are named by their question label, e.g. 「Q1 你希望學生學會什麼？」. */
async function cell(name: RegExp) {
  return within(await screen.findByRole("group", { name }));
}

describe("CoRe page", () => {
  it("offers Manna's question after a written cell is left", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");
    await user.tab();

    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));
    expect(api.lastBody("POST", FOLLOW_UPS)).toEqual({ focus_id: 11, question_id: "Q1" });

    // the draft is saved first, and only then is the hint offered
    const calls = api.calls;
    const savedAt = calls.findIndex((c) => c.method === "PUT" && c.path === DRAFT);
    const offeredAt = calls.findIndex((c) => c.method === "POST" && c.path === FOLLOW_UPS);
    expect(savedAt).toBeGreaterThanOrEqual(0);
    expect(offeredAt).toBeGreaterThan(savedAt);

    const hint = await q1.findByRole("button", { name: "Manna 有個問題想問你" });
    expect(hint).toBeInTheDocument();
    // the hint never takes focus away from what the teacher is doing
    expect(hint).not.toHaveFocus();
  });

  it("does not offer for an empty, unchanged or no-idea cell", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    // an empty cell that is only visited
    const q2 = await cell(/Q2/);
    await user.click(q2.getByRole("textbox"));
    await user.tab();

    // a cell the server already filled, left without any change
    const q3 = await cell(/Q3/);
    await user.click(q3.getByRole("textbox"));
    await user.tab();

    // 「目前沒有想法」 is not a written answer
    const q4 = await cell(/Q4/);
    await user.click(q4.getByRole("checkbox", { name: "目前沒有想法" }));
    await user.tab();

    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => expect(api.callsTo("PUT", DRAFT).length).toBeGreaterThan(0));
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Manna 有個問題想問你" })).not.toBeInTheDocument();
  });

  it("asks one question and keeps the teacher's answer", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await user.tab();
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    await waitFor(() => expect(api.callsTo("POST", ASSIST)).toHaveLength(1));
    expect(api.lastBody("POST", ASSIST)).toEqual(
      expect.objectContaining({ level: 3, focus_id: 11, question_id: "Q1" }),
    );
    await waitFor(() =>
      expect(api.callsTo("POST", OPEN).map((c) => c.body)).toEqual([{ ai_interaction_id: 103 }]),
    );

    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    expect(within(region).getByText(QUESTION)).toBeInTheDocument();
    const answer = within(region).getByRole("textbox", { name: "你的回答（可以不回答）" });
    await waitFor(() => expect(answer).toHaveFocus());

    const send = within(region).getByRole("button", { name: "送出回答" });
    expect(send).toBeDisabled();
    await user.type(answer, "是指先抓出句子的主干。");
    expect(send).toBeEnabled();
    await user.click(send);

    await waitFor(() =>
      expect(api.callsTo("PUT", FOLLOW_UP).map((c) => c.body)).toEqual([
        { answer: "是指先抓出句子的主干。" },
      ]),
    );
    const done = await screen.findByRole("region", { name: "Manna 的問題" });
    expect(within(done).getByText("已送出你的回答。")).toBeInTheDocument();
  });

  it("can be ignored", async () => {
    signIn();
    const user = userEvent.setup();

    // the × next to the hint
    const api = mockApi(coreRoutes());
    const first = renderApp("/units/1/core");
    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await user.tab();
    await q1.findByRole("button", { name: "Manna 有個問題想問你" });
    await user.click(q1.getByRole("button", { name: "不用了" }));
    await waitFor(() => expect(api.callsTo("POST", DISMISS)).toHaveLength(1));
    await waitFor(() =>
      expect(
        q1.queryByRole("button", { name: "Manna 有個問題想問你" }),
      ).not.toBeInTheDocument(),
    );
    first.unmount();

    // 「先不用」 inside the open question does the same
    const second = mockApi(coreRoutes());
    renderApp("/units/1/core");
    const again = await cell(/Q1/);
    await user.type(again.getByRole("textbox"), "先讀懂題目");
    await user.tab();
    await user.click(await again.findByRole("button", { name: "Manna 有個問題想問你" }));
    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    await user.click(within(region).getByRole("button", { name: "先不用" }));
    await waitFor(() => expect(second.callsTo("POST", DISMISS)).toHaveLength(1));
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Manna 的問題" })).not.toBeInTheDocument(),
    );
  });

  it("hides a hint once the answer changes", async () => {
    signIn();
    mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");
    await user.tab();
    await q1.findByRole("button", { name: "Manna 有個問題想問你" });

    // writing more makes the hint stale, so it goes away without asking anything
    await user.type(textarea, "，再說清楚一點");
    await waitFor(() =>
      expect(
        q1.queryByRole("button", { name: "Manna 有個問題想問你" }),
      ).not.toBeInTheDocument(),
    );
    expect(screen.queryByRole("region", { name: "Manna 的問題" })).not.toBeInTheDocument();
  });

  it("shows nothing when AI is off", async () => {
    signIn();
    const api = mockApi(coreRoutes({}, { ai_enabled: false }));
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await waitFor(() => expect(api.callsTo("GET", "/api/config")).toHaveLength(1));
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await user.tab();

    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => expect(api.callsTo("PUT", DRAFT).length).toBeGreaterThan(0));
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Manna 有個問題想問你" })).not.toBeInTheDocument();
  });

  it("keeps the hint when Manna cannot ask", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: {
          interaction_id: null,
          status: "failed",
          message: "Manna 暫時無法回應。",
          output: null,
          sources: [],
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await user.tab();
    const hint = await q1.findByRole("button", { name: "Manna 有個問題想問你" });

    await user.click(hint);

    // Manna could not think of a question: the cell is still opened, without an interaction
    await waitFor(() =>
      expect(api.callsTo("POST", OPEN).map((c) => c.body)).toEqual([{ ai_interaction_id: null }]),
    );
    expect(await screen.findByText("Manna 暫時無法回應。")).toBeInTheDocument();
    expect(q1.getByRole("button", { name: "Manna 有個問題想問你" })).toBeInTheDocument();
  });
});
