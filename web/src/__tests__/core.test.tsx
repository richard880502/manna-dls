import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CoreAssistRequest, CoreDraftRequest } from "../api/types";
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

function coreRoutes(extra: Record<string, unknown> = {}, cfg = {}) {
  const version = coreVersion([focus(11, 1, "倒裝句的語意功能")]);
  return {
    ...baseRoutes(cfg),
    [`GET ${CORE}`]: version,
    [`PUT ${DRAFT}`]: (call: MockCall) => {
      const body = call.body as CoreDraftRequest;
      return coreVersion(
        body.focuses.map((f, i) => focus(f.id ?? 900 + i, f.position, f.big_idea)),
      );
    },
    ...extra,
  };
}

async function cell(name: RegExp) {
  return within(await screen.findByRole("group", { name }));
}

describe("CoRe page", () => {
  it("shows the pre-question and short prompts only (help text hidden until 需要協助)", async () => {
    signIn();
    mockApi(coreRoutes());
    renderApp("/units/1/core");
    expect(
      await screen.findByText(/學完這個單元後，你希望學生帶走哪 2–3 個可以遷移到新情境的重要概念/),
    ).toBeInTheDocument();
    expect(await screen.findByRole("group", { name: /你希望學生學會什麼？/ })).toBeInTheDocument();
    expect(screen.queryByText("學生最後要真正學會、能運用或能表達什麼")).not.toBeInTheDocument();
  });

  it("「目前沒有想法」 clears the answer, sends status no_idea, and restores the text when cancelled", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/你希望學生學會什麼？/);
    const textarea = q1.getByRole("textbox");
    await user.type(textarea, "Students can explain inversion.");
    await user.click(q1.getByRole("checkbox", { name: "目前沒有想法" }));

    expect(textarea).toHaveValue("");
    expect(textarea).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    let body = {} as CoreDraftRequest;
    await waitFor(() => {
      body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
      expect(body?.focuses?.[0]?.responses.Q1?.status).toBe("no_idea");
    });
    expect(body.focuses).toHaveLength(1);
    expect(body.focuses[0]?.id).toBe(11);
    expect(body.focuses[0]?.responses.Q1).toEqual({ answer: "", status: "no_idea", content_source: "self" });
    expect(JSON.stringify(body)).not.toContain("Students can explain inversion.");

    // cancel: the text comes back and is sent as filled
    await user.click(q1.getByRole("checkbox", { name: "目前沒有想法" }));
    expect(textarea).toHaveValue("Students can explain inversion.");
    expect(textarea).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => {
      body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
      expect(body.focuses[0]?.responses.Q1).toEqual({
        answer: "Students can explain inversion.",
        status: "filled",
        content_source: "self",
      });
    });
    expect(body.focuses[0]?.responses.Q2).toEqual({ answer: "", status: "blank", content_source: "self" });
  });

  it("saves on window blur and flushes later edits when leaving the editor", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    const { unmount } = renderApp("/units/1/core");
    const textarea = (await cell(/你希望學生學會什麼？/)).getByRole("textbox");
    await user.type(textarea, "First draft");
    expect(api.callsTo("PUT", DRAFT)).toHaveLength(0);
    fireEvent.blur(window);
    await waitFor(() => expect(api.callsTo("PUT", DRAFT)).toHaveLength(1));
    expect(await screen.findByText(/已儲存 \d{2}:\d{2}/)).toBeInTheDocument();

    await user.type(textarea, " with one last edit");
    unmount();
    await waitFor(() => expect(api.callsTo("PUT", DRAFT)).toHaveLength(2));
    expect((api.lastBody("PUT", DRAFT) as CoreDraftRequest).focuses[0]?.responses.Q1?.answer)
      .toBe("First draft with one last edit");
  });

  it("layered help: level 1 first, level 2 only when the teacher continues; AI text never enters the answer", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `AI 提示第${req.level}層：想想學生的真實溝通情境` },
            sources: [],
          };
        },
        "POST /api/ai/101/decision": { ok: true },
        "POST /api/ai/102/decision": { ok: true },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    const textarea = q2.getByRole("textbox");
    await user.type(textarea, "我自己的想法");
    expect(q2.queryByRole("combobox", { name: "內容來源" })).not.toBeInTheDocument();

    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境")).toBeInTheDocument();
    // help text (第一層題意說明) appears only now
    expect(within(panel).getByText("與本單元、後續學習或真實溝通有什麼關係")).toBeInTheDocument();

    expect(api.callsTo("POST", "/api/core/assist").map((c) => c.body)).toEqual([
      { unit_id: 1, focus_id: 11, question_id: "Q2", level: 1 },
    ]);
    expect(textarea).toHaveValue("我自己的想法");
    for (const box of screen.getAllByRole("textbox")) {
      expect((box as HTMLTextAreaElement).value).not.toContain("AI 提示");
    }

    // rating + 回答 → decision endpoint
    await user.click(within(panel).getByRole("button", { name: "有幫助" }));
    await user.click(within(panel).getByRole("button", { name: "回答" }));
    await waitFor(() =>
      expect(api.callsTo("POST", "/api/ai/101/decision").map((c) => c.body)).toEqual([
        { decision: "answer", thumbs: "up" },
      ]),
    );
    // content source selector appears once AI help was seen
    expect(q2.getByRole("combobox", { name: "內容來源" })).toHaveValue("self");

    // still no level 2 until the teacher asks
    expect(api.callsTo("POST", "/api/core/assist")).toHaveLength(1);

    const steps = within(screen.getByRole("group", { name: "協助層級" }));
    expect(steps.getByText("共 2 層，目前第 1 層")).toBeInTheDocument();
    await user.click(steps.getByRole("button", { name: "繼續：提供思考面向" }));
    expect(await within(panel).findByText("AI 提示第2層：想想學生的真實溝通情境")).toBeInTheDocument();
    await waitFor(() =>
      expect(within(panel).getByRole("article", { name: "第 2 層" })).toHaveFocus(),
    );
    expect(api.callsTo("POST", "/api/core/assist").map((c) => (c.body as CoreAssistRequest).level)).toEqual([1, 2]);
    expect(textarea).toHaveValue("我自己的想法");
    expect(
      within(screen.getByRole("group", { name: "協助層級" })).getByText("共 2 層，目前第 2 層"),
    ).toBeInTheDocument();
    // only two layers: no 「繼續：…」 button is left after layer 2
    expect(within(panel).queryAllByRole("button", { name: /^繼續/ })).toHaveLength(0);

    await user.click(within(panel).getAllByRole("button", { name: "略過" })[1]!);
    await waitFor(() =>
      expect(api.callsTo("POST", "/api/ai/102/decision").map((c) => c.body)).toEqual([{ decision: "skip" }]),
    );

    // the teacher records where the content came from
    await user.selectOptions(q2.getByRole("combobox", { name: "內容來源" }), "self_after_ai");
    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => {
      const body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
      expect(body.focuses[0]?.responses.Q2).toEqual({
        answer: "我自己的想法",
        status: "filled",
        content_source: "self_after_ai",
      });
    });

    const events = api.callsTo("POST", "/api/scaffold-events").map((c) => c.body as { scaffold_code: string; action: string });
    expect(events).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ scaffold_code: "SC-CORE-HELP", action: "expand" }),
        expect.objectContaining({ scaffold_code: "SC-CORE-HELP", action: "show" }),
        expect.objectContaining({ scaffold_code: "SC-CORE-HELP", action: "use" }),
        expect.objectContaining({ scaffold_code: "SC-CORE-HELP", action: "skip" }),
      ]),
    );
  });

  it("a failed layer can be asked again", async () => {
    signIn();
    let level2Calls = 0;
    const api = mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          if (req.level === 2 && level2Calls === 0) {
            level2Calls += 1;
            return {
              interaction_id: 202,
              status: "error",
              message: "暫時無法連線，請稍後再試。",
              output: null,
              sources: [],
            };
          }
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `AI 提示第${req.level}層：想想學生的真實溝通情境` },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境")).toBeInTheDocument();

    const steps = within(screen.getByRole("group", { name: "協助層級" }));
    await user.click(steps.getByRole("button", { name: "繼續：提供思考面向" }));
    expect(await within(panel).findByText("暫時無法連線，請稍後再試。")).toBeInTheDocument();
    // the last layer failed: no 繼續 button, only a retry
    expect(within(panel).queryByRole("button", { name: /^繼續/ })).not.toBeInTheDocument();
    const retry = within(screen.getByRole("group", { name: "協助層級" })).getByRole("button", {
      name: "再試一次：提供思考面向",
    });
    expect(retry).toBeInTheDocument();

    await user.click(retry);
    expect(await within(panel).findByText("AI 提示第2層：想想學生的真實溝通情境")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/core/assist").map((c) => (c.body as CoreAssistRequest).level)).toEqual([1, 2, 2]);
  });

  it("a failed first layer offers a retry, not 繼續", async () => {
    signIn();
    let firstCalls = 0;
    const api = mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          if (req.level === 1 && firstCalls === 0) {
            firstCalls += 1;
            return {
              interaction_id: 201,
              status: "error",
              message: "暫時無法連線，請稍後再試。",
              output: null,
              sources: [],
            };
          }
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `AI 提示第${req.level}層：想想學生的真實溝通情境` },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("暫時無法連線，請稍後再試。")).toBeInTheDocument();

    const steps = within(screen.getByRole("group", { name: "協助層級" }));
    expect(steps.getByRole("button", { name: "再試一次：重新說明題意" })).toBeInTheDocument();
    expect(steps.queryByRole("button", { name: /^繼續/ })).not.toBeInTheDocument();

    await user.click(steps.getByRole("button", { name: "再試一次：重新說明題意" }));
    expect(await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/core/assist").map((c) => (c.body as CoreAssistRequest).level)).toEqual([1, 1]);

    const events = api.callsTo("POST", "/api/scaffold-events").map(
      (c) => c.body as { scaffold_code: string; action: string; trigger?: string },
    );
    expect(events).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ scaffold_code: "SC-CORE-HELP", action: "expand", trigger: "Q2-L1-retry" }),
      ]),
    );
  });

  it("opening help on another cell does not move focus to the panel", async () => {
    signIn();
    mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `AI 提示第${req.level}層：想想學生的真實溝通情境` },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境")).toBeInTheDocument();

    // another cell (Q3): HelpPanel is one instance reused for every cell
    const otherButton = screen.getAllByRole("button", { name: "需要協助" })[2]!;
    await user.click(otherButton);

    // the panel is remounted for the new cell, so it no longer shows Q2
    await waitFor(() => {
      const current = screen.getByRole("complementary", { name: "需要協助" });
      expect(current).not.toHaveTextContent("為什麼要學這個重要概念？");
    });
    const q3Panel = screen.getByRole("complementary", { name: "需要協助" });
    expect(await within(q3Panel).findByText("AI 提示第1層：想想學生的真實溝通情境")).toBeInTheDocument();
    // focus stayed on the 需要協助 button the teacher just pressed
    expect(otherButton).toHaveFocus();
  });

  it("the help panel shows 「Manna 已帶入的資訊」 once and marks what changed between layers", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `第${req.level}層提示` },
            sources: [],
            context: [
              { label: "班級特性", preview: "高一普通班" },
              {
                label: "你的備課偏好",
                preview: req.level === 1 ? "建議長度：適中" : "建議長度：詳細",
              },
            ],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("第1層提示")).toBeInTheDocument();

    const steps = within(screen.getByRole("group", { name: "協助層級" }));
    await user.click(steps.getByRole("button", { name: "繼續：提供思考面向" }));
    expect(await within(panel).findByText("第2層提示")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/core/assist").map((c) => (c.body as CoreAssistRequest).level)).toEqual([1, 2]);

    // the context block is rendered once, for the latest shown layer
    const toggles = within(panel).getAllByRole("button", { name: /Manna 已帶入的資訊/ });
    expect(toggles).toHaveLength(1);
    const toggle = toggles[0]!;
    expect(toggle).toHaveTextContent("1 項已更新");

    if (toggle.getAttribute("aria-expanded") !== "true") {
      await user.click(toggle);
    }
    const region = await within(panel).findByRole("region", { name: "Manna 已帶入的資訊" });
    expect(within(region).getByText("建議長度：詳細")).toBeInTheDocument();
    expect(within(region).queryByText("建議長度：適中")).not.toBeInTheDocument();
    expect(within(region).getAllByText("已更新")).toHaveLength(1);
  });

  it("layer 2 says a blank answer is fine for now", async () => {
    signIn();
    mockApi(
      coreRoutes({
        "POST /api/core/assist": (call: MockCall) => {
          const req = call.body as CoreAssistRequest;
          return {
            interaction_id: 100 + req.level,
            status: "shown",
            message: null,
            output: { level: req.level, text: `第${req.level}層提示` },
            sources: [],
          };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q2 = await cell(/為什麼要學這個重要概念？/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("第1層提示")).toBeInTheDocument();
    expect(
      within(panel).queryByText(
        "還沒有想法也沒關係，可以先選「目前沒有想法」，去做教案和學習單。教完後修訂單元想法時再補上。",
      ),
    ).not.toBeInTheDocument();

    const steps = within(screen.getByRole("group", { name: "協助層級" }));
    await user.click(steps.getByRole("button", { name: "繼續：提供思考面向" }));
    expect(
      await within(panel).findByText(
        "還沒有想法也沒關係，可以先選「目前沒有想法」，去做教案和學習單。教完後修訂單元想法時再補上。",
      ),
    ).toBeInTheDocument();
  });

  it("「完成單元想法」 works with every answer blank", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        "POST /api/units/1/core/complete": coreVersion([focus(11, 1, "")], {
          completed_at: "2026-11-12T09:30:00Z",
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const button = await screen.findByRole("button", { name: "完成單元想法" });
    expect(button).toBeEnabled();
    await user.click(button);

    expect(await screen.findByText(/已完成單元想法/)).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/units/1/core/complete")).toHaveLength(1);
    const body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
    expect(Object.values(body.focuses[0]!.responses).every((r) => r?.status === "blank")).toBe(true);
  });

  it("renders the message for blocked AI results and offers no answer/skip on them", async () => {
    signIn();
    mockApi(
      coreRoutes({
        "POST /api/core/assist": {
          interaction_id: 9,
          status: "blocked",
          message: "目前暫無建議，你可以繼續手動完成。",
          output: null,
          sources: [],
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q4 = await cell(/這個重要概念可能哪裡難教？/);
    await user.click(q4.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("目前暫無建議，你可以繼續手動完成。")).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "回答" })).not.toBeInTheDocument();
    expect(q4.queryByRole("combobox", { name: "內容來源" })).not.toBeInTheDocument();
  });

  it("renders a friendly message for a disabled AI result even without server text", async () => {
    signIn();
    mockApi(
      coreRoutes({
        "POST /api/core/assist": { interaction_id: null, status: "disabled", message: null, output: null, sources: [] },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/你希望學生學會什麼？/);
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    expect(await screen.findByText("AI 功能目前未開放，你可以繼續手動完成。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /繼續：/ })).not.toBeInTheDocument();
  });

  it("when ai_enabled is false, 需要協助 shows the question help without calling the AI", async () => {
    signIn();
    const api = mockApi(coreRoutes({}, { ai_enabled: false }));
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/你希望學生學會什麼？/);
    await waitFor(() => expect(api.callsTo("GET", "/api/config")).toHaveLength(1));
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(within(panel).getByText("學生最後要真正學會、能運用或能表達什麼")).toBeInTheDocument();
    expect(within(panel).getByText(/AI 功能目前未開放/)).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: /請 Manna/ })).not.toBeInTheDocument();
    expect(api.callsTo("POST", "/api/core/assist")).toHaveLength(0);
  });

  it("adds and removes focuses (max 3); a removed focus is left out of the draft", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const add = await screen.findByRole("button", { name: "＋ 新增重要概念" });
    await user.click(add);
    await user.click(add);
    expect(screen.getAllByRole("tab")).toHaveLength(3);
    expect(add).toBeDisabled();

    await user.type(screen.getByLabelText("可以遷移到新情境的重要概念 3"), "第三個重點");
    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => {
      const body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
      expect(body.focuses.map((f) => [f.id, f.position, f.big_idea])).toEqual([
        [11, 1, "倒裝句的語意功能"],
        [undefined, 2, ""],
        [undefined, 3, "第三個重點"],
      ]);
    });

    await user.click(screen.getByRole("tab", { name: /重要概念 1/ }));
    await user.click(screen.getByRole("button", { name: "移除此概念" }));
    await user.click(screen.getByRole("button", { name: "確定移除" }));
    await user.click(screen.getByRole("button", { name: "儲存草稿" }));
    await waitFor(() => {
      const body = api.lastBody("PUT", DRAFT) as CoreDraftRequest;
      // ids assigned by the previous save are reused; focus 11 is dropped
      expect(body.focuses.map((f) => [f.id, f.position, f.big_idea])).toEqual([
        [901, 1, ""],
        [902, 2, "第三個重點"],
      ]);
    });
  });

  it("scaffold logging failures never break the page", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        "POST /api/scaffold-events": () => Promise.reject(new Error("offline")),
        "POST /api/core/assist": {
          interaction_id: 3,
          status: "shown",
          message: null,
          output: { level: 1, text: "換個角度想想" },
          sources: [],
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");
    const q1 = await cell(/你希望學生學會什麼？/);
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    expect(await screen.findByText("換個角度想想")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/scaffold-events").length).toBeGreaterThan(0);
  });
});
