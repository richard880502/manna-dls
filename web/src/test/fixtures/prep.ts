import type { ActivityPlan, ActivityStep, PrepSession, PrepSessionSummary, PrepTurn, SaveWorksheetRequest, WorksheetState, WsAudience } from "../../api/types";
import { mockApi, type MockCall } from "../mockApi";
import { versionedPrepSheet, versionedPrepWorksheet } from "./worksheet";

const STARTED_AT = "2026-11-15T08:00:00Z";

export function prepTurn(overrides: Partial<PrepTurn> = {}): PrepTurn {
  return {
    id: 1,
    seq: 1,
    kind: "chat",
    request: "",
    status: "done",
    error: null,
    worksheet: null,
    template: null,
    images: [],
    progress: null,
    result: null,
    interaction_id: null,
    created_at: STARTED_AT,
    finished_at: "2026-11-15T08:01:00Z",
    compared: false,
    rateable: false,
    ...overrides,
  };
}

export function prepSession(
  turns: PrepTurn[],
  overrides: Partial<Omit<PrepSession, "turns">> = {},
): PrepSession {
  return {
    id: 7,
    title: "The Umbrella Stand",
    material: null,
    topic: null,
    class: null,
    template: null,
    turn_count: turns.length,
    comparing: false,
    last_kind: turns.at(-1)?.kind ?? null,
    kinds: [...new Set(turns.map((turn) => turn.kind))].sort(),
    updated_at: "2026-11-15T09:00:00Z",
    created_at: STARTED_AT,
    turns: turns.map((turn, index) => ({ ...turn, seq: index + 1 })),
    running: turns.some((turn) => turn.status === "running"),
    next: [],
    options: {},
    preview_worksheet: null,
    preview_text: null,
    source_worksheet_id: null,
    source_worksheet: null,
    material_paragraphs: null,
    material_selected: null,
    ...overrides,
  };
}

/** A session as 我的備課 lists it; `kinds` follows `last_kind`. */
export function prepSummary(overrides: Partial<PrepSessionSummary> = {}): PrepSessionSummary {
  const last_kind = overrides.last_kind === undefined ? "worksheet" : overrides.last_kind;
  return {
    id: 7,
    title: "The Umbrella Stand",
    material: { id: 5, title: "The Umbrella Stand" },
    topic: null,
    class: null,
    template: null,
    turn_count: 1,
    last_kind,
    kinds: last_kind ? [last_kind] : [],
    preview_worksheet: null,
    preview_text: null,
    source_worksheet_id: null,
    updated_at: "2026-11-15T09:00:00Z",
    created_at: STARTED_AT,
    ...overrides,
  };
}

/** A small version 4 plan: one goal of each kind, two steps, 課前準備 and 複習與評量. */
export const activityPlan: ActivityPlan = {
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

export const activityTurn = (result: ActivityPlan = activityPlan): PrepTurn =>
  prepTurn({ id: 101, kind: "activity", request: "規劃教學活動", result });

/** The plan the server has after a save: `after` replaces that one part. */
export function activityAfterSave(body: Record<string, unknown>): ActivityPlan {
  const next = structuredClone(activityPlan) as unknown as Record<string, unknown>;
  const after = body.after as Record<string, unknown>;
  if (body.part === "goals") {
    const goals = after as unknown as Array<Record<string, string>>;
    next.goals = (activityPlan.goals as unknown as Array<Record<string, unknown>>).map((g, i) => ({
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

/** Worksheet editor tests supply worksheet routes. Open each fixture in its own conversation. */
export function mockWorksheetApi(routes: Parameters<typeof mockApi>[0]) {
  const conversations: Parameters<typeof mockApi>[0] = {};
  for (const [route, value] of Object.entries(routes)) {
    const match = /^GET \/api\/worksheets\/(\d+)$/.exec(route);
    if (!match) continue;
    const id = Number(match[1]);
    const state = (typeof value === "object" && value !== null ? value : {}) as Partial<WorksheetState>;
    const sessionId = 100_000 + id;
    const title = state.title ?? "The Umbrella Stand";
    conversations[`POST /api/worksheets/${id}/prep-session`] = { session_id: sessionId, created: true };
    conversations[`GET /api/prep-sessions/${sessionId}`] = prepSession([], {
      id: sessionId,
      title,
      source_worksheet_id: id,
      source_worksheet: {
        id,
        title,
        version_no: state.version_no ?? 1,
        running: state.running ?? false,
        entry: state.draft_review ? "draft_review" : null,
        draft_review: state.draft_review,
      },
    });
  }
  return mockApi({ ...conversations, ...routes });
}

export const umbrellaWorksheetTurn = () => prepTurn({
  id: 101,
  kind: "worksheet",
  request: "做學習單",
  worksheet: { id: 11, title: "The Umbrella Stand", version_no: 3, running: false },
});

export const umbrellaRevisionSession = () => prepSession([umbrellaWorksheetTurn()], {
  material: { id: 5, title: "The Umbrella Stand" },
  last_kind: "worksheet",
});

export const versionedPrepChatTurn = (status: PrepTurn["status"], result: PrepTurn["result"] = null) =>
  prepTurn({
    id: 202,
    seq: 2,
    request: "改一下",
    status,
    result,
    created_at: "2026-11-25T08:00:00Z",
    finished_at: null,
  });

export const versionedPrepSession = (turns: PrepTurn[]) => prepSession([
  prepTurn({
    ...umbrellaWorksheetTurn(),
    worksheet: { id: 11, title: "學習單一", version_no: 3, running: false },
    created_at: "2026-11-25T08:00:00Z",
    finished_at: "2026-11-25T08:01:00Z",
  }),
  ...turns,
], {
  material: { id: 5, title: "The Umbrella Stand" },
  last_kind: "worksheet",
  updated_at: "2026-11-25T09:00:00Z",
  created_at: "2026-11-25T08:00:00Z",
});

export const VERSIONED_PREP_SESSION_API = "/api/prep-sessions/7";
export const VERSIONED_PREP_WORKSHEET_API = "/api/worksheets/11";
export const VERSIONED_PREP_PROMPT = "Why did she start it?";

const saved = (call: MockCall) => ({
  ...versionedPrepWorksheet("x"),
  ...(call.body as SaveWorksheetRequest),
  version_no: 3,
  saved_at: "2026-11-25T09:30:00Z",
});

export const versionedPrepRoutes = () => ({
  [`GET ${VERSIONED_PREP_WORKSHEET_API}/comments`]: [],
  [`GET ${VERSIONED_PREP_WORKSHEET_API}/proposals`]: [],
  [`GET ${VERSIONED_PREP_WORKSHEET_API}`]: versionedPrepWorksheet(VERSIONED_PREP_PROMPT),
  [`PUT ${VERSIONED_PREP_WORKSHEET_API}`]: saved,
  [`GET ${VERSIONED_PREP_WORKSHEET_API}/sheet`]: (c: MockCall) =>
    versionedPrepSheet((new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
  [`GET ${VERSIONED_PREP_SESSION_API}`]: versionedPrepSession([]),
  [`POST ${VERSIONED_PREP_SESSION_API}/turns`]: versionedPrepSession([]),
});
