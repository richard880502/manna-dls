import { LANGUAGE_CATEGORY_LABEL, OBJECTIVE_KINDS, OBJECTIVE_KIND_HINT, OBJECTIVE_KIND_LABEL } from "./objectives";
// 備課對話 (prep sessions): the words the home page and the session page use, and small helpers
// that read a turn's result. The chip labels are the spec's, word for word.
import type {
  ActivityGoal,
  ObjectiveKind,
  ActivityPlan,
  ActivityStep,
  LanguageCategory,
  PlanGoalText,
  PlanPartRef,
  PlanPartValue,
  PlanPrepare,
  PlanReview,
  PrepAskResult,
  PrepChatResult,
  PrepKind,
  PrepResources,
  PrepReviseResult,
  PrepSession,
  PrepTurn,
  SiopCheck,
  SiopCheckItem,
  SiopRating,
} from "../api/types";
import { BLOOM_LABEL, BLOOM_ORDER } from "./bloom";

/** How often a session with a running turn is asked for again. Tests shorten it. */
/** Saves what is pending and answers why it could not (null: all saved). Registered by the pane. */
export type SheetFlush = () => Promise<string | null>;

export const prepConfig = { pollMs: 2000 };

/** The action chips (home page) and next-step chips (session page). */
export const ACTION_LABEL: Record<"worksheet" | "activity" | "assessment" | "resources", string> = {
  worksheet: "做學習單",
  activity: "規劃教學活動",
  assessment: "設計評量",
  resources: "找教學資源",
};

/** What a session's last step was, as the list says it. */
export const KIND_LABEL: Record<PrepKind, string> = {
  ...ACTION_LABEL,
  ask: "問 Manna",
  revise: "修改學習單",
  chat: "和 Manna 對話",
  comprehension: "閱讀理解題",
  tiered: "差異化學習單",
  vocabulary: "單字學習單",
  pattern: "句型學習單",
  kit: "教學套件",
};

/** How a worksheet of a conversation is named: 「第 2 則・差異化學習單」 (no kind for a plain worksheet). */
export const sheetLabel = (seq: number, kind: PrepKind) => `第 ${seq} 則${kind === "worksheet" ? "" : `・${KIND_LABEL[kind]}`}`;

/** The worksheet the conversation was opened for (用對話修改). */
export const SOURCE_SHEET_LABEL = "原本的學習單";

/**
 * 「接下來可以」: plans a 課堂活動 around the worksheet beside the conversation (#351). The server
 * takes it as a label, not as the teacher's request.
 */
export const ACTIVITY_FROM_WORKSHEET = "依這份學習單做課堂活動";

/** Labels for the results of past prep turns. */
export const NEXT_LABEL: Record<"comprehension" | "tiered" | "vocabulary" | "pattern" | "activity" | "kit" | "worksheet" | "assessment" | "resources", string> = {
  comprehension: "閱讀理解題",
  tiered: "差異化學習單",
  vocabulary: "單字學習單",
  pattern: "句型學習單",
  activity: "課堂活動",
  kit: "教學套件",
  worksheet: "學習單",
  assessment: "設計評量",
  resources: "找教學資源",
};

export const REVISE_PLACEHOLDER = "針對上面產出的內容，你有什麼想修改的嗎？";
export const WORKING_LINE = "Manna 正在處理…";
/** A worksheet turn whose template (the teacher's own worksheet) is still being read. */
export const READING_SAMPLE_LINE = "Manna 正在讀你的學習單設計…（約 20 秒）";
export const AI_DISCLAIMER = "AI 產生的內容可能有錯，請核對重要資訊。";
export const DELETE_CONFIRM = "刪除這份備課？裡面的學習單也會一起刪除。";
/** Said on window after a prep session is deleted: the sidebar's 最近 reads its list again. */
export const PREP_SESSIONS_CHANGED = "manna:prep-sessions-changed";
export const OPTION_NAMES = ["選項一", "選項二", "選項三"];

export const sessionTitle = (s: { title: string }) => s.title.trim() || "未命名的備課";

/** Turns that make a worksheet (a 教學套件 makes one beside its activity plan). */
export const isWorksheetKind = (kind: PrepKind) =>
  kind === "worksheet" || kind === "assessment" || kind === "comprehension" || kind === "tiered" || kind === "vocabulary" || kind === "pattern" || kind === "kit";

/** The session has a worksheet the bottom bar's words would revise (one it made, or the one it was opened for). */
export const hasWorksheet = (session: PrepSession) =>
  !!session.source_worksheet || session.turns.some((t) => isWorksheetKind(t.kind) && t.worksheet !== null);

/** 初稿檢核's example question in a conversation opened for a converted worksheet (filled in, not sent). */
export const DRAFT_CHECK_QUESTION = "照 SIOP 1-2 的缺項，建議我改哪一區、怎麼改？";

/** The id of the stand-in turn for the worksheet a conversation was opened for (real turns are ≥ 1). */
export const SOURCE_TURN_ID = 0;

/**
 * Where a worksheet's old address (`/worksheets/:id`, #345) sends the conversation page, in the
 * navigation state: the worksheet to show beside the chat (a conversation may have several) and,
 * from 初稿檢核, the block to go to.
 */
export interface SheetToShow {
  worksheetId: number;
  draftBlock?: string;
}

/** The navigation state as a `SheetToShow`, or null when it is not one. */
export function sheetToShow(state: unknown): SheetToShow | null {
  if (typeof state !== "object" || state === null) return null;
  const { worksheetId, draftBlock } = state as { worksheetId?: unknown; draftBlock?: unknown };
  if (typeof worksheetId !== "number") return null;
  return typeof draftBlock === "string" ? { worksheetId, draftBlock } : { worksheetId };
}

/**
 * The worksheet the conversation was opened for (用對話修改), as a done worksheet turn before the
 * real ones, so the pane, the picker and the bar treat it as the conversation's first worksheet.
 */
export function sourceTurn(session: PrepSession): PrepTurn | null {
  const w = session.source_worksheet;
  if (!w) return null;
  return {
    id: SOURCE_TURN_ID,
    seq: 0,
    kind: "worksheet",
    request: "",
    status: "done",
    error: null,
    worksheet: { id: w.id, title: w.title, version_no: w.version_no, running: w.running },
    template: null,
    result: null,
    images: [],
    interaction_id: null,
    created_at: session.created_at,
    finished_at: session.created_at,
    compared: false,
    rateable: false,
    progress: null,
  };
}

// A turn's result, read by its kind (the server sends one of four shapes).
export function activityOf(turn: PrepTurn): ActivityPlan | null {
  const r = turn.result as Partial<ActivityPlan> | null;
  return (turn.kind === "activity" || turn.kind === "kit") && r && Array.isArray(r.steps) ? (r as ActivityPlan) : null;
}

export function resourcesOf(turn: PrepTurn): PrepResources | null {
  const r = turn.result as Partial<PrepResources> | null;
  return turn.kind === "resources" && r && Array.isArray(r.curriculum) ? (r as PrepResources) : null;
}

export function answerOf(turn: PrepTurn): PrepAskResult | null {
  const r = turn.result as Partial<PrepAskResult> | null;
  return turn.kind === "ask" && r && typeof r.answer === "string" ? (r as PrepAskResult) : null;
}

export function chatResult(turn: PrepTurn): PrepChatResult | null {
  const r = turn.result as Partial<PrepChatResult> | null;
  return turn.kind === "chat" && r && typeof r.answer === "string" ? (r as PrepChatResult) : null;
}

/** An answer's paragraphs: split on blank lines, empty ones dropped. */
export function paragraphsOf(text: string): string[] {
  return text
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean);
}

export const CHAT_PLACEHOLDER = "問問題，或說要怎麼改學習單（例如：把 C 區第 2 題改成比較表）";

export function replyOf(turn: PrepTurn): PrepReviseResult | null {
  const r = turn.result as Partial<PrepReviseResult> | null;
  return turn.kind === "revise" && r && typeof r.reply === "string" ? (r as PrepReviseResult) : null;
}

/** 「B、C 區」 from block ids, with the letters the sheet printed (Exit ticket has none). */
export function changedBlocksLine(ids: string[], labels: Record<string, string> | undefined): string {
  const names = ids.map((id) => {
    const label = labels?.[id];
    if (label === undefined) return null;
    return label === "" ? "Exit ticket" : label;
  });
  if (names.some((n) => n === null) || names.length === 0) return `${ids.length} 個區塊`;
  return `${names.join("、")} 區`;
}

// ---------------------------------------------------------------- 課堂活動（SIOP）

/** The words of a 課堂活動 (prep_activity version 4: SIOP A1, A2, A3, A6). */
export const PLAN_WORDS = {
  designReason: "設計理由",
  prepare: "課前準備",
  keyVocabulary: "關鍵字彙",
  materials: "教材與教具",
  questions: "高層次問題",
  background: "背景連結",
  grouping: "分組",
  roles: "分工",
  monitoring: "教師巡視",
  skills: "語言技能",
  scaffolding: "鷹架",
  reviewAssessment: "複習與評量",
  review: "複習",
  assessment: "評量",
  fromTeacher: "教師提供",
  /** 「支持內容目標 1」 */
  supports: (n: number) => `支持內容目標 ${n}`,
  ask: "問 Manna",
  askLabel: "想問 Manna 什麼，或請它怎麼改這一部分？",
  askSend: "送出",
  askWorking: "Manna 正在看這一部分…",
  proposal: "Manna 建議改成：",
  adopt: "採用",
  adoptEdit: "改一改再存",
  decline: "不要",
  close: "知道了",
} as const;

/** 「問 Manna」的一則訊息上限：與伺服器的 request 上限相同 */
export const ASK_MAX_CHARS = 1000;

/** 與 api/src/prep/plan/model.rs 的上限相同：伺服器超過就回 400，所以編輯欄位用同樣的上限 */
export const PLAN_LIMITS = {
  /** 老師自己寫的目標（from_teacher）最多 300 字，與伺服器的 TEACHER_GOAL_CHARS 相同。 */
  teacherGoal: 300,
  goalZh: 150,
  goalEn: 200,
  relation: 200,
  keyWordsMax: 8,
  keyWord: 40,
  keyWordZh: 80,
  materialsMax: 5,
  material: 60,
  questionsMax: 4,
  question: 200,
  background: 200,
  review: 200,
  pairRoles: 2,
  rolesMax: 6,
  role: 20,
  roleTask: 100,
  monitoring: 150,
  scaffolding: 150,
  stepTitle: 60,
  idea: 300,
  optionScriptLines: 4,
  stepScriptLines: 6,
  scriptLine: 200,
  stuckTip: 200,
  stepBloomMax: 3,
  minutesMin: 1,
  minutesMax: 50,
} as const;

/** Whether a plan has any of what version 4 adds before the steps. */
export function hasPrepare(plan: ActivityPlan): boolean {
  return (
    (plan.key_vocabulary?.length ?? 0) > 0 ||
    (plan.materials?.length ?? 0) > 0 ||
    (plan.higher_order_questions?.length ?? 0) > 0 ||
    (plan.background ?? "").trim() !== ""
  );
}

/** 課前準備 as plain text, for 複製: 關鍵字彙, 教材與教具, 高層次問題, 背景連結. */
export function prepareText(plan: ActivityPlan): string {
  const lines: string[] = [];
  const words = plan.key_vocabulary ?? [];
  if (words.length > 0) {
    lines.push(`【${PLAN_WORDS.keyVocabulary}】`, ...words.map((w) => `${w.word}：${w.zh}`));
  }
  const materials = plan.materials ?? [];
  if (materials.length > 0) lines.push(`【${PLAN_WORDS.materials}】`, materials.join("、"));
  const questions = plan.higher_order_questions ?? [];
  if (questions.length > 0) {
    lines.push(`【${PLAN_WORDS.questions}】`, ...questions.map((q, i) => `${i + 1}. ${q.question}（${BLOOM_LABEL[q.bloom]}）`));
  }
  if ((plan.background ?? "").trim()) lines.push(`【${PLAN_WORDS.background}】`, plan.background!.trim());
  return lines.join("\n");
}

/** 複習與評量 as plain text, for 複製. */
export function reviewText(plan: ActivityPlan): string {
  return [
    (plan.review ?? "").trim() ? `${PLAN_WORDS.review}：${plan.review!.trim()}` : "",
    (plan.assessment ?? "").trim() ? `${PLAN_WORDS.assessment}：${plan.assessment!.trim()}` : "",
  ]
    .filter(Boolean)
    .join("\n");
}

/** One plan step as plain text, for 複製. */
export function planStepText(step: ActivityStep): string {
  const bloom = BLOOM_ORDER.filter((l) => step.bloom?.includes(l)).map((l) => BLOOM_LABEL[l]);
  const lines = [`【${step.phase}】${step.title}（${step.minutes} 分鐘）`];
  const tags = [
    step.grouping ? `${PLAN_WORDS.grouping}：${step.grouping}` : "",
    step.skills && step.skills.length > 0 ? `${PLAN_WORDS.skills}：${step.skills.join("、")}` : "",
  ].filter(Boolean);
  if (tags.length > 0) lines.push(tags.join("｜"));
  lines.push(step.idea);
  if (bloom.length > 0) lines.push(`Bloom：${bloom.join("、")}`);
  if (step.roles && step.roles.length > 0) {
    lines.push(`${PLAN_WORDS.roles}：${step.roles.map((r) => `${r.role}：${r.task}`).join("；")}`);
  }
  if (step.monitoring?.trim()) lines.push(`${PLAN_WORDS.monitoring}：${step.monitoring.trim()}`);
  if (step.scaffolding?.trim()) lines.push(`${PLAN_WORDS.scaffolding}：${step.scaffolding.trim()}`);
  step.options.forEach((o, i) => {
    lines.push(`${OPTION_NAMES[i] ?? `選項 ${i + 1}`}：${o.title}（${o.minutes} 分鐘）`, o.idea, ...o.script);
  });
  if (step.script.length > 0) lines.push("建議腳本：", ...step.script);
  if (step.stuck_tip.trim()) lines.push(`卡住了怎麼辦：${step.stuck_tip}`);
  return lines.filter((l) => l.trim() !== "").join("\n");
}

/** 學習目標的兩組（SIOP），依顯示順序；說明沿用課例 SOP 第 3 步的字眼。 */
export const GOAL_GROUPS = OBJECTIVE_KINDS.map((kind) => ({
  kind, label: OBJECTIVE_KIND_LABEL[kind], hint: OBJECTIVE_KIND_HINT[kind],
}));

/**
 * A goal as shown: the Chinese line, the English line ("" for a plan made before), its codes; a
 * 語言目標 of version 4 also its kind, the 內容目標 it serves (from 1) and how; a goal the teacher
 * gave is marked.
 */
export interface ShownGoal {
  zh: string;
  en: string;
  curriculum_codes: string[];
  category: LanguageCategory | null;
  supports: number | null;
  relation: string;
  fromTeacher: boolean;
}

/** One group of goals as shown; `kind`, `label` and `hint` are null for the goals of a plan made before the groups. */
export interface GoalGroup {
  kind: ObjectiveKind | null;
  label: string | null;
  hint: string | null;
  goals: ShownGoal[];
}

const shownGoal = (g: ActivityGoal): ShownGoal => {
  const v4 = "zh" in g ? g : null;
  return {
    zh: v4 && typeof v4.zh === "string" ? v4.zh : "text" in g && typeof g.text === "string" ? g.text : "",
    en: v4 && typeof v4.en === "string" ? v4.en : "",
    curriculum_codes: Array.isArray(g.curriculum_codes) ? g.curriculum_codes : [],
    category: v4?.category && v4.category in LANGUAGE_CATEGORY_LABEL ? v4.category : null,
    supports: typeof v4?.supports === "number" ? v4.supports : null,
    relation: typeof v4?.relation === "string" ? v4.relation : "",
    fromTeacher: v4?.from_teacher === true,
  };
};

/**
 * A plan's goals in the groups they are shown in: first the goals without a group (a plan made
 * before 內容目標／語言目標, one Chinese line each, shown as one list as before), then 內容目標 and
 * 語言目標. Empty groups are left out.
 */
export function goalGroups(plan: ActivityPlan): GoalGroup[] {
  const known = (g: ActivityGoal) => GOAL_GROUPS.some((group) => group.kind === g.kind);
  const groups: GoalGroup[] = [
    { kind: null, label: null, hint: null, goals: plan.goals.filter((g) => !known(g)).map(shownGoal) },
    ...GOAL_GROUPS.map((group) => ({
      ...group,
      goals: plan.goals.filter((g) => g.kind === group.kind).map(shownGoal),
    })),
  ];
  return groups.filter((group) => group.goals.length > 0);
}

/**
 * The goals as plain text, for 複製: each group under its label, every goal in Chinese with its
 * English under it; a 語言目標 led by its kind, with how it serves its 內容目標 under it.
 */
export function goalsText(plan: ActivityPlan): string {
  return goalGroups(plan)
    .flatMap((group) => {
      const lines = group.label ? [`【${group.label}】`] : [];
      group.goals.forEach((g, i) => {
        const codes = g.curriculum_codes.length ? `（${g.curriculum_codes.join("、")}）` : "";
        const category = g.category ? `〔${LANGUAGE_CATEGORY_LABEL[g.category]}〕` : "";
        const teacher = g.fromTeacher ? `（${PLAN_WORDS.fromTeacher}）` : "";
        lines.push(`${i + 1}. ${category}${g.zh.trim() || g.en}${teacher}${codes}`);
        if (g.en.trim() && g.zh.trim()) lines.push(`   ${g.en}`);
        if (g.relation.trim()) lines.push(`   ${g.relation}`);
      });
      return lines;
    })
    .join("\n");
}

/** 伺服器讀到的那一部分的樣子：每一欄都有值（舊規劃缺的欄位補成 ""、[]）。 */
export function planPartValue(plan: ActivityPlan, ref: PlanPartRef): PlanPartValue {
  if (ref.part === "goals") {
    return plan.goals.map((g) => {
      const shown = shownGoal(g);
      return { zh: shown.zh, en: shown.en, relation: shown.relation };
    });
  }
  if (ref.part === "prepare") {
    return {
      key_vocabulary: (plan.key_vocabulary ?? []).map((w) => ({ ...w })),
      materials: [...(plan.materials ?? [])],
      higher_order_questions: (plan.higher_order_questions ?? []).map((q) => ({ ...q })),
      background: plan.background ?? "",
    };
  }
  if (ref.part === "review") {
    return { review: plan.review ?? "", assessment: plan.assessment ?? "" };
  }
  const step = plan.steps[ref.index];
  if (!step) throw new RangeError(`課堂活動沒有第 ${ref.index + 1} 步`);
  return {
    ...step,
    options: step.options.map((o) => ({ ...o, script: [...o.script] })),
    script: [...step.script],
    bloom: [...(step.bloom ?? [])],
    grouping: step.grouping ?? "",
    roles: (step.roles ?? []).map((r) => ({ ...r })),
    monitoring: step.monitoring ?? "",
    skills: [...(step.skills ?? [])],
    scaffolding: step.scaffolding ?? "",
  };
}

/** 這一部分換成 `value` 後的課堂活動，其他部分不動：給「問 Manna」用卡片自己的文字顯示建議。 */
export function withPart(plan: ActivityPlan, ref: PlanPartRef, value: PlanPartValue): ActivityPlan {
  if (ref.part === "goals") {
    const texts = value as PlanGoalText[];
    return {
      ...plan,
      goals: plan.goals.map((g, i) => {
        const t = texts[i];
        return t ? { ...g, zh: t.zh, en: t.en, relation: t.relation } : g;
      }) as ActivityGoal[],
    };
  }
  if (ref.part === "prepare") {
    const p = value as PlanPrepare;
    return {
      ...plan,
      key_vocabulary: p.key_vocabulary.map((w) => ({ ...w })),
      materials: [...p.materials],
      higher_order_questions: p.higher_order_questions.map((q) => ({ ...q })),
      background: p.background,
    };
  }
  if (ref.part === "review") {
    const r = value as PlanReview;
    return { ...plan, review: r.review, assessment: r.assessment };
  }
  const step = value as ActivityStep;
  return { ...plan, steps: plan.steps.map((s, i) => (i === ref.index ? step : s)) };
}

/** 這一部分的文字，和卡片上「複製」寫它的一樣：給「問 Manna」顯示建議用。 */
export function planPartText(plan: ActivityPlan, ref: PlanPartRef): string {
  if (ref.part === "goals") return goalsText(plan);
  if (ref.part === "prepare") return prepareText(plan);
  if (ref.part === "review") return reviewText(plan);
  const step = plan.steps[ref.index];
  if (!step) throw new RangeError(`課堂活動沒有第 ${ref.index + 1} 步`);
  return planStepText(step);
}

/** 編輯區的標題：學習目標／課前準備／複習與評量，或第幾步。 */
export function planPartLabel(plan: ActivityPlan, ref: PlanPartRef): string {
  if (ref.part === "goals") return PLAN_TEXT_HEADINGS.goals;
  if (ref.part === "prepare") return PLAN_WORDS.prepare;
  if (ref.part === "review") return PLAN_WORDS.reviewAssessment;
  const step = plan.steps[ref.index];
  if (!step) return `第 ${ref.index + 1} 步`;
  return `第 ${ref.index + 1} 步「${step.title.trim()}」`;
}

/** The headings of 複製全部, the parts of the plan's DOCX (教學流程). */
export const PLAN_TEXT_HEADINGS = {
  goals: "學習目標",
  steps: "教學流程",
  curriculum: "對應的課綱條目",
} as const;

/**
 * The whole plan as plain text, for 複製全部: the title and how long it takes, then 學習目標,
 * 課前準備, every step, 複習與評量 and the curriculum it cites, in the order of its DOCX. Each part
 * is written as its own 複製 writes it, under its heading, with a blank line between parts (and
 * between steps). Parts the plan does not have are left out.
 */
export function planText(plan: ActivityPlan): string {
  const minutes = plan.steps.reduce((sum, s) => sum + s.minutes, 0);
  const part = (heading: string, body: string) => (body.trim() ? `${heading}\n${body}` : "");
  return [
    [
      plan.title.trim(),
      `${plan.steps.length} 個步驟，共約 ${minutes} 分鐘`,
      plan.design_reason ? `${PLAN_WORDS.designReason}：${plan.design_reason}` : "",
    ]
      .filter(Boolean)
      .join("\n"),
    part(PLAN_TEXT_HEADINGS.goals, goalsText(plan)),
    part(PLAN_WORDS.prepare, prepareText(plan)),
    part(PLAN_TEXT_HEADINGS.steps, plan.steps.map(planStepText).join("\n\n")),
    part(PLAN_WORDS.reviewAssessment, reviewText(plan)),
    part(PLAN_TEXT_HEADINGS.curriculum, plan.curriculum.map((c) => `${c.code}：${c.text}`).join("\n")),
  ]
    .filter(Boolean)
    .join("\n\n");
}

// ---------------------------------------------------------------- SIOP 自我檢核

/** The words of the SIOP self-check panel (docs/SIOP_DESIGN_RULES.md section 八). */
export const SIOP_WORDS = {
  title: "SIOP 自我檢核",
  /** Said once at the top of the panel: advice, the teacher decides. */
  advice: "Manna 依 SIOP 觀察量表，逐項看這份產出上看得到的地方。這是給你的建議，不是評分；要不要調整，由你判斷。",
  running: "Manna 正在做 SIOP 自我檢核…",
  none: "這份產出還沒有做 SIOP 自我檢核。",
  start: "開始檢核",
  failed: "這次的 SIOP 自我檢核沒有完成，產出不受影響。",
  retry: "再試一次",
  /** 「學習單之後改過了（第 5 版）」 */
  stale: (version: number) => `這是第 ${version} 版的檢核；學習單之後改過了。`,
  recheck: "重新檢核",
  planEdited: "課堂活動在這次檢核之後改過，重新檢核才會依現在的內容。",
  partial: "只能部分判斷",
  classroom: "需課堂觀察",
  classroomLine: "這幾項要在課堂上看，AI 不評：",
  notJudged: "這次沒有判斷",
} as const;

export const RATING_LABEL: Record<SiopRating, string> = {
  met: "符合",
  partial: "部分符合",
  not_seen: "未見",
};

/** Whether a turn's check was made from an earlier version of its worksheet. */
export function checkIsStale(check: SiopCheck, worksheetVersion: number | null | undefined): boolean {
  return (
    check.worksheet_version_no !== null &&
    typeof worksheetVersion === "number" &&
    worksheetVersion > check.worksheet_version_no
  );
}

/** 檢核讀的是開始檢核時的課堂活動，之後老師改過就要提醒重新檢核。 */
export function planEditedSince(check: SiopCheck, editedAt: string | null | undefined): boolean {
  if (!editedAt) return false;
  const edited = Date.parse(editedAt);
  const created = Date.parse(check.created_at);
  return !Number.isNaN(edited) && !Number.isNaN(created) && edited > created;
}

/** The judged items (from the page, or only their visible part) and the classroom ones, in order. */
export function checkGroups(check: SiopCheck): { judged: SiopCheckItem[]; classroom: SiopCheckItem[] } {
  return {
    judged: check.items.filter((i) => i.scope !== "classroom"),
    classroom: check.items.filter((i) => i.scope === "classroom"),
  };
}
