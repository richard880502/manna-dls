import type { LibraryScope } from "./materials";
import type { WsBlockKind } from "./worksheet";
import type { QueueInfo } from "./worksheetRequests";

// ---- 我的學習單版型（docs/api/worksheets.md 「Phase 2.5：我的學習單版型」）----

export type WsTemplateStatus = "extracting" | "ready" | "failed";

export type WsInstructionLanguage = "英文" | "中文" | "中英並用";

export interface WsTemplateSection {
  /** "s1"、"s2"…；編修後不變 */
  id: string;
  title_pattern: string;
  purpose: string;
  block_kind: WsBlockKind;
  /** 新教材的每一段各做一次 */
  per_paragraph: boolean;
  /** 固定標籤（學生任務） */
  student_tasks: string[];
  /** 固定標籤（作答方式） */
  answer_formats: string[];
  /** 1–12 */
  item_count: number;
  text_scope: string;
  /** 固定的鷹架種類 */
  scaffolds: string[];
  /** 原學習單在這一區印出、有自己標題的提示框，依原本順序（沒有時不出現） */
  supports?: WsTemplateSupport[];
  instruction_style: string;
  /** 有題號的題目的樣式；句型框架不算 */
  item_patterns: string[];
  /** 需要老師提供影片、錄音、圖片或另一篇文字 */
  needs_external_material: boolean;
}

export type WsTemplateSupportRole =
  | "directions"
  | "sentence_frame"
  | "sharing_frame"
  | "word_bank"
  | "hints"
  | "guiding_questions"
  | "example";

/** 原學習單的一個提示框（例如 Directions、Sentence Frame for Sharing） */
export interface WsTemplateSupport {
  /** 原學習單上的標題，逐字 */
  heading: string;
  role: WsTemplateSupportRole;
  /** 內容的通用樣式 */
  pattern: string;
}

export interface WsTemplate {
  worksheet_kind: string;
  instruction_language: WsInstructionLanguage;
  header_fields: string[];
  shows_objectives: boolean;
  includes_passage_text: boolean;
  /** 1–12 */
  sections: WsTemplateSection[];
  /** 固定標籤（產生設定） */
  generation_options: string[];
  /** 0–8，每則 ≤200 字 */
  style_notes: string[];
}

export interface WsTemplateSummary {
  id: number;
  title: string;
  status: WsTemplateStatus;
  section_count: number;
  source_material: { id: number; title: string } | null;
  version_no: number | null;
  updated_at: string;
  /** Phase 2.9：platform＝平台範本（唯讀，可另存成我的範本） */
  scope: LibraryScope;
  category: string;
  tags: string[];
}

export interface WsTemplateDetail extends WsTemplateSummary {
  error: string | null;
  content: WsTemplate | null;
  /**
   * 刪除這個版型時，原本上傳的檔案（source_material）也一起永久刪除：老師自己為它上傳的範例、
   * 而且沒有別的範本在用。false：沒有原檔，或別的範本還在用（例如另存的版本、平台範本）。
   */
  deletes_source_material: boolean;
  /** 讀取（extracting）還在排隊時才有 */
  queue?: QueueInfo;
}

export interface WsTemplateList {
  templates: WsTemplateSummary[];
}

export interface CreateWsTemplateRequest {
  material_id: number;
  title?: string;
}

export interface UpdateWsTemplateRequest {
  title?: string;
  /** 有 content 就多一個版本（origin=teacher） */
  content?: WsTemplate;
}
