import type {
  Hardest,
  PrepRoute,
  PreferenceAnswers,
  PreferenceQuestion,
  PreferenceQuestionId,
  Preferences,
} from "../api/types";

/** Server-side limits (400 otherwise); mirrored in the UI. */
export const CLASS_PROFILE_MAX_CHARS = 2000;
export const HARDEST_OTHER_MAX_CHARS = 100;
/** Earliest P1 start year the server accepts (民國 60 學年度). */
export const MIN_TEACHING_START_YEAR = 60;

const PREP_ROUTES: readonly PrepRoute[] = ["goal", "material", "student", "activity"];

export const PREP_ROUTE_LABELS: Record<PrepRoute, string> = {
  goal: "目標優先",
  material: "教材優先",
  student: "學生優先",
  activity: "活動優先",
};

/** CoRe questions emphasised first by a route (the other questions stay visible and editable). */
export const ROUTE_CORE_HIGHLIGHTS: Record<PrepRoute, readonly string[]> = {
  goal: ["Q1", "Q2", "Q3"],
  material: [],
  student: ["Q5", "Q6"],
  activity: [],
};

const PREFERENCE_KEYS: Record<PreferenceQuestionId, keyof PreferenceAnswers> = {
  P1: "teaching_start_year",
  P2: "start_from",
  P3: "hardest",
  P4: "ai_experience",
  P5: "detail",
  P6: "class_profile",
};

const PREFERENCE_QUESTION_IDS: readonly PreferenceQuestionId[] = ["P1", "P2", "P3", "P4", "P5", "P6"];

/** Used only if GET /api/preferences/questions fails; the server copy is authoritative (versioned in the back office). */
export const FALLBACK_PREFERENCE_QUESTIONS: PreferenceQuestion[] = [
  {
    id: "P1",
    prompt: "您從哪一學年度開始擔任教師？",
    hint: "填民國學年度，例如 105。專任與代理都算，不含實習；國中小也算。",
    options: [],
    multi: false,
  },
  {
    id: "P2",
    prompt: "你通常從哪裡開始備課？",
    options: [
      { value: "material", label: "課文或教材" },
      { value: "goal", label: "學習目標" },
      { value: "student", label: "學生的問題" },
      { value: "activity", label: "活動點子" },
    ],
    multi: false,
  },
  {
    id: "P3",
    prompt: "哪些步驟最花時間或最困難？（可複選）",
    options: [
      { value: "goal", label: "設定學習目標" },
      { value: "material", label: "尋找合適教材" },
      { value: "activity", label: "設計教學活動" },
      { value: "differentiation", label: "設計差異化活動" },
      { value: "timing", label: "安排課堂時間" },
      { value: "worksheet", label: "設計學習單" },
      { value: "assessment", label: "設計評量方式" },
      { value: "ai_communication", label: "跟 AI 溝通" },
      { value: "other", label: "其它" },
    ],
    multi: true,
  },
  {
    id: "P4",
    prompt: "你使用 AI 備課的經驗",
    options: [
      { value: "none", label: "沒用過" },
      { value: "sometimes", label: "偶爾" },
      { value: "often", label: "常用" },
    ],
    multi: false,
  },
  {
    id: "P5",
    prompt: "AI 建議希望多詳細？",
    options: [
      { value: "concise", label: "精簡" },
      { value: "medium", label: "適中" },
      { value: "detailed", label: "詳細" },
    ],
    multi: false,
  },
  { id: "P6", prompt: "我的班級特性（選填）", options: [], multi: false },
];

export const PREFERENCE_SOURCE_LABELS: Record<Preferences["source"], string> = {
  onboarding: "初次使用設定",
  settings: "我的備課偏好",
};

/** Normalises answers from the server: known keys only (the API rejects unknown keys), missing fields → defaults. */
export function answersFrom(prefs: Preferences | null | undefined): PreferenceAnswers {
  const a = prefs?.answers;
  return {
    experience: a?.experience ?? null,
    teaching_start_year: typeof a?.teaching_start_year === "number" ? a.teaching_start_year : null,
    teaching_break_years: typeof a?.teaching_break_years === "number" ? a.teaching_break_years : 0,
    start_from: a?.start_from ?? null,
    hardest: Array.isArray(a?.hardest) ? [...a.hardest] : [],
    hardest_other: a?.hardest_other ?? "",
    ai_experience: a?.ai_experience ?? null,
    detail: a?.detail ?? null,
    class_profile: a?.class_profile ?? "",
  };
}

// ---- P1: teaching start year (#287)

/** The 民國學年度 of `now` in Taiwan (UTC+8); a new academic year starts on 1 August. */
export function academicYear(now: Date = new Date()): number {
  const taipei = new Date(now.getTime() + 8 * 3600 * 1000);
  return taipei.getUTCFullYear() - (taipei.getUTCMonth() + 1 >= 8 ? 1911 : 1912);
}

/** Years of teaching this academic year (the first year counts as 0); null without a start year. */
export function experienceYears(answers: PreferenceAnswers, currentYear: number): number | null {
  if (answers.teaching_start_year === null) return null;
  return Math.max(0, currentYear - answers.teaching_start_year - answers.teaching_break_years);
}

/** What the server would reject in P1 (the same rule), or null when the answer can be saved. */
export function teachingYearsError(answers: PreferenceAnswers, currentYear: number): string | null {
  const start = answers.teaching_start_year;
  const gap = answers.teaching_break_years;
  if (start === null) return null;
  if (!Number.isInteger(start) || start < MIN_TEACHING_START_YEAR || start > currentYear) {
    return `開始任教的學年度要介於 ${MIN_TEACHING_START_YEAR} 到 ${currentYear} 之間。`;
  }
  const most = currentYear - start;
  if (!Number.isInteger(gap) || gap < 0 || gap > most) {
    return `中間離開教職的年數要介於 0 到 ${most} 年之間。`;
  }
  return null;
}

/** P1 still has only the question-set-1 bracket: the teacher is asked to give the start year. */
export function needsStartYear(prefs: Preferences | null | undefined): boolean {
  return typeof prefs?.answers?.teaching_start_year !== "number";
}

/** Keeps only P1–P6 in their canonical order; unknown ids from a newer question set are ignored. */
export function normaliseQuestions(list: PreferenceQuestion[] | null | undefined): PreferenceQuestion[] {
  if (!Array.isArray(list) || list.length === 0) return FALLBACK_PREFERENCE_QUESTIONS;
  const byId = new Map(list.map((q) => [q.id, q]));
  const out = PREFERENCE_QUESTION_IDS.map((id) => byId.get(id)).filter((q): q is PreferenceQuestion => !!q);
  return out.length > 0 ? out : FALLBACK_PREFERENCE_QUESTIONS;
}

export function isTextQuestion(q: PreferenceQuestion): boolean {
  return q.id === "P6" || (q.id !== "P1" && q.options.length === 0);
}

export function answerValue(answers: PreferenceAnswers, id: PreferenceQuestionId): string | string[] {
  const value = answers[PREFERENCE_KEYS[id]];
  if (Array.isArray(value)) return value;
  if (typeof value === "number") return String(value);
  return value ?? "";
}

export function withAnswer(
  answers: PreferenceAnswers,
  id: PreferenceQuestionId,
  value: string | string[],
): PreferenceAnswers {
  const key = PREFERENCE_KEYS[id];
  if (key === "hardest") {
    const hardest = (Array.isArray(value) ? value : [value]).filter(Boolean) as Hardest[];
    return { ...answers, hardest, hardest_other: hardest.includes("other") ? answers.hardest_other : "" };
  }
  if (key === "teaching_start_year") {
    const text = (Array.isArray(value) ? value.join("") : value).trim();
    return { ...answers, teaching_start_year: text === "" ? null : Number(text) };
  }
  if (key === "class_profile") {
    return { ...answers, class_profile: Array.isArray(value) ? value.join("") : value };
  }
  const single = Array.isArray(value) ? (value[0] ?? "") : value;
  return { ...answers, [key]: single === "" ? null : single } as PreferenceAnswers;
}

export function hasHardest(prefs: Preferences | null | undefined, value: Hardest): boolean {
  return Array.isArray(prefs?.answers?.hardest) && prefs.answers.hardest.includes(value);
}

export function preferenceTrigger(value: Hardest): string {
  return `preference:hardest=${value}`;
}

/** The route a unit actually follows: fixed goal-first when route choice is disabled platform-wide. */
export function effectiveRoute(routeChoiceEnabled: boolean, route: PrepRoute | null | undefined): PrepRoute {
  if (!routeChoiceEnabled) return "goal";
  return route && PREP_ROUTES.includes(route) ? route : "goal";
}
