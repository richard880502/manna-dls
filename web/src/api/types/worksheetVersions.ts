import type { Bloom, WorksheetState, WsAudience, WsBlockKind, WsItemTable, WsLevel, WsScaffoldType, WsSheetImage, WsSheetOrganizer, WsSupportKind } from "./worksheet";

// ---- 學習單的投影與版本（GET /api/worksheets/:id/sheet、/versions）----

/** 學生版／教師版的投影（伺服器組裝；匯出用同一份）。學生版沒有 answer、evidence、teacher_notes。 */
export interface WsSheet {
  title: string;
  level: WsLevel;
  audience: WsAudience;
  /** 學生版印的中性代號 "A"／"B"／"C"（不印程度名稱）；只有一個版本時是 null。 */
  version_code: string | null;
  /** 只有差異化學習單的教師版：分層說明 */
  tiering_note?: string;
  /** 設計理由：只在教師版（#635） */
  design_reason?: string;
  objectives: string[];
  blocks: WsSheetBlock[];
  /** 字詞表放在學習單最後時：各區字詞表合成的一張（各區的 vocabulary 都是空的）；沒有時沒有這個鍵 */
  end_words?: WsSheetWord[];
  /** 句型學習單（自己找規則）：規則那一區，印在最後、自成一頁；其他學習單沒有這個鍵 */
  last_page?: WsSheetBlock;
  /** 疊加式教師版（`?base=`）才有：第一頁的版本摘要卡 */
  overlay?: WsOverlaySummary;
}

/** 疊加版標出的鷹架種類（issue #289）。 */
export type WsAddedKind = "hint" | "organizer" | "example" | "checklist" | "gloss";

/** 題目上被標出的部分：怎麼開始、提示、句型框架、這個版本的支援、怎麼分享、組織圖。 */
export type WsAddedPart = "start" | "hint" | "frame" | "support" | "share" | "organizer";

/** 疊加式教師版的版本摘要卡（api `assemble::OverlaySummary`）。 */
export interface WsOverlaySummary {
  base_level: WsLevel;
  base_code: string | null;
  /** 「一般版（B 版）＝進階版（C 版）＋以下鷹架」 */
  title: string;
  /** 加上的鷹架，依種類；沒有加任何鷹架時是空陣列 */
  counts: Array<{ kind: WsAddedKind; icon: string; label: string; count: number; text: string }>;
  /** 兩版沒有共同的題目（題號會對不上） */
  warnings?: string[];
}

/** Key Vocabulary 的一列（definition 已經是選定語言的字義） */
export interface WsSheetWord {
  word: string;
  level: number | null;
  pos?: string;
  definition: string;
  /** Academic 欄（作答指示裡的功能詞）；沒有這個鍵是 Content 欄 */
  task_word?: boolean;
}

/** 方框裡可以寫的一列（issue #289）：標籤，與已經給的文字（空字串＝留給學生寫的格子）。 */
export interface WsSupportField {
  label: string;
  given: string;
}

/** 方框的版面（api `assemble::SupportLayout`）：組織圖印成「標籤｜書寫格」的表格，檢核表每行前面一個勾選框；沒有就是一般的文字行。 */
export type WsSupportLayout =
  | { kind: "fields"; caption?: string[]; rows: WsSupportField[] }
  | { kind: "checklist"; items: string[] };

/** 區塊的一個鷹架方框，照印出來的樣子。 */
export interface WsSheetSupport {
  type: WsScaffoldType;
  kind: string;
  heading?: string;
  content: string;
  layout?: WsSupportLayout;
  /** 疊加版才有：底稿沒有這個方框，是這個版本加上的 */
  added?: WsAddedKind;
}

export interface WsSheetBlock {
  id: string;
  kind: WsBlockKind;
  /** "A"、"B"…；Exit ticket 沒有 */
  label: string;
  title: string;
  instructions: string;
  steps: string[];
  /** 印在編號步驟上面的一行（Follow the steps below.）；沒有步驟時是空字串 */
  steps_lead: string;
  vocabulary: WsSheetWord[];
  supports: WsSheetSupport[];
  items: Array<{
    /** 題目在學習單裡的 id（註記錨在題目上） */
    id: string;
    no: number;
    answer_format: string | null;
    prompt: string;
    /** 只有選擇題、是非題、配對題（與沒有作答方式的舊題目）印選項，空白的不印 */
    options: string[];
    lines: number;
    /** 只有表格整理：要印的表格（有欄名時第一列是欄名） */
    table?: WsItemTable;
    answer?: string;
    evidence?: string;
    /** 只有教師版 */
    bloom?: Bloom | null;
    /** 只有基礎版（印成 "Hint: …"） */
    hint?: string;
    /** 這一題自己的句型框架（印在題目下面；沒有時沒有這個鍵） */
    frame?: string;
    /** 差異化學習單的版本：怎麼開始（印成 "Start: …"，各行用空格接起來） */
    start?: string[];
    /** 差異化學習單的版本：怎麼分享（印成 "Share: …"） */
    share?: string;
    /** 差異化學習單：這個版本的支持（不給支持時沒有這個鍵） */
    support?: { kind: WsSupportKind; heading: string; lines: string[]; word_bank: string[] };
    /** 疊加版才有：這一題比底稿多的鷹架 */
    added?: Array<{ part: WsAddedPart; kind: WsAddedKind }>;
    /** 差異化學習單，只有教師版：這個版本的評分說明 */
    scoring?: string;
    /** 圖像組織：這個版本印的圖表（取代作答線）；其他題目與沒有圖表的舊題目沒有這個鍵 */
    organizer?: WsSheetOrganizer;
  }>;
  teacher_notes?: string;
  /** 這一區的圖（印在作答指示之後）；沒有圖時沒有這個欄位 */
  images?: WsSheetImage[];
  /** 這個版本印了簡化文本（調整文本）時，同一區的原文段落（T8）；沒有時沒有這個鍵 */
  original_text?: string[];
  /** 這個版本的 Glossary（詞彙級別檢查「提供字義」），印在這一區最後；沒有時沒有這個鍵 */
  glosses?: Array<{ word: string; pos: string; meaning_zh: string; definition_en: string; added?: boolean }>;
}

export interface WsVersionRow {
  version_no: number;
  cause: string;
  /** 這一版是怎麼來的（docs/API.md「版本紀錄」）；更早的版本是 null */
  source: Record<string, unknown> | null;
  /** 這一版沒有任何區塊（Manna 還沒寫的第一版，只有學習目標）：不能還原 */
  empty: boolean;
  created_at: string;
  /** 老師給這一版取的名字（為這一版命名）；沒有名字時是 null */
  snapshot: WsSnapshotLabel | null;
}

export interface WsSnapshotLabel {
  id: number;
  name: string;
}

/** 有名字的版本：老師給某一版取的名字（版本本身不變；API 叫 snapshot） */
export interface WsSnapshot {
  id: number;
  version_no: number;
  name: string;
  created_at: string;
}

/** 還原成這一版：寫成新的一版，舊的版本都還在 */
export interface WsVersionRestored {
  version_no: number;
  from_version_no: number;
  worksheet: WorksheetState;
}

export interface CreateWorksheetSnapshotRequest {
  name?: string;
  base_version_no: number;
}
