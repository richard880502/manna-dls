import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CoreAssistRequest, CoreExample, UnitType } from "../api/types";
import {
  baseRoutes,
  coreVersion,
  focus,
  mockApi,
  piTeacher,
  renderApp,
  respond,
  signIn,
  unit,
  type MockCall,
} from "../test/mockApi";

const CORE = "/api/units/1/core";
const EXAMPLE = "/api/units/1/core/example";
const ASSIST = "/api/core/assist";
const IMPORT = "/api/admin/core-examples/import";

/** 「需要協助」的 AI 提示：第 1、2 層都回同一個 AiResult 形狀。 */
function assist(call: MockCall) {
  const req = call.body as CoreAssistRequest;
  return {
    interaction_id: 100 + req.level,
    status: "shown",
    message: null,
    output: { level: req.level, text: `AI 提示第${req.level}層：想想學生的真實溝通情境` },
    sources: [],
  };
}

function coreRoutes(extra: Record<string, unknown> = {}, cfg = {}) {
  const version = coreVersion([focus(11, 1, "倒裝句的語意功能")]);
  return {
    ...baseRoutes(cfg),
    [`GET ${CORE}`]: version,
    "PUT /api/units/1": (call: MockCall) => ({ ...unit, ...(call.body as object) }),
    ...extra,
  };
}

async function cell(name: RegExp) {
  return within(await screen.findByRole("group", { name }));
}

/** 打開「需要協助」，按「繼續：提供思考面向」走到第 2 層，回傳範例區。 */
async function layer2(user: ReturnType<typeof userEvent.setup>) {
  const q2 = await cell(/為什麼要學這個/);
  await user.click(q2.getByRole("button", { name: "需要協助" }));
  const panel = await screen.findByRole("complementary", { name: "需要協助" });
  await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境");
  const steps = await screen.findByRole("group", { name: "協助層級" });
  await user.click(await within(steps).findByRole("button", { name: "繼續：提供思考面向" }));
  return screen.findByRole("region", { name: "其他單元的例子" });
}

/** Reopen a cell's help panel; step to layer 2 only when it is still on layer 1. */
async function reopenLayer2(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
  const q = await cell(name);
  await user.click(q.getByRole("button", { name: "需要協助" }));
  const panel = await screen.findByRole("complementary", { name: "需要協助" });
  await within(panel).findAllByText(/AI 提示第/);
  const step = within(panel).queryByRole("button", { name: "繼續：提供思考面向" });
  if (step) await user.click(step);
  return panel;
}

/** A promise the test settles by hand, to keep a request in flight. */
function deferred<T = unknown>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function example(id: number, code: string, extra: Partial<CoreExample> = {}): CoreExample {
  return {
    id,
    code,
    version: 1,
    source_unit: "Battling Fake News",
    textbook: "龍騰英文 5",
    unit_type: "text_literacy",
    big_idea: "讀寫任務可以帶著學生查證來源",
    question_id: "Q1",
    question_prompt: "這個重點在真實溝通裡要做什麼？",
    body: "學生先讀兩篇立場相反的報導，再找出作者的立場線索。",
    version_label: "初稿",
    revised_on: "2026-11-20",
    created_at: "2026-11-01T08:00:00Z",
    ...extra,
  };
}

const fakeNews = example(1, "A-Q1");
const fakeNewsQ5 = example(2, "A-Q5", {
  question_id: "Q5",
  body: "學生把報導改寫成一段澄清文字，並標出查證的步驟。",
});
const bodiesQ1 = example(3, "B-Q1", {
  source_unit: "Bodies Speak Louder Than Words",
  big_idea: "身體動作可以把抽象重點演出來",
  body: "學生用動作演出一個句子，再說明動作為什麼這樣選。",
});
const fakeNewsQ2 = example(4, "A-Q2", { question_id: "Q2" });
const bodiesQ2 = example(5, "B-Q2", {
  source_unit: "Bodies Speak Louder Than Words",
  question_id: "Q2",
  big_idea: "身體動作可以把抽象重點演出來",
  body: "學生用動作演出一個句子，再說明動作為什麼這樣選。",
});

const examples = [fakeNews, fakeNewsQ5, bodiesQ1];

/** 後台上傳用的 CSV：十個欄位，單元類型用中文。 */
const CSV =
  "範例編號,出處單元,教材,單元類型,可以遷移到新情境的重要概念,題號,題目,範例文字,版本,修改日期\n" +
  "A-Q1,Battling Fake News,龍騰英文 5,文本讀寫,讀寫任務可以帶著學生查證來源,Q1,這個重點在真實溝通裡要做什麼？,內文一,初稿,2026-11-20\n" +
  "A-Q5,Battling Fake News,龍騰英文 5,文本讀寫,讀寫任務可以帶著學生查證來源,Q5,這個重點在真實溝通裡要做什麼？,內文二,初稿,2026-11-20\n" +
  "B-Q1,Bodies Speak Louder Than Words,龍騰英文 5,口語表達,身體動作可以把抽象重點演出來,Q1,這個重點在真實溝通裡要做什麼？,內文三,初稿,2026-11-20\n";

const aiValue = { provider: "fake", model: "fake-model", effort: "medium", timeout_secs: 60 };
const aiModel = {
  active: aiValue,
  source: "env",
  changed_by: null,
  changed_at: null,
  env_default: aiValue,
  providers: [],
  efforts: ["low", "medium", "high"],
  timeout_range: { min: 30, max: 900 },
};

const pi = { ...piTeacher, research_id: "PI-01" };

function adminRoutes(extra: Record<string, unknown> = {}) {
  let checks = 0;
  return {
    ...baseRoutes(),
    "GET /api/me": pi,
    "GET /api/admin/settings": { route_choice_enabled: true },
    "GET /api/admin/accounts": [],
    "GET /api/admin/ai-model": aiModel,
    "GET /api/admin/prompts": { groups: [], registry: [], try_keys: [], prompts: [] },
    "GET /api/admin/core-examples": examples,
    "POST /api/admin/core-examples/import": () => {
      checks += 1;
      return checks === 1
        ? { dry_run: true, rows: 3, inserted: 2, updated: 1, unchanged: 0, sha256: "x" }
        : respond(400, {
            error: {
              code: "bad_request",
              message: "第 3 列：題號必須是 Q1 到 Q8。\n第 5 列：範例編號 A-Q1 重複了。",
            },
          });
    },
    "PUT /api/admin/core-examples/A-Q1": (call: MockCall) => ({ ...fakeNews, ...(call.body as object) }),
    ...extra,
  };
}

describe("CoRe page", () => {
  it("layer 2 shows another unit's example and records which question asked", async () => {
    signIn();
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        [`GET ${EXAMPLE}`]: { example: fakeNewsQ2, unit_type: "text_literacy" },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const region = await layer2(user);
    expect(region.textContent).toContain("出處：Battling Fake News（龍騰英文 5・文本讀寫）");
    expect(region.textContent).toContain("那個單元的重要概念：讀寫任務可以帶著學生查證來源");
    expect(within(region).getByText(fakeNews.body)).toBeInTheDocument();
    expect(
      within(region).getByText("這是別的單元的寫法，只供參考；請用你自己的話寫這個單元的想法。"),
    ).toBeInTheDocument();

    const call = api.callsTo("GET", EXAMPLE)[0]!;
    expect(call.url).toContain("question_id=Q2");
    expect(call.url).toContain("focus_id=11");

    const events = api.callsTo("POST", "/api/scaffold-events").map(
      (c) => c.body as { action: string; trigger?: string },
    );
    expect(events).toEqual(
      expect.arrayContaining([expect.objectContaining({ action: "show", trigger: "Q2-L2-EX" })]),
    );
  });

  it("without a unit type the example section suggests picking one", async () => {
    signIn();
    const user = userEvent.setup();
    let response: { example: CoreExample | null; unit_type: UnitType | null } = {
      example: fakeNews,
      unit_type: null,
    };
    mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        [`GET ${EXAMPLE}`]: () => response,
      }),
    );
    const app = renderApp("/units/1/core");

    const region = await layer2(user);
    expect(region.textContent).toContain("在頁面上方選這個單元的類型，例子會更接近你的單元。");

    app.unmount();
    response = { example: fakeNews, unit_type: "text_literacy" };
    renderApp("/units/1/core");

    const again = await layer2(user);
    expect(again.textContent).not.toContain("在頁面上方選這個單元的類型");
  });

  it("no example for the question says so", async () => {
    signIn();
    mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        [`GET ${EXAMPLE}`]: { example: null, unit_type: "text_literacy" },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const region = await layer2(user);
    expect(within(region).getByText("這一題目前還沒有可以參考的例子。")).toBeInTheDocument();
    expect(region.textContent).not.toContain("出處：");
  });

  it("the example can be shown when AI is off", async () => {
    signIn();
    const api = mockApi(
      coreRoutes(
        { [`GET ${EXAMPLE}`]: { example: fakeNews, unit_type: "text_literacy" } },
        { ai_enabled: false },
      ),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/你希望學生學會什麼？/);
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    await user.click(within(panel).getByRole("button", { name: "看其他單元的例子" }));

    const region = await screen.findByRole("region", { name: "其他單元的例子" });
    expect(region.textContent).toContain("出處：Battling Fake News（龍騰英文 5・文本讀寫）");
    expect(region).toHaveFocus();
    expect(api.callsTo("GET", EXAMPLE)).toHaveLength(1);
    expect(api.callsTo("POST", ASSIST)).toHaveLength(0);

    const events = api.callsTo("POST", "/api/scaffold-events").map(
      (c) => c.body as { action: string; trigger?: string },
    );
    expect(events).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ action: "expand", trigger: "Q1-EX" }),
        expect.objectContaining({ action: "show", trigger: "Q1-EX" }),
      ]),
    );
  });

  it("picking a unit type saves it", async () => {
    signIn();
    const api = mockApi(coreRoutes());
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "文本讀寫" }));

    expect(api.lastBody("PUT", "/api/units/1")).toEqual({ unit_type: "text_literacy" });
    expect(await within(types).findByRole("status")).toHaveTextContent("已儲存");
    expect(within(types).getByRole("radio", { name: "文本讀寫" })).toBeChecked();
  });

  it("picking a unit type refreshes the example shown", async () => {
    signIn();
    let saved = false;
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        "PUT /api/units/1": (call: MockCall) => {
          saved = true;
          return { ...unit, ...(call.body as object) };
        },
        [`GET ${EXAMPLE}`]: () =>
          saved
            ? { example: bodiesQ2, unit_type: "text_literacy" }
            : { example: fakeNewsQ2, unit_type: null },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const region = await layer2(user);
    expect(region.textContent).toContain("在頁面上方選這個單元的類型");

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "文本讀寫" }));

    await waitFor(async () => {
      const shown = await screen.findByRole("region", { name: "其他單元的例子" });
      expect(shown.textContent).toContain("Bodies Speak Louder Than Words");
      expect(shown.textContent).not.toContain("在頁面上方選這個單元的類型");
    });
    expect(api.callsTo("GET", EXAMPLE)).toHaveLength(2);

    const events = api.callsTo("POST", "/api/scaffold-events").map(
      (c) => c.body as { action: string; trigger?: string },
    );
    expect(events).toEqual(
      expect.arrayContaining([expect.objectContaining({ action: "show", trigger: "Q2-EX-retype" })]),
    );
  });

  it("an example seen in another cell comes back after a unit-type change", async () => {
    signIn();
    let saved = false;
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        "PUT /api/units/1": (call: MockCall) => {
          saved = true;
          return { ...unit, ...(call.body as object) };
        },
        [`GET ${EXAMPLE}`]: () =>
          saved
            ? { example: fakeNewsQ2, unit_type: "text_literacy" }
            : { example: fakeNewsQ2, unit_type: null },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    await layer2(user);
    expect(await screen.findByRole("region", { name: "其他單元的例子" })).toBeInTheDocument();

    // The teacher moves to another question before changing the unit type.
    const q1 = await cell(/你希望學生學會什麼？/);
    await user.click(q1.getByRole("button", { name: "需要協助" }));

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "文本讀寫" }));
    expect(await within(types).findByRole("status")).toHaveTextContent("已儲存");

    // Coming back to the question shows the example again.
    await reopenLayer2(user, /為什麼要學這個/);
    const region = await screen.findByRole("region", { name: "其他單元的例子" });
    expect(region.textContent).toContain("出處：Battling Fake News（龍騰英文 5・文本讀寫）");
    expect(within(region).getByText(fakeNewsQ2.body)).toBeInTheDocument();

    await waitFor(() => expect(api.callsTo("GET", EXAMPLE)).toHaveLength(2));
    const events = api.callsTo("POST", "/api/scaffold-events").map(
      (c) => c.body as { action: string; trigger?: string },
    );
    expect(events).toEqual(
      expect.arrayContaining([expect.objectContaining({ action: "show", trigger: "Q2-EX-retype" })]),
    );
  });

  it("an example still loading when the type changes is fetched again", async () => {
    signIn();
    const loading = deferred<{ example: CoreExample | null; unit_type: UnitType | null }>();
    let calls = 0;
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        [`GET ${EXAMPLE}`]: () => {
          calls += 1;
          return calls === 1 ? loading.promise : { example: bodiesQ2, unit_type: "oral" };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    // Reach layer 2 while the example request is still in flight.
    const q2 = await cell(/為什麼要學這個/);
    await user.click(q2.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    await within(panel).findByText("AI 提示第1層：想想學生的真實溝通情境");
    const steps = await screen.findByRole("group", { name: "協助層級" });
    await user.click(await within(steps).findByRole("button", { name: "繼續：提供思考面向" }));
    await within(panel).findByText("AI 提示第2層：想想學生的真實溝通情境");

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "口語表達" }));
    expect(await within(types).findByRole("status")).toHaveTextContent("已儲存");

    // The open cell re-fetches at once, even though the first request never settled.
    await waitFor(() => expect(api.callsTo("GET", EXAMPLE)).toHaveLength(2));
    await act(async () => {
      loading.resolve({ example: fakeNewsQ2, unit_type: null });
      await loading.promise;
    });

    const region = await screen.findByRole("region", { name: "其他單元的例子" });
    expect(await within(region).findByText(/Bodies Speak Louder Than Words/)).toBeInTheDocument();
    expect(region.textContent).not.toContain("在頁面上方選這個單元的類型");
  });

  it("the example button shows when the AI layer fails", async () => {
    signIn();
    mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: () => ({
          interaction_id: 201,
          status: "error",
          message: "暫時無法連線，請稍後再試。",
          output: null,
          sources: [],
        }),
        [`GET ${EXAMPLE}`]: { example: fakeNews, unit_type: "text_literacy" },
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const q1 = await cell(/你希望學生學會什麼？/);
    await user.click(q1.getByRole("button", { name: "需要協助" }));
    const panel = await screen.findByRole("complementary", { name: "需要協助" });
    expect(await within(panel).findByText("暫時無法連線，請稍後再試。")).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "看其他單元的例子" }));

    const region = await screen.findByRole("region", { name: "其他單元的例子" });
    expect(region.textContent).toContain("出處：Battling Fake News（龍騰英文 5・文本讀寫）");
    expect(region).toHaveFocus();
  });

  it("a failed unit-type save shows the saved type again", async () => {
    signIn();
    mockApi(
      coreRoutes({
        "PUT /api/units/1": respond(500, {
          error: { code: "internal", message: "伺服器錯誤" },
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "口語表達" }));

    expect(await within(types).findByText(/伺服器錯誤/)).toBeInTheDocument();
    expect(within(types).getByRole("radio", { name: "口語表達" })).not.toBeChecked();
    expect(within(types).getByRole("radio", { name: "文本讀寫" })).not.toBeChecked();
  });

  it("a second unit type chosen while saving is sent after the first", async () => {
    signIn();
    const saving = deferred();
    let savedType: UnitType | null = null;
    const api = mockApi(
      coreRoutes({
        [`POST ${ASSIST}`]: assist,
        "PUT /api/units/1": (call: MockCall) => {
          const body = call.body as { unit_type: UnitType };
          if (body.unit_type === "text_literacy") return saving.promise;
          savedType = "oral";
          return { ...unit, unit_type: "oral" };
        },
        [`GET ${EXAMPLE}`]: () => ({ example: fakeNewsQ2, unit_type: savedType }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core");

    // An example is open in this cell before the first save starts.
    await layer2(user);
    expect(await screen.findByRole("region", { name: "其他單元的例子" })).toBeInTheDocument();

    const types = await screen.findByRole("group", { name: "單元類型" });
    await user.click(within(types).getByRole("radio", { name: "文本讀寫" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/units/1")).toHaveLength(1));

    // The second choice waits for the first save to finish.
    await user.click(within(types).getByRole("radio", { name: "口語表達" }));
    expect(api.callsTo("PUT", "/api/units/1")).toHaveLength(1);

    await act(async () => {
      saving.resolve({ ...unit, unit_type: "text_literacy" });
      await saving.promise;
    });

    await waitFor(() => expect(api.callsTo("PUT", "/api/units/1")).toHaveLength(2));
    expect(api.lastBody("PUT", "/api/units/1")).toEqual({ unit_type: "oral" });
    expect(within(types).getByRole("radio", { name: "口語表達" })).toBeChecked();
    expect(await within(types).findByRole("status")).toHaveTextContent("已儲存");
    // The reset runs once for the whole queue: one extra example fetch for the open cell.
    await waitFor(() => expect(api.callsTo("GET", EXAMPLE)).toHaveLength(2));
  });
});

describe("CoRe 範例庫 (pi)", () => {
  it("lists the examples grouped by example unit", async () => {
    signIn();
    mockApi(adminRoutes());
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    expect(await section.findByText("目前有 3 則範例。")).toBeInTheDocument();
    expect(section.getAllByRole("heading", { level: 3 }).map((h) => h.textContent)).toEqual([
      "Battling Fake News",
      "Bodies Speak Louder Than Words",
    ]);
    expect(section.getByText(fakeNews.body)).toBeInTheDocument();
    expect(section.getByText(fakeNewsQ5.body)).toBeInTheDocument();
    expect(section.getByText(bodiesQ1.body)).toBeInTheDocument();
  });

  it("checks a CSV before importing and shows row errors", async () => {
    signIn();
    const api = mockApi(adminRoutes());
    const user = userEvent.setup();
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    await user.upload(
      section.getByLabelText("選擇範例 CSV"),
      new File([CSV], "examples.csv", { type: "text/csv" }),
    );

    await user.click(section.getByRole("button", { name: "先檢查" }));
    expect(await section.findByText("檢查完成：共 3 則，會新增 2、更新 1、不變 0。")).toBeInTheDocument();
    const dryRun = api.callsTo("POST", IMPORT)[0]!;
    expect(dryRun.url).toContain("dry_run=true");
    expect(dryRun.rawBody).toBe(CSV);

    await user.click(section.getByRole("button", { name: "先檢查" }));
    expect(await section.findByText(/第 3 列：題號必須是 Q1 到 Q8。/)).toBeInTheDocument();
    expect(section.getByText(/第 5 列：範例編號 A-Q1 重複了。/)).toBeInTheDocument();
  });

  it("edits an example in place", async () => {
    signIn();
    const api = mockApi(adminRoutes());
    const user = userEvent.setup();
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    await user.click(await section.findByRole("button", { name: "修改 A-Q1" }));

    const body = await section.findByLabelText("範例文字");
    expect(body).toHaveValue(fakeNews.body);
    expect(section.getByLabelText("範例編號")).toHaveAttribute("readonly");

    await user.clear(body);
    await user.type(body, "改寫後的範例文字");
    await user.click(section.getByRole("button", { name: "儲存" }));

    expect(api.lastBody("PUT", "/api/admin/core-examples/A-Q1")).toEqual({
      code: "A-Q1",
      source_unit: "Battling Fake News",
      textbook: "龍騰英文 5",
      unit_type: "text_literacy",
      big_idea: "讀寫任務可以帶著學生查證來源",
      question_id: "Q1",
      question_prompt: "這個重點在真實溝通裡要做什麼？",
      body: "改寫後的範例文字",
      version_label: "初稿",
      revised_on: "2026-11-20",
    });
    await waitFor(() =>
      expect(api.callsTo("GET", "/api/admin/core-examples").length).toBeGreaterThanOrEqual(2),
    );
  });

  it("importing reloads the list", async () => {
    signIn();
    const api = mockApi(
      adminRoutes({
        "POST /api/admin/core-examples/import": () => ({
          dry_run: false,
          rows: 3,
          inserted: 2,
          updated: 1,
          unchanged: 0,
          sha256: "x",
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    await section.findByText("目前有 3 則範例。");
    await user.upload(
      section.getByLabelText("選擇範例 CSV"),
      new File([CSV], "examples.csv", { type: "text/csv" }),
    );
    await user.click(section.getByRole("button", { name: "匯入" }));

    expect(await section.findByText("已匯入：新增 2、更新 1、不變 0。")).toBeInTheDocument();
    await waitFor(() =>
      expect(api.callsTo("GET", "/api/admin/core-examples").length).toBeGreaterThanOrEqual(2),
    );
  });

  it("editing moves focus to the text and back", async () => {
    signIn();
    mockApi(adminRoutes());
    const user = userEvent.setup();
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    await section.findByText("目前有 3 則範例。");
    await user.click(await section.findByRole("button", { name: "修改 A-Q1" }));

    await waitFor(() => expect(section.getByLabelText("範例文字")).toHaveFocus());

    await user.click(section.getByRole("button", { name: "取消" }));
    await waitFor(() =>
      expect(section.getByRole("button", { name: "修改 A-Q1" })).toHaveFocus(),
    );
  });

  it("a stale edit is refused", async () => {
    signIn();
    const api = mockApi(
      adminRoutes({
        "PUT /api/admin/core-examples/A-Q1": respond(409, {
          error: { code: "conflict", message: "這則範例剛被別人改過，請重新整理再試。" },
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/admin?tab=examples");

    const section = within(await screen.findByRole("region", { name: "CoRe 範例庫" }));
    await user.click(await section.findByRole("button", { name: "修改 A-Q1" }));

    const body = await section.findByLabelText("範例文字");
    await user.clear(body);
    await user.type(body, "改寫後的範例文字");
    await user.click(section.getByRole("button", { name: "儲存" }));

    expect(
      await section.findByText("這則範例剛被別人改過，請重新整理再試。"),
    ).toBeInTheDocument();
    const put = api.callsTo("PUT", "/api/admin/core-examples/A-Q1")[0]!;
    expect(put.url).toContain("version=1");
  });
});
