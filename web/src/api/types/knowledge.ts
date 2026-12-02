import type { SchoolTrack } from "./auth";
import type { ImportResult, ItemTrack, JobStatus, SearchMatch } from "./common";

// ---- Phase 2.0：知識庫與詞彙 ----

/** 課綱條目或詞彙表匯入的結果；dry_run 時只有統計，沒有寫入。 */
export interface KnowledgeImportResult extends ImportResult {
  dry_run: boolean;
  rows: number;
  inserted: number;
  updated: number;
  unchanged: number;
  /** 課綱與知識庫條目：各學校類型的列數 */
  by_track?: Record<string, number>;
  /** 詞彙表：各級別的列數（appendix＝附錄詞彙） */
  by_level?: Record<string, number>;
  batch_id: number | null;
}

export type ItemKind = "" | "learning_performance" | "learning_content";

export interface KnowledgeSummary {
  knowledge: {
    active: number;
    real_active: number;
    demo_active: number;
    groups: { school_track: ItemTrack; category: string; item_kind: ItemKind; demo: boolean; count: number }[];
  };
  vocabulary: {
    active_forms: number;
    groups: { list_version: string; level: number | null; forms: number; entries: number }[];
  };
  recent_batches: {
    id: number;
    kind: "knowledge" | "vocabulary";
    file_sha256: string;
    row_count: number;
    inserted: number;
    updated: number;
    unchanged: number;
    imported_by: string | null;
    created_at: string;
  }[];
}

export interface EmbeddingStatus {
  /** false：沒有設定語意索引模型，檢索只用關鍵字 */
  enabled: boolean;
  provider: "none" | "fake" | "openai_compatible";
  model: string | null;
  dims: number | null;
  active_items: number;
  /** 有目前模型向量的使用中條目 */
  embedded: number;
  /** 舊模型或其他維度的向量：檢索不使用，重建後取代 */
  other_model: number;
  running: boolean;
  /** 平台教材的語意索引（只有平台教材會被索引，老師自己的教材不會） */
  materials: {
    platform_materials: number;
    /** 有目前模型索引的平台教材 */
    embedded: number;
    chunks: number;
    job: EmbeddingJob | null;
  };
  job: EmbeddingJob | null;
  /** 只有 rebuild 的回應有：false 表示已有一次建立在進行 */
  started?: boolean;
}

export interface EmbeddingJob {
  id: number;
  trigger: "import" | "manual" | "startup" | "edit";
  model: string;
  dims: number;
  status: JobStatus;
  total: number;
  embedded: number;
  error: string | null;
  created_at: string;
  finished_at: string | null;
}

export interface RetireDemoResult {
  dry_run: boolean;
  demo_active: number;
  demo_by_category: Record<string, number>;
  real_active: number;
  /** 停用後會沒有任何條目的類別 */
  categories_left_empty: string[];
  retired: number;
}

/** 知識庫條目（課綱條目的 content 是官方條文，一律來自資料庫）。 */
export interface KnowledgeItem {
  item_code: string;
  version: number;
  category: string;
  school_track: ItemTrack;
  title: string;
  content: string;
  /** 來源上印的代碼，例如 3-Ⅴ-7；非課綱條目為空字串 */
  official_code: string;
  item_kind: ItemKind;
  strand_name: string;
  stage: string;
  subject: string;
  advanced: boolean;
  recurring: boolean;
  source_doc: string;
  source_version: string;
  source_page: string;
}

/** 管理頁看到的條目：多了來源雜湊、匯入批次與停用時間。 */
export interface KnowledgeItemRow extends KnowledgeItem {
  /** Only while a search is active. */
  match?: SearchMatch | null;
  source_sha256: string;
  import_batch_id: number | null;
  created_at: string;
  retired_at: string | null;
}

export interface KnowledgeItemsQuery {
  q?: string;
  category?: string;
  track?: string;
  kind?: string;
  status?: "active" | "retired" | "all";
  limit?: number;
  offset?: number;
}

export interface VocabularyRow {
  word: string;
  headword: string;
  level: number | null;
  pos: string;
  kind: "base" | "variant" | "derived" | "appendix";
  appendix_category: string;
  list_version: string;
  source_doc: string;
  source_page: string;
  source_sha256: string;
  version: number;
  import_batch_id: number | null;
  retired_at: string | null;
}

export interface VocabularyItemsQuery {
  q?: string;
  /** 1–6 或 appendix */
  level?: string;
  status?: "active" | "retired" | "all";
  limit?: number;
  offset?: number;
}

export interface CurriculumQuery {
  q?: string;
  track?: SchoolTrack;
  kind?: Exclude<ItemKind, "">;
  /** II–V 或 all；預設 V（高中） */
  stage?: string;
  /** 科目或 all；預設英語相關科目 */
  subject?: string;
  limit?: number;
}

export interface CurriculumSearchResult {
  track: SchoolTrack;
  filter: { kind: string | null; stage: string; subject: string | string[] };
  /** false：沒有關鍵字，依代碼順序列出 */
  ranked: boolean;
  /** hybrid：關鍵字與語意相似度合併排序；keyword：只用關鍵字（未設定模型或模型沒有及時回應） */
  method: "keyword" | "hybrid";
  /** score：關鍵字分數（只靠語意找到的為 0）；similarity：與查詢的語意相似度（hybrid 才有） */
  items: { item: KnowledgeItem; score: number; title_score: number; similarity?: number }[];
}

export type VocabularyMatch =
  | { match: "exact" }
  | { match: "inflection" }
  | { match: "ambiguous"; also_listed_level: number }
  | { match: "derived"; rule: string };

export interface VocabularyOccurrence {
  line: number;
  col: number;
  note?: string;
  context?: string;
  kind?: "hyphenated" | "compound" | "phrase";
  component_levels?: { part: string; level: number | null }[];
  listed_as_single_word_level?: number;
  category?: string;
}

export interface VocabularyListed {
  word: string;
  count: number;
  occurrences: VocabularyOccurrence[];
}

export interface VocabularyFlaggedForm {
  word: string;
  base: string;
  level: number;
  also_listed_level?: number;
  rule?: string;
}

/** 規則比對的詞彙級別分析（無 AI）。比例一定要和 basis 的分母、未計入數量一起呈現。 */
export interface VocabularyAnalysis {
  wordlist_version: string;
  target_level: number;
  basis: {
    counted_tokens: number;
    counted_types: number;
    denominator_note: string;
    excluded_tokens: { proper_nouns: number; unknown: number; multiword: number; appendix: number };
    match_types: Partial<Record<"exact" | "inflection" | "derived", number>>;
  };
  level_distribution: { level: number; tokens: number; token_ratio: number; types: number; type_ratio: number }[];
  above_target: {
    base: string;
    level: number;
    count: number;
    positions: ({ form: string; line: number; col: number; context: string } & VocabularyMatch)[];
  }[];
  ambiguous_forms: VocabularyFlaggedForm[];
  derived_matches: VocabularyFlaggedForm[];
  multi_level_words: { base: string; levels: number[]; used_level: number }[];
  proper_nouns: VocabularyListed[];
  unknown: VocabularyListed[];
  multiword: VocabularyListed[];
  appendix_words: VocabularyListed[];
  limits: string[];
  disclaimer: string;
}
