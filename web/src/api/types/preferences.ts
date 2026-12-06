// ---- Phase 1.1：初次使用設定與備課菜單 ----

/** 目標／教材／學生／活動優先 */
export type PrepRoute = "goal" | "material" | "student" | "activity";

/** P3. Question set 2 (#282) split 差異化與時間安排 (timing) and 學習單與評量 (assessment), and added 其它. */
export type Hardest =
  | "goal"
  | "material"
  | "activity"
  | "differentiation"
  | "timing"
  | "worksheet"
  | "assessment"
  | "ai_communication"
  | "other";

/** P1 in question set 1; kept in older versions and carried forward until a start year is given (#287). */
export type LegacyExperience = "0-2" | "3-9" | "10+";

export type PreferenceQuestionId = "P1" | "P2" | "P3" | "P4" | "P5" | "P6";

export interface PreferenceAnswers {
  experience: LegacyExperience | null; // 舊版 P1（分級）；填了起始學年度後由伺服器清掉
  teaching_start_year: number | null; // P1：開始任教的民國學年度
  teaching_break_years: number; // P1：中間離開教職的年數（預設 0）
  start_from: PrepRoute | null; // P2
  hardest: Hardest[]; // P3（可空陣列）
  hardest_other: string; // P3「其它」的文字（只在 hardest 含 other 時保留）
  ai_experience: "none" | "sometimes" | "often" | null; // P4
  detail: "concise" | "medium" | "detailed" | null; // P5
  class_profile: string; // P6（可空字串，不含學生個資）
}

export type PreferenceSource = "onboarding" | "settings";

export interface Preferences {
  version_no: number;
  question_set_version: number;
  answers: PreferenceAnswers;
  skipped: boolean;
  source: PreferenceSource;
  created_at: string;
}

export interface PreferenceOption {
  value: string;
  label: string;
}

export interface PreferenceQuestion {
  id: PreferenceQuestionId;
  prompt: string;
  /** A line under the prompt; empty (or missing from an older server) when there is none. */
  hint?: string;
  options: PreferenceOption[];
  multi: boolean;
}

export interface PreferenceQuestionsResponse {
  question_set_version: number;
  questions: PreferenceQuestion[];
  /** 民國學年度 now (turns on 1 August, Taipei time). */
  current_academic_year?: number;
}

export interface SavePreferencesRequest {
  answers: PreferenceAnswers;
  skipped: boolean;
  source: PreferenceSource;
}
