import type { SchoolTrack } from "./auth";
import type { PrepRoute } from "./preferences";

export type QuestionId = "Q1" | "Q2" | "Q3" | "Q4" | "Q5" | "Q6" | "Q7" | "Q8";

export type ResponseStatus = "filled" | "blank" | "no_idea";

export type ContentSource = "self" | "self_after_ai" | "modified_ai_example" | "adopted_ai_example";

export type IcapLevel = "passive" | "active" | "constructive" | "interactive";

export const QUESTION_IDS: readonly QuestionId[] = ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "Q8"];

/** 單元類型：CoRe 範例庫依類型挑同一種單元類型的範例（#286）。 */
export type UnitType = "language_form" | "text_literacy" | "oral";

export interface Unit {
  id: number;
  title: string;
  created_at: string;
  core_status: "none" | "draft" | "completed";
  lesson_count: number;
  prep_route: PrepRoute;
  class_profile: string;
  /** 單元類型：用來挑同一種單元類型的 CoRe 範例；老師還沒選時是 null。 */
  unit_type: UnitType | null;
  /** Where the class profile came from when the unit was created; null for older units. */
  class_profile_source: ClassProfileSource | null;
  /** 單元想法: how many of the eight questions the first learning focus has an answer for (0–8). */
  core_filled: number;
  /** The latest work on the unit (its creation, 單元想法, lessons, plans, worksheets, classes). */
  last_activity_at: string;
  /** 取用這個單元、未封存的班級（依教師的班級順序）。 */
  classes: UnitClassRef[];
}

/** 取用某個單元的班級；note＝這個取用的「這班的備註」。 */
export interface UnitClassRef {
  id: number;
  name: string;
  course_label: string;
  class_profile: string;
  note: string;
}

// ---- Phase 1.4：班級與備課庫 ----

export type ClassProfileOrigin = "teacher" | "preference" | "migration" | "none";

export type ClassNextAction =
  | { kind: "resume_run"; run_id: number; lesson_id: number; lesson_title: string; unit_id: number; unit_title: string }
  | { kind: "start_lesson"; lesson_id: number; lesson_title: string; unit_id: number; unit_title: string }
  | { kind: "plan_unit"; unit_id: number; unit_title: string }
  | { kind: "add_unit" };

export interface SchoolClass {
  id: number;
  name: string;
  grade: string;
  school_track: SchoolTrack;
  course_label: string;
  class_profile: string;
  class_profile_source: ClassProfileOrigin;
  school_year: string;
  term: string;
  position: number;
  created_at: string;
  /** null＝使用中 */
  archived_at: string | null;
  unit_count: number;
  /** null＝取用的單元都上完了 */
  next_action: ClassNextAction | null;
}

export interface ClassUnit {
  unit: Unit;
  position: number;
  note: string;
  assigned_at: string;
  lessons_total: number;
  /** 在這個班級至少上過一次的課例數 */
  lessons_taught: number;
  last_run_at: string | null;
  next_lesson: { id: number; title: string } | null;
}

export interface ClassDetail extends SchoolClass {
  units: ClassUnit[];
}

export interface CreateClassRequest {
  name: string;
  grade?: string;
  school_track?: SchoolTrack;
  course_label?: string;
  class_profile?: string;
  school_year?: string;
  term?: string;
}

export type UpdateClassRequest = Partial<CreateClassRequest>;

/** effective_class_profile 取自哪裡 */
export type ClassProfileSourceUsed = "class" | "unit" | "none";

/** teacher = sent on create; previous_unit / preference = carried-over default; none = empty. */
export type ClassProfileSource = "teacher" | "previous_unit" | "preference" | "none";

export interface CoreResponse {
  answer: string;
  status: ResponseStatus;
  content_source: ContentSource;
  updated_at: string | null;
}

export interface CoreFocus {
  id: number;
  position: number;
  big_idea: string;
  responses: Record<QuestionId, CoreResponse>;
}

export interface CoreVersion {
  id: number;
  unit_id: number;
  phase: "pre" | "post";
  version_no: number;
  completed_at: string | null;
  saw_ai_assist: boolean;
  focuses: CoreFocus[];
}

export interface CoreQuestion {
  id: QuestionId;
  prompt: string;
  help: string;
}

export interface LessonStep {
  position: number;
  activity_type: string;
  icap_level: IcapLevel | null;
  content: string;
  duration_min: number | null;
  support_note: string;
  extension_note: string;
}

export interface LessonVersion {
  id: number;
  version_no: number;
  objective: string;
  steps: LessonStep[];
  created_at: string;
}

export interface Lesson {
  id: number;
  unit_id: number;
  title: string;
  lesson_date: string | null;
  class_description: string;
  created_at: string;
  /** 我的範例（自己的舊教案或學習單文字），只存在該課例 */
  my_example: string;
}

/** 單元頁的一節課例：連結到它的學習單，和它是否在逐步設計裡。 */
export interface UnitLesson extends Lesson {
  /** 連結到這節課例、還在的自己的學習單。 */
  worksheets?: { id: number; title: string }[];
  /** 在逐步設計裡（從首頁的逐步設計開始，或已有逐步設計的內容）。不在、又有學習單的，打開的是學習單。 */
  planned?: boolean;
}

export interface LessonDetail extends Lesson {
  latest_version: LessonVersion | null;
  versions_count: number;
  core_focus_ids: number[];
  siop_feature_ids: number[];
  previous_next_change: string | null;
  /** 課例 class_description 非空時用它，否則（帶 class_id 時）班級的班級特性，否則單元 class_profile */
  effective_class_profile: string;
  /** effective_class_profile 取自哪裡 */
  class_profile_source?: ClassProfileSourceUsed;
}

export interface CreateUnitRequest {
  title: string;
  prep_route?: PrepRoute;
  class_profile?: string;
  /** 建在備課庫，同時由這個班級取用 */
  class_id?: number;
}

export interface UpdateUnitRequest {
  title?: string;
  prep_route?: PrepRoute;
  class_profile?: string;
  unit_type?: UnitType;
}

export interface UpdateLessonRequest {
  title?: string;
  /** null clears the date */
  lesson_date?: string | null;
  class_description?: string;
  my_example?: string;
}

/** GET /api/units/:id/delete-preview: what deleting the unit takes with it (its classes are on Unit). */
export interface UnitDeletePreview {
  lessons: number;
  /** The teacher's worksheets linked to those lessons. */
  worksheets: number;
  /** 課堂紀錄 of those lessons (they stop showing). */
  runs: number;
}

/** GET /api/lessons/:id/delete-preview */
export interface LessonDeletePreview {
  worksheets: number;
  runs: number;
}

/** DELETE /api/units/:id (soft delete: the research record stays) */
export interface UnitDeleted {
  ok: true;
  lessons_deleted: number;
  worksheets_deleted: number;
}

/** DELETE /api/lessons/:id */
export interface LessonDeleted {
  ok: true;
  worksheets_deleted: number;
}

export interface CoreDraftResponse {
  answer: string;
  status: ResponseStatus;
  content_source: ContentSource;
}

export interface CoreDraftFocus {
  id?: number;
  position: number;
  big_idea: string;
  responses: Partial<Record<QuestionId, CoreDraftResponse>>;
}

export interface CoreDraftRequest {
  focuses: CoreDraftFocus[];
}

export type AssistLevel = 1 | 2 | 3;

export interface CoreAssistRequest {
  unit_id: number;
  focus_id: number;
  question_id: QuestionId;
  level: AssistLevel;
  class_id?: number;
}

/** 研究團隊為其他單元寫的 CoRe 範例；「需要協助」第 2 層顯示給老師（#286）。 */
export interface CoreExample {
  id: number;
  code: string;
  version: number;
  source_unit: string;
  textbook: string;
  unit_type: UnitType;
  big_idea: string;
  question_id: QuestionId;
  question_prompt: string;
  body: string;
  version_label: string;
  /** YYYY-MM-DD；null＝沒有修改日期 */
  revised_on: string | null;
  created_at: string;
}

/** 新增或修改範例時送出的內容（id、version、created_at 由伺服器決定）。 */
export type CoreExampleInput = Omit<CoreExample, "id" | "version" | "created_at">;

/** POST /api/admin/core-examples/import 的結果；dry_run＝只檢查、不寫入。 */
export interface CoreExampleImportResult {
  dry_run: boolean;
  rows: number;
  inserted: number;
  updated: number;
  unchanged: number;
  sha256: string;
}

/** GET /api/units/:id/core/example：這個單元可用的範例與它的單元類型。 */
export interface CoreExampleForUnit {
  example: CoreExample | null;
  unit_type: UnitType | null;
}

/** 「Manna 有個問題想問你」 offered under a written CoRe cell (#286). */
export interface CoreFollowUp {
  id: number;
  unit_id: number;
  focus_id: number;
  question_id: QuestionId;
  offered_at: string;
  opened_at: string | null;
  question: string | null;
  answer: string | null;
  answered_at: string | null;
  dismissed_at: string | null;
}

export interface CreateLessonRequest {
  title: string;
  lesson_date?: string;
  class_description?: string;
  my_example?: string;
  /** 哪一頁開始這個課例（只記研究紀錄；首頁的「逐步設計」卡片傳 "home"） */
  entry?: "home";
}

/** 我的備課裡的一堂逐步設計課例（GET /stepwise-lessons） */
export interface StepwiseLesson {
  id: number;
  title: string;
  unit_id: number;
  unit_title: string;
  updated_at: string;
  /** 七步裡已有內容的步數（0 到 7） */
  steps_done: number;
  /** 第一個還空著的步驟（1 到 7）；null＝七步都有內容 */
  next_step: number | null;
}

export type DecisionKind = "adopt" | "revise" | "reject" | "answer" | "skip";

export type DecisionReason =
  | "source_problem"
  | "curriculum_mismatch"
  | "not_feasible"
  | "unclear"
  | "better_idea"
  | "other";

export type Thumbs = "up" | "down";

export interface DecisionRequest {
  item_index?: number;
  decision: DecisionKind;
  revised_content?: string;
  reason?: DecisionReason;
  reason_note?: string;
  thumbs?: Thumbs;
}

export type ScaffoldCode =
  | "SC-CORE-HELP"
  | "SC-CORE"
  | "SC-RAG"
  | "SC-SIOP"
  | "SC-CASES"
  | "SC-MATERIAL"
  | "SC-PREF"
  | "SC-CONTEXT"
  | "SC-RECORD"
  | "SC-SOP-ANALYSIS"
  | "SC-SOP-OBJECTIVES"
  | "SC-SOP-GOALS"
  | "SC-SOP-TASKS"
  | "SC-SOP-WARMUP"
  | "SC-SOP-EXIT"
  | "SC-SOP-ENGLISH"
  | "SC-SOP-TEXT-ENGLISH";

export type ScaffoldAction = "show" | "expand" | "use" | "skip";

export interface ScaffoldEventRequest {
  scaffold_code: ScaffoldCode;
  action: ScaffoldAction;
  trigger?: string;
  dwell_ms?: number;
}
