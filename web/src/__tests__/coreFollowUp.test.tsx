import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CoreAssistRequest, CoreDraftRequest, CoreFollowUp, QuestionId } from "../api/types";
import {
  baseRoutes,
  coreVersion,
  focus,
  mockApi,
  renderApp,
  respond,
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
/** The second offer for the same cell, used once a question has already been answered. */
const FOLLOW_UP_8 = "/api/core/follow-ups/8";
const OPEN_8 = "/api/core/follow-ups/8/open";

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

/** A cell is left for real only when focus goes to another cell: click into another cell's textbox. */
async function leaveTo(user: ReturnType<typeof userEvent.setup>, q: RegExp) {
  await user.click((await cell(q)).getByRole("textbox"));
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
    // the teacher moves into the next cell instead of tabbing away
    const q2 = await cell(/Q2/);
    await user.click(q2.getByRole("textbox"));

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
    // only the hint text is announced: the live region holds the text, the button is not a region
    expect(q1.getByText("Manna 有個問題想問你", { selector: 'p.sr-only[aria-live="polite"]' })).toBeInTheDocument();
    // the hint never takes focus away from the cell the teacher moved into
    expect(q2.getByRole("textbox")).toHaveFocus();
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

    // 「目前沒有想法」 is not a written answer, even after something was written there
    const q4 = await cell(/Q4/);
    await user.click(q4.getByRole("textbox"));
    await user.type(q4.getByRole("textbox"), "先讀懂題目");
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
    await leaveTo(user, /Q2/);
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
    // the prompt itself is not inside any live region: only the hint text is announced
    expect(region.closest("[aria-live]")).toBeNull();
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
    await leaveTo(user, /Q2/);
    await q1.findByRole("button", { name: "Manna 有個問題想問你" });
    await user.click(q1.getByRole("button", { name: "不用了" }));
    await waitFor(() => expect(api.callsTo("POST", DISMISS)).toHaveLength(1));
    await waitFor(() =>
      expect(
        q1.queryByRole("button", { name: "Manna 有個問題想問你" }),
      ).not.toBeInTheDocument(),
    );
    // 「不用了」 hands the focus back to the cell the question was about
    expect(q1.getByRole("textbox")).toHaveFocus();
    first.unmount();

    // 「先不用」 inside the open question does the same
    const second = mockApi(coreRoutes());
    renderApp("/units/1/core");
    const again = await cell(/Q1/);
    await user.type(again.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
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
    await leaveTo(user, /Q2/);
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
    await leaveTo(user, /Q2/);
    const hint = await q1.findByRole("button", { name: "Manna 有個問題想問你" });

    await user.click(hint);

    // Manna could not think of a question: the cell is still opened, without an interaction
    await waitFor(() =>
      expect(api.callsTo("POST", OPEN).map((c) => c.body)).toEqual([{ ai_interaction_id: null }]),
    );
    expect(await screen.findByText("Manna 暫時無法回應。")).toBeInTheDocument();
    expect(q1.getByRole("button", { name: "Manna 有個問題想問你" })).toBeInTheDocument();
  });

  it("keeps focus where the teacher is when the question arrives", async () => {
    signIn();
    // Manna's question is held back until the test lets it through.
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: async () => {
          await gate;
          return {
            interaction_id: 103,
            status: "shown",
            message: null,
            output: { level: 3, text: QUESTION },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    // Manna is still thinking, so the teacher moves into another cell.
    const q2 = await cell(/Q2/);
    await user.click(q2.getByRole("textbox"));
    expect(q2.getByRole("textbox")).toHaveFocus();

    await act(async () => {
      release();
    });

    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    expect(within(region).getByText(QUESTION)).toBeInTheDocument();
    expect(api.callsTo("POST", OPEN)).toHaveLength(1);
    // the question arrives without pulling focus out of the cell being written
    expect(q2.getByRole("textbox")).toHaveFocus();
  });

  it("keeps a half-written answer across concept tabs", async () => {
    signIn();
    mockApi(
      coreRoutes({
        [`GET ${CORE}`]: coreVersion([
          focus(11, 1, "倒裝句的語意功能", {
            Q3: { answer: "先讀懂題目，再找出句子的重點。", status: "filled" },
          }),
          focus(12, 2, "主幹與修飾"),
        ]),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    const answer = within(region).getByRole("textbox", { name: "你的回答（可以不回答）" });
    await user.type(answer, "是指先抓出");

    // switching 重要概念 keeps the half-written answer and never moves focus
    await user.click(screen.getByRole("tab", { name: /重要概念 2/ }));
    // focus is back on the body: a remount must not pull it into the answer box
    act(() => {
      (document.activeElement as HTMLElement | null)?.blur();
    });
    await user.click(screen.getByRole("tab", { name: /重要概念 1/ }));

    const again = await screen.findByRole("region", { name: "Manna 的問題" });
    const kept = within(again).getByRole("textbox", { name: "你的回答（可以不回答）" });
    expect(kept).toHaveValue("是指先抓出");
    expect(kept).not.toHaveFocus();
  });

  it("starts the next question empty", async () => {
    signIn();
    let offers = 0;
    const api = mockApi(
      coreRoutes({
        [`POST ${FOLLOW_UPS}`]: (call: MockCall) => {
          offers += 1;
          const body = call.body as { focus_id: number; question_id: QuestionId };
          return followUp({
            id: offers === 1 ? 7 : 8,
            focus_id: body.focus_id,
            question_id: body.question_id,
          });
        },
        [`POST ${OPEN_8}`]: followUp({
          id: 8,
          opened_at: "2026-11-20T08:05:00Z",
          question: QUESTION,
        }),
        [`PUT ${FOLLOW_UP_8}`]: (call: MockCall) => {
          const body = call.body as { answer: string };
          return followUp({
            id: 8,
            opened_at: "2026-11-20T08:05:00Z",
            question: QUESTION,
            answer: body.answer,
            answered_at: "2026-11-20T08:06:00Z",
          });
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    const answer = within(region).getByRole("textbox", { name: "你的回答（可以不回答）" });
    await user.type(answer, "是指先抓出句子的主干。");
    await user.click(within(region).getByRole("button", { name: "送出回答" }));
    await waitFor(() =>
      expect(api.callsTo("PUT", FOLLOW_UP).map((c) => c.body)).toEqual([
        { answer: "是指先抓出句子的主干。" },
      ]),
    );

    // the same cell is written again and left again: the next question starts empty
    await user.type(q1.getByRole("textbox"), "，再說清楚一點");
    await leaveTo(user, /Q2/);
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(2));
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    const next = await screen.findByRole("region", { name: "Manna 的問題" });
    const nextAnswer = within(next).getByRole("textbox", { name: "你的回答（可以不回答）" });
    expect(nextAnswer).toHaveValue("");
    expect(within(next).getByRole("button", { name: "送出回答" })).toBeDisabled();

    // the second question is answered against the second follow-up (id 8)
    await user.type(nextAnswer, "是指先抓出句子的主干。");
    await user.click(within(next).getByRole("button", { name: "送出回答" }));
    await waitFor(() =>
      expect(api.callsTo("PUT", FOLLOW_UP_8).map((c) => c.body)).toEqual([
        { answer: "是指先抓出句子的主干。" },
      ]),
    );
  });

  it("stops asking when the hint is dismissed while Manna is thinking", async () => {
    signIn();
    // Manna's question is held back until the test lets it through.
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: async () => {
          await gate;
          return {
            interaction_id: 103,
            status: "shown",
            message: null,
            output: { level: 3, text: QUESTION },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));
    await waitFor(() => expect(api.callsTo("POST", ASSIST)).toHaveLength(1));

    // Manna is still thinking: 「不用了」 stops the ask before anything is opened
    await user.click(q1.getByRole("button", { name: "不用了" }));
    await waitFor(() => expect(api.callsTo("POST", DISMISS)).toHaveLength(1));

    await act(async () => {
      release();
    });
    // let the pending work finish first: "no open call" must not pass only because the
    // page had not reached the open call yet
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });

    expect(api.callsTo("POST", OPEN)).toHaveLength(0);
    expect(screen.queryByRole("region", { name: "Manna 的問題" })).not.toBeInTheDocument();
  });

  it("never pulls focus in later once the question arrived elsewhere", async () => {
    signIn();
    // Manna's question is held back until the test lets it through.
    let releaseAsk!: () => void;
    const askGate = new Promise<void>((resolve) => {
      releaseAsk = resolve;
    });
    // The draft save the test triggers waits until it lets it through.
    let releaseSave!: () => void;
    const saveGate = new Promise<void>((resolve) => {
      releaseSave = resolve;
    });
    let holdSave = false;
    const api = mockApi(
      coreRoutes({
        // a second 重要概念, so the prompt can be remounted by switching tabs
        [`GET ${CORE}`]: coreVersion([
          focus(11, 1, "倒裝句的語意功能", {
            Q3: { answer: "先讀懂題目，再找出句子的重點。", status: "filled" },
          }),
          focus(12, 2, "主幹與修飾"),
        ]),
        [`POST ${ASSIST}`]: async () => {
          await askGate;
          return {
            interaction_id: 103,
            status: "shown",
            message: null,
            output: { level: 3, text: QUESTION },
            sources: [],
          };
        },
        [`PUT ${DRAFT}`]: async (call: MockCall) => {
          if (holdSave) await saveGate;
          const body = call.body as CoreDraftRequest;
          return coreVersion(
            body.focuses.map((f, i) => focus(f.id ?? 900 + i, f.position, f.big_idea)),
          );
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    // Manna is still thinking, so the teacher moves into another cell.
    const q2 = await cell(/Q2/);
    await user.click(q2.getByRole("textbox"));
    expect(q2.getByRole("textbox")).toHaveFocus();

    await act(async () => {
      releaseAsk();
    });

    const region = await screen.findByRole("region", { name: "Manna 的問題" });
    expect(within(region).getByText(QUESTION)).toBeInTheDocument();
    // the question arrives without pulling focus out of the cell being written
    expect(q2.getByRole("textbox")).toHaveFocus();

    // the one-time focus request is spent, so a later save never pulls focus into the box
    holdSave = true;
    await user.type(q2.getByRole("textbox"), "，再說清楚一點");
    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => expect(api.callsTo("PUT", DRAFT).length).toBeGreaterThan(1));

    act(() => {
      (document.activeElement as HTMLElement | null)?.blur();
    });

    await act(async () => {
      holdSave = false;
      releaseSave();
    });

    const still = screen.getByRole("region", { name: "Manna 的問題" });
    expect(within(still).getByRole("textbox", { name: "你的回答（可以不回答）" })).not.toHaveFocus();

    // a remount must not pull focus either: focus is still on the body when the prompt
    // mounts again, so switching tabs with a plain click (which never moves focus) is enough
    act(() => {
      (document.activeElement as HTMLElement | null)?.blur();
    });
    const tab = screen.getByRole("tab", { name: /重要概念 2/ });
    act(() => tab.click());
    act(() => screen.getByRole("tab", { name: /重要概念 1/ }).click());

    const remounted = await screen.findByRole("region", { name: "Manna 的問題" });
    expect(
      within(remounted).getByRole("textbox", { name: "你的回答（可以不回答）" }),
    ).not.toHaveFocus();
  });

  it("clicking the cell's own help is not leaving it", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    // the click lands on a control inside the same cell, so the cell was not left
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    await waitFor(() => expect(api.callsTo("POST", ASSIST)).toHaveLength(1));

    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Manna 有個問題想問你" })).not.toBeInTheDocument();

    await leaveTo(user, /Q2/);
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));
    expect(api.lastBody("POST", FOLLOW_UPS)).toEqual({ focus_id: 11, question_id: "Q1" });
  });

  it("a Safari click on the cell's own control waits for the next focus", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");
    // Safari does not focus the button on click: the pointer-down is all the blur can see
    act(() => {
      q1
        .getByRole("button", { name: "需要協助" })
        .dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    act(() => {
      textarea.blur();
    });
    // the cell is not left yet: the deferred leave waits for the next focus
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);

    // the next focus outside the cell decides it: the cell was left
    await leaveTo(user, /Q2/);
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));

    // a pointer-down on the answer box itself is a real leave: no further focus is needed
    await user.click(textarea);
    await user.type(textarea, "，再說清楚一點");
    act(() => {
      textarea.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    act(() => {
      textarea.blur();
    });
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(2));
  });

  it("offers for the newer answer when the cell is left again while saving", async () => {
    signIn();
    // The first draft save waits until the test lets it through.
    let releaseSave!: () => void;
    const saveGate = new Promise<void>((resolve) => {
      releaseSave = resolve;
    });
    let holdSave = false;
    const api = mockApi(
      coreRoutes({
        [`PUT ${DRAFT}`]: async (call: MockCall) => {
          if (holdSave) await saveGate;
          const body = call.body as CoreDraftRequest;
          return coreVersion(
            body.focuses.map((f, i) => focus(f.id ?? 900 + i, f.position, f.big_idea)),
          );
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");

    // leaving starts an offer whose draft save is still running
    holdSave = true;
    await leaveTo(user, /Q2/);
    await waitFor(() => expect(api.callsTo("PUT", DRAFT).length).toBeGreaterThan(0));

    // the teacher writes more and leaves again while that offer is still saving
    await user.click(textarea);
    await user.type(textarea, "，再說清楚一點");
    await leaveTo(user, /Q2/);

    await act(async () => {
      holdSave = false;
      releaseSave();
    });

    // the older answer is dropped and exactly one hint follows the newer one
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));
    expect(api.lastBody("POST", FOLLOW_UPS)).toEqual({ focus_id: 11, question_id: "Q1" });
    const kinds = api.calls.map((c) => `${c.method} ${c.path}`);
    const offeredAt = kinds.lastIndexOf(`POST ${FOLLOW_UPS}`);
    expect(kinds.lastIndexOf(`PUT ${DRAFT}`, offeredAt)).toBeLessThan(offeredAt);
    expect(await q1.findByRole("button", { name: "Manna 有個問題想問你" })).toBeInTheDocument();
  });

  it("coming back after a Safari click on the cell's own help still offers", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");
    // Safari does not focus the button on click: the pointer-down is all the blur can see
    act(() => {
      q1
        .getByRole("button", { name: "需要協助" })
        .dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    act(() => {
      textarea.blur();
    });
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);

    // coming back into the same answer box is not a fresh visit: the waiting leave is dropped
    await user.click(textarea);
    // let the pending work finish first: a wrongly made leave would only post its offer
    // after the draft save
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);

    // the cell is left for real once focus goes to another cell, and the answer written now is offered
    await leaveTo(user, /Q2/);
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));
    expect(api.lastBody("POST", FOLLOW_UPS)).toEqual({ focus_id: 11, question_id: "Q1" });
  });

  it("a waiting leave is made when the concept tab changes", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        [`GET ${CORE}`]: coreVersion([
          focus(11, 1, "倒裝句的語意功能", {
            Q3: { answer: "先讀懂題目，再找出句子的重點。", status: "filled" },
          }),
          focus(12, 2, "主幹與修飾"),
        ]),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "先讀懂題目");
    act(() => {
      q1
        .getByRole("button", { name: "需要協助" })
        .dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    act(() => {
      textarea.blur();
    });
    expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(0);

    // switching 重要概念 unmounts the cell, so the leave it was waiting for is made then.
    // A Safari click on a tab does not focus it: focus stays on the body, so only the
    // unmount can make the waiting leave.
    expect(document.activeElement).toBe(document.body);
    const tab = screen.getByRole("tab", { name: /重要概念 2/ });
    act(() => tab.click());
    await waitFor(() => expect(api.callsTo("POST", FOLLOW_UPS)).toHaveLength(1));
    expect(api.lastBody("POST", FOLLOW_UPS)).toEqual({ focus_id: 11, question_id: "Q1" });
  });

  it("drops the hint when the question was dismissed elsewhere", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        [`POST ${OPEN}`]: respond(409, {
          error: { code: "conflict", message: "這個問題已經關掉了。" },
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/Q1/);
    await user.type(q1.getByRole("textbox"), "先讀懂題目");
    await leaveTo(user, /Q2/);
    await user.click(await q1.findByRole("button", { name: "Manna 有個問題想問你" }));

    // Manna was asked once, and the refused open drops the hint instead of showing an error
    await waitFor(() => expect(api.callsTo("POST", ASSIST)).toHaveLength(1));
    // the open call only follows the assist, so it needs its own wait
    await waitFor(() => expect(api.callsTo("POST", OPEN)).toHaveLength(1));
    await waitFor(() =>
      expect(
        q1.queryByRole("button", { name: "Manna 有個問題想問你" }),
      ).not.toBeInTheDocument(),
    );
    expect(screen.queryByRole("region", { name: "Manna 的問題" })).not.toBeInTheDocument();
  });
});
