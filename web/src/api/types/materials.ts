import type { JobStatus, SearchMatch } from "./common";
import type { SopParagraph } from "./sop";
import type { WsInstructionLanguage, WsTemplateStatus, WsTemplateSummary } from "./worksheetTemplates";

// ---------------------------------------------------------------- Phase 2.2：教材與註記

export type MaterialKind = "text" | "document" | "image" | "audio" | "video" | "link";

export type MaterialOrigin = "paste" | "upload" | "url";

/** ready：有文字可讀、可註記；no_text：文件沒有文字層（掃描檔）；failed：讀不出來；not_applicable：圖片、影音、網址 */
export type MaterialTextStatus = "ready" | "no_text" | "failed" | "not_applicable";

// ---- Phase 2.10：掃描檔與 OCR ----

/** none：沒有辨識；queued／running：辨識中（教材暫時不能拿來做學習單、備課或版型）；done；failed */
export type OcrStatus = "none" | "queued" | JobStatus;

export interface MaterialOcr {
  status: OcrStatus;
  /** 已處理的頁（成功或失敗） */
  done_pages: number;
  /** 要辨識的頁數（PDF 頁數不明時先是 0） */
  total_pages: number;
  /** failed：原因；done：附註（失敗或略過的頁）或 null */
  error: string | null;
}

/** file：從檔案擷取或貼上的文字；ocr：由 OCR 辨識 */
export type TextSource = "file" | "ocr";

export interface MaterialLessonUse {
  lesson_id: number;
  lesson_title: string;
  unit_title: string;
}

export interface Material {
  id: number;
  kind: MaterialKind;
  origin: MaterialOrigin;
  title: string;
  source_note: string;
  url: string | null;
  filename: string | null;
  content_type: string | null;
  size_bytes: number;
  sha256: string | null;
  has_file: boolean;
  text_status: MaterialTextStatus;
  text_truncated: boolean;
  page_count: number | null;
  paragraph_count: number;
  word_count: number;
  revision: number;
  created_at: string;
  updated_at: string;
  lessons: MaterialLessonUse[];
  worksheet_count: number;
  annotation_count: number;
  /** 文字看起來像一份學習單（照我的學習單做 的範本） */
  looks_like_worksheet: boolean;
  /** Phase 2.9：personal＝我的教材；platform＝教材參考（知識庫） */
  scope: LibraryScope;
  purpose: MaterialPurpose;
  category: string;
  tags: string[];
  /** Phase 2.10：掃描檔的文字辨識 */
  ocr: MaterialOcr;
  text_source: TextSource;
}

export interface MaterialDetail extends Material {
  text: string;
  paragraphs: SopParagraph[];
}

export interface MaterialFileRule {
  ext: string;
  kind: MaterialKind;
  max_bytes: number;
}

export interface MaterialLibrary {
  materials: Material[];
  usage: { used_bytes: number; quota_bytes: number; count: number; max_count: number };
  limits: { files: MaterialFileRule[]; max_pasted_chars: number; max_note_chars: number };
  storage: "s3" | "fs" | "none";
  uploads_enabled: boolean;
}

export interface CreateLibraryMaterialRequest {
  kind: "text" | "link";
  title?: string;
  source_note?: string;
  text?: string;
  url?: string;
  lesson_id?: number;
  /** Phase 2.9：省略＝material；學習單範本＝worksheet_sample */
  purpose?: MaterialPurpose;
}

export interface UpdateLibraryMaterialRequest {
  title?: string;
  source_note?: string;
  text?: string;
  url?: string;
  /** 在哪裡修改課文（只寫進研究紀錄） */
  edit_from?: "home" | "prep_session" | "worksheet" | "library";
}

export interface MaterialDeleted {
  deleted: boolean;
  annotations: number;
  lessons: number[];
}

export interface MaterialFileLink {
  url: string;
  expires_at: string;
}

export type AnchorStatus = "ok" | "moved" | "lost";

/** 註記現在在教材的哪裡；`lost`＝找不到原本標的文字，需要重新確認位置 */
export interface AnnotationAnchor {
  status: AnchorStatus;
  paragraph_id: string | null;
  paragraph_no: number | null;
  /** 段落文字中的位置（UTF-16，與瀏覽器選取相同） */
  start: number | null;
  end: number | null;
}

export interface MaterialAnnotation {
  id: number;
  material_id: number;
  quote: string;
  note: string;
  share_with_ai: boolean;
  hidden: boolean;
  anchor: AnnotationAnchor;
  created_at: string;
  updated_at: string;
}

export interface AnnotationPosition {
  paragraph_id: string;
  start: number;
  end: number;
}

export interface CreateAnnotationRequest extends AnnotationPosition {
  note?: string;
  share_with_ai?: boolean;
}

export interface UpdateAnnotationRequest {
  note?: string;
  share_with_ai?: boolean;
  hidden?: boolean;
  anchor?: AnnotationPosition;
}

// ---- Phase 2.9：教材參考、我的教材、學習單範本（瀏覽；教師端）----

/** personal：老師自己的；platform：知識庫（教材參考、平台範本），每位老師都能讀、能用 */
export type LibraryScope = "personal" | "platform";

/** material：教材；worksheet_sample：學習單範本的原檔（不列在教材裡） */
export type MaterialPurpose = "material" | "worksheet_sample";

export type BrowseFileType = "pdf" | "docx" | "text" | "image" | "audio" | "video" | "link";

export type MaterialWay = "upload" | "library" | "paste";

/** A chosen library material; `looks_like_worksheet` comes along when the server said so. */
export type PickedMaterial = Pick<Material, "id" | "title"> & {
  looks_like_worksheet?: boolean;
  /** A platform exam paper: a 大題 of it is chosen (#676). */
  exam_paper?: true;
  /** How many paragraphs it has (the long-material notice); older picks may not know. */
  paragraph_count?: number;
};

/** Where the material is coming from, and what has been chosen so far. */
export interface MaterialChoice {
  way: MaterialWay;
  picked: PickedMaterial | null;
  title: string;
  text: string;
}

/** A ready template chosen as the sample (平台範本, 我的範本 or one made from 我的收藏). */
export type PickedTemplate = Pick<WsTemplateSummary, "id" | "title" | "section_count">;

/**
 * 照我的學習單做: the teacher's worksheet sample. A material (uploaded now) is read into a template
 * by the server; a ready template (平台範本, 我的範本 or one made from 我的收藏) is used as it is.
 */
export type Sample = { kind: "material"; material: PickedMaterial } | { kind: "template"; template: PickedTemplate };

export interface FacetCount {
  key: string;
  count: number;
}

/** GET /api/browse/materials 的一張卡 */
export interface MaterialCard {
  id: number;
  /** Only while a search is active. */
  match?: SearchMatch | null;
  title: string;
  scope: LibraryScope;
  category: string;
  tags: string[];
  kind: string;
  file_type: string;
  page_count: number | null;
  paragraph_count: number;
  word_count: number;
  /** 文字的前約 280 字，空白已合併（沒有文字時為 ""） */
  excerpt: string;
  text_status: string;
  looks_like_worksheet: boolean;
  /** A platform material that is an exam paper (#676). */
  exam_paper?: boolean;
  created_at: string;
  owner_label: "Manna 知識庫" | "我";
  /** Phase 2.10 */
  ocr: MaterialOcr;
  text_source: TextSource;
}

/** 分面只依 area 與 q 計算（每個 chip 顯示選了會有幾份） */
export interface MaterialBrowse {
  items: MaterialCard[];
  next_cursor: string | null;
  /** `all`：符合範圍與搜尋的全部筆數（「全部」；沒有分類的也算）。 */
  facets: { all: number; categories: FacetCount[]; tags: FacetCount[]; file_types: FacetCount[] };
  total: number;
}

export interface MaterialBrowseQuery {
  /** `papers`: the platform materials that are exam papers (平台教材). */
  area: "reference" | "mine" | "papers";
  q?: string;
  category?: string;
  /** 可重複；全部都要符合 */
  tag?: string[];
  file_type?: BrowseFileType;
  /** 有文字（段數不限） */
  fits_lesson?: boolean;
  /** 預設 new */
  /** 預設 new；有搜尋字且沒指定時，伺服器用 relevance */
  sort?: "new" | "title" | "relevance";
  cursor?: string;
  /** 預設 24，最多 60 */
  limit?: number;
}

/** GET /api/browse/templates 的一張卡 */
export interface TemplateCard {
  id: number;
  /** Only while a search is active. */
  match?: SearchMatch | null;
  title: string;
  scope: LibraryScope;
  status: WsTemplateStatus;
  category: string;
  tags: string[];
  worksheet_kind: string;
  instruction_language: string;
  section_count: number;
  /** 前 6 個區塊的標題寫法 */
  section_titles: string[];
  source_material: { id: number; title: string; file_type: string; page_count: number | null } | null;
  updated_at: string;
  owner_label: "Manna 範本" | "我";
}

export interface TemplateBrowse {
  items: TemplateCard[];
  next_cursor: string | null;
  /** `all`：符合範圍與搜尋的全部筆數（「全部」；沒有分類的也算）。 */
  facets: { all: number; categories: FacetCount[]; tags: FacetCount[]; langs: FacetCount[] };
  total: number;
}

export interface TemplateBrowseQuery {
  /** platform：平台範本（只有 ready）；mine：我的範本（任何狀態） */
  area: "platform" | "mine";
  q?: string;
  category?: string;
  tag?: string[];
  lang?: WsInstructionLanguage;
  cursor?: string;
  limit?: number;
}

/** 學習單記下的版型與版本 */
export interface WsTemplateRef {
  id: number;
  title: string;
  version_no: number;
}

export interface UploadLibraryMaterialRequest {
  title?: string;
  source_note?: string;
  lesson_id?: number;
  purpose?: MaterialPurpose;
  /** 初稿檢核的上傳：PDF 一律先用 OCR 讀版面（docs/API.md「初稿檢核」）；其他上傳不送 */
  read_layout?: boolean;
}

/** 初稿檢核的上傳沒有用 OCR 讀版面的原因，和表單上給教師的一句話 */
export interface DraftUploadNote {
  /** too_long：比檢核上限長，送出會被拒；too_many_pages、in_use：直接用檔案裡的文字分區塊 */
  reason: "too_long" | "too_many_pages" | "in_use";
  message: string;
}

/** `POST /api/materials/upload` 的回應 */
export interface UploadedMaterial extends MaterialDetail {
  /** 教材庫裡已有同一份檔案（同一用途）：回傳的是那一份 */
  reused?: boolean;
  /** 只有 `read_layout` 的上傳、而且沒有讀版面時才有 */
  draft_note?: DraftUploadNote;
}

// ---- 試題的大題與參考資料（#676）----

/** One 大題 of an exam paper. */
export interface ExamSection {
  title: string;
  /** 「閱讀測驗（第 35–46 題）」; only the title when no question number is known. */
  label: string;
  first: number | null;
  last: number | null;
  paragraph_ids: string[];
  /** The first words of its text. */
  preview: string;
}

/** A file that goes with a paper (評分原則, 答案…): a material of its own. */
export interface ExamReference {
  kind: "scoring" | "guide" | "features" | "answers" | "analysis";
  label: string;
  id: number;
  title: string;
}

/** GET /api/materials/:id/exam */
export interface ExamPaper {
  sections: ExamSection[];
  references: ExamReference[];
}

/** What a design screen is told of the paper it was made from (null: not a platform paper). */
export interface MaterialExam {
  /** The 大題 used, or null when that cannot be said. */
  section: string | null;
  references: ExamReference[];
}
