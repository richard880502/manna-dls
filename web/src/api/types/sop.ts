import type { AiResult } from "./ai";
import type { MaterialKind, MaterialOrigin, MaterialTextStatus, MaterialExam } from "./materials";
import type { Bloom, WorksheetSettings, WsLevel } from "./worksheet";
import type { QueueInfo } from "./worksheetRequests";

// ---------------------------------------------------------------- 課例 SOP（docs/API.md Phase 2.1）

export type SopOrigin = "teacher" | "ai_adopted" | "ai_edited";

/** 發現／整理／分析／比較／創造資訊 */
export type InfoFunction = "discover" | "organize" | "analyze" | "compare" | "create";

/** 形成性評量／學生反思／蒐集問題 */
export type ExitKind = "formative" | "reflection" | "questions";

/** 學習目標的兩組（SIOP）：content＝內容目標、language＝語言目標 */
export type ObjectiveKind = "content" | "language";

/** 語言目標的四類（SIOP）；Manna 以學習策略優先，所以 strategy 排第一 */
export type LanguageCategory = "strategy" | "function" | "structure" | "vocabulary";

export interface SopParagraph {
  /** 同一段文字在教材改版後沿用原 id */
  id: string;
  no: number;
  text: string;
  /** PDF 才有：這一段從第幾頁開始 */
  page?: number;
  /** 試卷才有：題組的鍵（如 "6-10"，第 6 至 10 題）；連續、鍵相同的段落是同一個題組 */
  group?: string;
  /** 試卷才有：封面文字（作答注意事項、考試時間、計分方式、著作權說明）；沒有這個欄位就是 false */
  front?: boolean;
}

/** 課例第 1 步的教材：教材庫裡的一份教材（Phase 2.2）。`version_no` 是教材的修訂次數 */
export interface SopMaterial {
  id: number;
  version_no: number;
  title: string;
  source_note: string;
  text: string;
  paragraphs: SopParagraph[];
  word_count: number;
  created_at: string;
  /** Only part of a library material is used: how many paragraphs, of how many. */
  selected?: number | null;
  total_paragraphs?: number | null;
  kind?: MaterialKind;
  origin?: MaterialOrigin;
  url?: string | null;
  filename?: string | null;
  has_file?: boolean;
  text_status?: MaterialTextStatus;
  text_truncated?: boolean;
  page_count?: number | null;
}

export interface SopFeature {
  id: string;
  feature: string;
  evidence: string;
  explanation: string;
}

export interface SopParagraphAnalysis {
  paragraph_id: string;
  function: string;
  summary: string;
  features: SopFeature[];
  origin: SopOrigin;
}

export interface SopLanguageFocus {
  id: string;
  kind: string;
  item: string;
  paragraph_id: string | null;
  evidence: string;
  note: string;
}

export interface SopAnalysis {
  text_type: string;
  main_idea: string;
  structure: string;
  overall_origin: SopOrigin;
  language_focus: SopLanguageFocus[];
  paragraphs: SopParagraphAnalysis[];
}

/** 條文與來源一律由伺服器依 item_code 從知識庫帶出 */
export interface SopCurriculumLink {
  item_code: string;
  why: string;
  /** 來源上印的代碼，例如 3-Ⅴ-7（item_code 是知識庫自己的代碼） */
  official_code: string;
  title: string;
  text: string;
  category: string;
  source_doc: string;
  source_version: string;
  source_page: string;
}

export interface SopObjective {
  id: string;
  type: ObjectiveKind;
  text: string;
  student_facing_en: string;
  reason: string;
  paragraph_ids: string[];
  links: SopCurriculumLink[];
  link_status: "linked" | "unlinked";
  origin: SopOrigin;
}

export interface SopParagraphGoal {
  paragraph_id: string;
  objective_ids: string[];
  note: string;
  /** 舊資料沒有這一欄：當作教師寫的 */
  origin?: SopOrigin;
}

/** 語言／教學／程序鷹架 */
export interface SopScaffolds {
  verbal: string;
  instructional: string;
  procedural: string;
}

export interface SopTask {
  id: string;
  function: InfoFunction | null;
  text: string;
  scaffolds: SopScaffolds;
  origin: SopOrigin;
  /** 作答方式（學習單產生器的標籤；空字串＝還沒選） */
  answer_format?: string;
  options?: string[];
  /** 參考答案（教師版） */
  answer?: string;
  /** 原文依據（逐字摘自段落） */
  evidence?: string;
  bloom?: Bloom | null;
}

/** 一段，或合併數段，的問題或任務 */
export interface SopTaskBlock {
  id: string;
  paragraph_ids: string[];
  tasks: SopTask[];
  /** 學生任務、作答方式：學習單產生器的標籤，在這一步逐段選 */
  student_tasks?: string[];
  answer_formats?: string[];
  /** Manna 先選的（✦） */
  ai_student_tasks?: string[];
  ai_answer_formats?: string[];
}

export interface SopWarmupActivity {
  id: string;
  text: string;
  scaffolds: SopScaffolds;
  origin: SopOrigin;
  prompt_blooms?: (Bloom | null)[];
}

export interface SopVocabularyItem {
  id: string;
  word: string;
  note: string;
  origin: SopOrigin;
  /** 大考中心詞彙表的級別；由伺服器依詞彙表帶入 */
  level?: number | null;
}

export interface SopWarmup {
  background: SopWarmupActivity[];
  vocabulary: SopVocabularyItem[];
}

export interface SopExitItem {
  id: string;
  kind: ExitKind;
  text: string;
  origin: SopOrigin;
  /** 形成性評量檢核的目標（第 3 步的目標 id；空字串＝沒有） */
  objective_id?: string;
  /** 參考答案（教師版） */
  answer?: string;
  bloom?: Bloom | null;
}

/** 老師在各步驟為學習單做的選擇；null＝沒選，用 SOP 內容推出的預設 */
export interface SopOptions {
  generation: string[] | null;
  levels: WsLevel[] | null;
  minutes: number | null;
  /** false＝學習單不要 Exit ticket */
  exit_ticket: boolean | null;
}

export interface SopContent {
  analysis: SopAnalysis;
  objectives: SopObjective[];
  paragraph_goals: SopParagraphGoal[];
  task_blocks: SopTaskBlock[];
  warmup: SopWarmup;
  exit_ticket: { items: SopExitItem[] };
  options?: SopOptions;
}

export interface SopAnalysisSuggestion {
  text_type: string;
  main_idea: string;
  structure: string;
  language_focus: Array<{ kind: string; item: string; paragraph_id: string; evidence: string; note: string }>;
  paragraphs: Array<{
    paragraph_id: string;
    paragraph_no: number;
    function: string;
    summary: string;
    features: Array<{ feature: string; evidence: string; explanation: string }>;
  }>;
  /** 模型兩次都沒有交出的段落 */
  missing_paragraph_ids: string[];
  /** 因為不是原文連續片段而被拿掉的證據筆數 */
  dropped_evidence: number;
}

export interface SopObjectiveSuggestion {
  type: ObjectiveKind;
  text: string;
  student_facing_en: string;
  reason: string;
  paragraph_ids: string[];
  link_status: "linked" | "unlinked";
  links: SopCurriculumLink[];
}

export interface SopObjectivesSuggestion {
  objectives: SopObjectiveSuggestion[];
  /** 這次提供給模型挑選的課綱條目數 */
  curriculum_available: number;
}

export interface SopGoalSuggestion {
  paragraph_id: string;
  paragraph_no: number;
  objective_ids: string[];
  note: string;
}

export interface SopGoalsSuggestion {
  paragraphs: SopGoalSuggestion[];
  missing_paragraph_ids: string[];
}

export interface SopTaskSuggestion {
  function: InfoFunction | null;
  text: string;
  answer_format: string;
  options: string[];
  answer: string;
  evidence: string;
  scaffolds: SopScaffolds;
  bloom?: Bloom | null;
}

export interface SopBlockSuggestion {
  paragraph_ids: string[];
  paragraph_nos: number[];
  title: string;
  student_tasks: string[];
  answer_formats: string[];
  objective_ids: string[];
  reason: string;
  tasks: SopTaskSuggestion[];
}

export interface SopTasksSuggestion {
  blocks: SopBlockSuggestion[];
  missing_paragraph_ids: string[];
  scaffolds_ok: boolean;
}

export interface SopWarmupSuggestion {
  background: Array<{ text: string; scaffolds: SopScaffolds; purpose: string; prompt_blooms?: Bloom[] }>;
  vocabulary: Array<{
    word: string;
    level: number | null;
    paragraph_id: string | null;
    evidence: string;
    definition_en: string;
  }>;
  candidates_available: number;
  levels_available: boolean;
  /** 教材裡還有這一組以外的候選字（可以「換一個」）；舊的結果沒有這個欄位 */
  more_words?: boolean;
}

export interface SopExitSuggestion {
  items: Array<{ kind: ExitKind; text: string; objective_id: string; answer: string; bloom?: Bloom | null }>;
  uncovered_objective_ids: string[];
}

export interface SopEnglishSuggestion {
  english: string;
  changed: boolean;
  note: string;
}

/** 幫我修英文 in steps 5–7: which text the teacher wrote (task, warm-up activity, exit-ticket item) */
export type SopTextField = "task" | "warmup" | "exit";

export interface SopTextEnglishRequest {
  field: SopTextField;
  text: string;
  /** only for a task: the paragraphs it belongs to */
  paragraph_ids?: string[];
}

export interface SopProceduralSteps {
  steps: string[];
  text: string;
}

/** 換一個（每一步的單項建議）、這一段再建議一次（第 2、4 步） */
export interface SopRedoRequest {
  /** objectives：先推薦內容目標（`content`），有了內容目標之後才依它推薦語言目標（`language`） */
  only_type?: ObjectiveKind;
  parent_job_id?: number;
  item_index?: number;
  paragraph_id?: string;
}

export type SopJobKind = "analysis" | "objectives" | "goals" | "tasks" | "warmup" | "exit_ticket";

/** 暖身的字彙這一組在決定紀錄裡的 item_index（活動是 0、1…） */
export const SOP_VOCABULARY_ITEM_INDEX = 100;

export interface SopJob<T = unknown> {
  id: number;
  lesson_id: number;
  kind: SopJobKind;
  status: "running" | "done";
  /** 給教師看的進度（完成後為空字串） */
  phase: string;
  started_at: string;
  finished_at: string | null;
  sop_version_no: number | null;
  result: AiResult<T> | null;
  /** 教師已經決定過的 item_index */
  decided: number[];
  /** 空字串＝整批；否則是「換一個」「這一段再建議一次」的那一項 */
  slot?: string;
  parent_job_id?: number | null;
  /** 還在排隊時才有 */
  queue?: QueueInfo;
}

export interface SopState {
  lesson_id: number;
  version_no: number | null;
  versions_count: number;
  saved_at: string | null;
  material: SopMaterial | null;
  /** 這個版本原本有教材，教師後來把它刪除了（顯示「教材已刪除」） */
  material_deleted?: boolean;
  material_exam?: MaterialExam | null;
  content: SopContent;
  /** 最新教案的「今天要教什麼？」 */
  today_objective: string;
  /** 學習單從這個課例開始時的設定：SOP 內容加上各步驟的選擇 */
  worksheet_settings?: WorksheetSettings;
  /** 只看 SOP 內容推出的預設（✦） */
  worksheet_suggested?: WorksheetSettings;
  jobs: {
    analysis: SopJob<SopAnalysisSuggestion> | null;
    objectives: SopJob<SopObjectivesSuggestion> | null;
    goals?: SopJob<SopGoalsSuggestion> | null;
    tasks?: SopJob<SopTasksSuggestion> | null;
    warmup?: SopJob<SopWarmupSuggestion> | null;
    exit_ticket?: SopJob<SopExitSuggestion> | null;
    /** 換一個、這一段再建議一次：上次整批之後的單項重做 */
    redo?: SopJob[];
  };
}

export interface SavedSop {
  version_no: number;
  versions_count: number;
  saved_at: string;
  content: SopContent;
  worksheet_settings?: WorksheetSettings;
  worksheet_suggested?: WorksheetSettings;
}

/** 貼上文字：`{ title, source_note, text }`；從教材庫選：`{ material_id }`；從課例移除：`{ material_id: null }` */
export interface SaveSopMaterialRequest {
  material_id?: number | null;
  /** The paragraphs of the library material to use; absent or null: all of it. */
  paragraph_ids?: string[] | null;
  title?: string;
  source_note?: string;
  text?: string;
}

export interface SopObjectiveEnglishRequest {
  type: ObjectiveKind;
  text: string;
  student_facing_en: string;
}

export interface SopProceduralStepsRequest {
  paragraph_ids: string[];
  student_tasks: string[];
  answer_formats: string[];
}
