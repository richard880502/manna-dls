import type { MaterialExam } from "./materials";
import type { WorksheetDraftReview } from "./draftReviews";
import type { AiContextItem } from "./ai";
import type { JobStatus } from "./common";
import type { SiopCheck } from "./siop";
import type { LanguageCategory, ObjectiveKind } from "./sop";
import type { Bloom, BloomCounts, ExamplePick, ExampleSource, RealExample, WsPatternAsk, WsPictureAsk, WsWordExtra } from "./worksheet";
import type { RunProgress } from "./worksheetRequests";
import type { PictureOutcome } from "./worksheetRevisions";
import type { WsTemplateStatus } from "./worksheetTemplates";

// ---- 備課對話（prep sessions）----

/**
 * comprehension／tiered：output 為閱讀理解題／差異化學習單的學習單（像 worksheet）。
 * vocabulary：單字學習單（像 worksheet）。
 * pattern：句型學習單（像 worksheet）。
 * kit：教學套件＝活動流程（result）＋差異化學習單（worksheet），兩者都好才 done。
 */
export type PrepKind =
  | "worksheet"
  | "assessment"
  | "activity"
  | "resources"
  | "ask"
  | "revise"
  | "chat"
  | "comprehension"
  | "tiered"
  | "vocabulary"
  | "pattern"
  | "kit";

export type PrepPhase = "引起動機" | "發展活動" | "統整與評量";

/**
 * 課堂活動的一個學習目標。prep_activity 第 3 版起分成內容目標與語言目標，中英文並陳：
 * zh 給教師（「學生能……」），en 給學生（"Students will be able to …"）。
 * 第 4 版起語言目標多了 category、supports（支持第幾個內容目標，從 1 起）與 relation
 * （「學生要用……，才能……」）；教師提供的目標一字不改，from_teacher 為 true（zh 或 en 可能是 ""）。
 * 之前做的規劃每個目標只有一行中文 text、沒有 kind，照舊顯示成一張清單。
 */
export type ActivityGoal =
  | {
      kind: ObjectiveKind;
      zh: string;
      en: string;
      curriculum_codes: string[];
      category?: LanguageCategory;
      supports?: number;
      relation?: string;
      from_teacher?: boolean;
    }
  | { kind?: undefined; text: string; curriculum_codes: string[] };

/** 分組方式（SIOP A2） */
export type ActivityGrouping = "全班" | "兩人一組" | "小組" | "個人";

/** 語言技能（SIOP A3） */
export type LanguageSkill = "聽" | "說" | "讀" | "寫";

export interface ActivityStep {
  phase: PrepPhase;
  title: string;
  minutes: number;
  /** 教學思路 */
  idea: string;
  /** 只有引起動機：選項一／二／三 */
  options: Array<{ title: string; idea: string; script: string[]; minutes: number }>;
  /** 老師說的話（英文課室用語） */
  script: string[];
  /** 卡住了怎麼辦；可能是 "" */
  stuck_tip: string;
  /** 這一步練到的 Bloom 層次（≤3）；prep_activity 第 1 版的規劃沒有 */
  bloom?: Bloom[];
  /** 第 4 版起（舊的規劃沒有或是 ""）：分組方式 */
  grouping?: ActivityGrouping | "";
  /** 兩人一組：兩人各做什麼；小組：成員角色與責任；其他是 [] */
  roles?: Array<{ role: string; task: string }>;
  /** 教師巡視；可能是 "" */
  monitoring?: string;
  /** 聽說讀寫，依這個順序 */
  skills?: LanguageSkill[];
  /** 鷹架方式；可能是 "" */
  scaffolding?: string;
}

/** 課堂活動的一部分（#351）：卡片上的一區，分開編輯；index 是第幾步（從 0 起），只有步驟有 */
export type PlanPartRef = { part: "goals" } | { part: "prepare" } | { part: "step"; index: number } | { part: "review" };

/** 一個學習目標可以改的文字（種類、課綱代碼等不變） */
export interface PlanGoalText { zh: string; en: string; relation: string }

/** 課前準備（SIOP A6）：關鍵字彙、教材與教具、高層次問題、背景連結 */
export interface PlanPrepare {
  key_vocabulary: Array<{ word: string; zh: string }>;
  materials: string[];
  higher_order_questions: Array<{ question: string; bloom: Bloom }>;
  background: string;
}

/** 複習與評量 */
export interface PlanReview { review: string; assessment: string }

/** goals → PlanGoalText[]；prepare → PlanPrepare；step → ActivityStep（各欄位都有值）；review → PlanReview */
export type PlanPartValue = PlanGoalText[] | PlanPrepare | ActivityStep | PlanReview;

/** before：開始改的時候這一部分的樣子（伺服器比對，之後被改過 → 409）；after：改好的樣子 */
export type SavePlanPartRequest = PlanPartRef & {
  before: PlanPartValue;
  after: PlanPartValue;
  /** 存的是 Manna 的建議時才有；edited：老師先改過再存 */
  from_ask?: { interaction_id: number; edited: boolean };
};

/** 問 Manna 課堂活動的一區（#351）：request 1–1000 字 */
export type AskPlanPartRequest = PlanPartRef & { request: string };

/** POST …/plan/ask 的回答 */
export interface PlanPartAnswer {
  /** Manna 的回覆 */
  reply: string;
  /** 問的時候這一部分的樣子 */
  before: PlanPartValue;
  /** Manna 建議的樣子；沒有建議是 null */
  after: PlanPartValue | null;
  /** 決定記在這一筆：POST /api/ai/:interaction_id/decision */
  interaction_id: number;
}

export interface ActivityPlan {
  title: string;
  /** 先內容目標、再語言目標（第 3 版；第 4 版各 1–2 個）；舊的規劃是一張沒有 kind 的清單 */
  goals: ActivityGoal[];
  /** 第 4 版起（SIOP A6）；舊的規劃沒有這些欄位 */
  key_vocabulary?: Array<{ word: string; zh: string }>;
  /** 教材與教具 */
  materials?: string[];
  /** 高層次問題（英文），層次只會是 analyze／evaluate／create */
  higher_order_questions?: Array<{ question: string; bloom: Bloom }>;
  /** 背景連結：引起動機連結的學生經驗或舊知 */
  background?: string;
  steps: ActivityStep[];
  /** 複習 */
  review?: string;
  /** 評量 */
  assessment?: string;
  /** 設計理由（#635）：班級沒有寫特性、或舊的規劃沒有 */
  design_reason?: string;
  curriculum: Array<{ code: string; text: string }>;
}

export interface PrepResources {
  curriculum: Array<{ code: string; text: string; school_track: string | null; similarity: number | null }>;
  materials: Array<{ id: number; title: string }>;
  note: string;
}

export interface PrepAskResult {
  answer: string;
  follow_ups: string[];
}

/** 備課對話裡附上的圖片（一律 JPEG）：GET /prep-sessions/{session_id}/images/{id} */
export interface PrepImage {
  id: number;
  session_id: number;
  width: number;
  height: number;
  bytes: number;
}

/** 備課對話的一輪（工具式對話，docs/PREP_CHAT.md §4）：回答，加上這一輪對學習單做的修改 */
export interface PrepChatChange {
  target: "block" | "picture" | "vocabulary";
  block_id: string | null;
  /** 「C 區」「C 區的圖」「Key Vocabulary」 */
  label: string;
  /** 中文一句：改了標題、第 2 題改成表格題… */
  summary: string;
}

export interface PrepChatResult {
  /** 段落以 \n\n 分隔 */
  answer: string;
  /** ≤3 */
  follow_ups: string[];
  changes: PrepChatChange[];
  not_applied: Array<{ label: string; reason: string }>;
  /** 這一輪寫成的版本；沒有修改是 null */
  version_no: number | null;
  /** 這一輪的修改目前還能整輪復原 */
  undoable: boolean;
  /** 這一輪之後學習單又改過，所以不能整輪復原了（讀取時計算；能復原或本來就不能復原時省略） */
  undo_blocked?: boolean;
  /** 老師已經復原了這一輪；未復原時可省略 */
  undone?: boolean;
  tool_calls: number;
}

export interface PrepReviseResult {
  reply: string;
  changed_block_ids: string[];
  version_no: number | null;
  pictures?: PictureOutcome[];
}

/** 對話的一則學習單（還在的）：我的備課的「分享」從這些裡面選。 */
export interface PrepSessionSheet {
  id: number;
  seq: number;
  kind: PrepKind;
}

export interface PrepSessionSummary {
  id: number;
  title: string;
  material: { id: number; title: string } | null;
  topic: string | null;
  class: { id: number; name: string } | null;
  template: { id: number; title: string } | null;
  turn_count: number;
  last_kind: PrepKind | null;
  /** 對話做過的每一種步驟（各一次）：我的備課的篩選用。 */
  kinds: PrepKind[];
  /** 我的備課卡片的預覽：這個對話最近的學習單（沒有則 null）。 */
  preview_worksheet: { id: number; version_no: number } | null;
  /** 這個對話每一則做出來、還在的學習單，依順序（不含為哪份學習單開的那份）。 */
  sheets?: PrepSessionSheet[];
  /** 沒有學習單圖片時卡片上的幾行字（≤200 字，行與行之間 \n）。 */
  preview_text: string | null;
  /** 為哪份學習單開的對話（學習單頁的「用對話修改」）；對話自己做學習單的是 null。 */
  source_worksheet_id: number | null;
  source_worksheet_entry?: string | null;
  updated_at: string;
  created_at: string;
}

/** 一輪（或對話）的學習單，現在的樣子。 */
export interface PrepTurnWorksheet {
  id: number;
  title: string;
  version_no: number;
  running: boolean;
}

/** 對話是為哪份學習單開的：它現在的樣子，和它怎麼做出來的。 */
export interface PrepSourceWorksheet extends PrepTurnWorksheet {
  /** lesson＝逐步設計、draft_review＝初稿檢核轉入；其他是 direct、community_remix 等 */
  entry: string | null;
  draft_review?: WorksheetDraftReview | null;
}

/** POST /api/worksheets/:id/prep-session：這份學習單的備課對話（第一次會建立）。 */
export interface OpenedPrepSession {
  session_id: number;
  created: boolean;
}

/** 滿意度調查 (#616)：一個做出來的結果一列；skipped 是略過且還沒給分。 */
export interface PrepTurnRating {
  score: number | null;
  reasons: string[];
  comment: string | null;
  skipped: boolean;
  worksheet_version_no: number | null;
}

/** 存滿意度 (#616)：score 1–5；reasons 用代碼；comment ≤500 字（空字樣當沒寫）。 */
export interface SavePrepRatingRequest {
  score: number;
  reasons?: string[];
  comment?: string | null;
}

export interface PrepTurn {
  id: number;
  seq: number;
  kind: PrepKind;
  request: string;
  status: JobStatus;
  error: string | null;
  worksheet: PrepTurnWorksheet | null;
  /** 照版型做的學習單：用的版型與它的狀態；extracting 時 worksheet 是 null */
  template: { id: number; title: string; status: WsTemplateStatus } | null;
  result: ActivityPlan | PrepResources | PrepAskResult | PrepReviseResult | PrepChatResult | null;
  /** 這一輪附上的圖片 */
  images: PrepImage[];
  /** 有幫助／不合用 → POST /api/ai/:interaction_id/decision { decision: "skip", thumbs } */
  interaction_id: number | null;
  created_at: string;
  finished_at: string | null;
  /** 這一輪在等學習單範本的 OCR；其他時候沒有這一欄（Phase 2.10） */
  phase?: "ocr";
  /** 與 phase 一起出現 */
  ocr?: { done_pages: number; total_pages: number };
  /**
   * 最新的 SIOP 自我檢核：學習單（完整學習單、照我的學習單做、閱讀理解題、分層練習）、課堂活動與教學套件
   * 才有這一欄；還沒有檢核（這一輪還在跑、失敗了，或是在檢核功能之前做的）是 null。其他種類沒有這一欄
   */
  siop_check?: SiopCheck | null;
  /** 課堂活動與教學套件：老師最後一次改課堂活動的時間（沒改過是 null）；其他種類沒有這一欄 */
  plan_edited_at?: string | null;
  /** 這一輪的步驟（docs/API.md「產生進度」）；找教學資源、直接問 AI 與進度功能之前的輪次是 null */
  progress: RunProgress | null;
  /** 這一輪是不是用模型盲測 (#615) 裡被比較的模型跑的（只有布林，沒有模型名稱） */
  compared: boolean;
  /** 這一輪的結果要不要問滿意度 (#616)：盲測比較的模型、已完成、且是學習單／評量／分層／課堂活動／教學套件 */
  rateable: boolean;
  /** 老師對這一輪的滿意度 (#616)；還沒問過沒有這一欄 */
  rating?: PrepTurnRating;
}

/** 對話的出題選項：之後在對話裡做的每一份學習單都帶入（settings 的同名欄位）。 */
export interface PrepSessionOptions {
  bloom?: Bloom[];
  question_count?: number;
  /** 每個層次的題數（0–12，合計 3–30）；有它就不看 bloom 與 question_count */
  bloom_counts?: BloomCounts;
  /** 固定標籤（選擇題、是非題…）；省略＝自動 */
  answer_formats?: string[];
  /** 內容目標（≤300，一行一項）；舊的對話的 objective 讀成這一欄 */
  content_objective?: string;
  /** 語言目標（≤300，一行一項） */
  language_objective?: string;
  /** 只選要用的段落：教材的段落 id；省略＝全部（用 putPrepMaterialSelection 改） */
  paragraph_ids?: string[];
  /** 需要配圖的位置；沒有要求時沒有這一欄 */
  pictures?: WsPictureAsk[];
  /** 單字學習單要教的字與加選活動 */
  words?: string[];
  word_extras?: WsWordExtra[];
  /** 句型學習單 */
  pattern?: WsPatternAsk;
  /** 單字／句型學習單的例句（伺服器可能附上出處） */
  real_examples?: Array<ExamplePick & Partial<RealExample>>;
}

export interface PrepSession extends PrepSessionSummary {
  /**
   * 為哪份學習單開的對話：那份學習單現在的樣子（刪掉了就是 null）。還沒有輪次做出學習單時，旁邊顯示的就是它，
   * 對話也改它。
   */
  source_worksheet: PrepSourceWorksheet | null;
  /** seq 順序 */
  turns: PrepTurn[];
  running: boolean;
  /** 伺服器建議的下一步 */
  next: PrepKind[];
  /** 建立或 PATCH 時給的選項；未設定時是空物件 */
  options: PrepSessionOptions;
  /** 教材的段落數；沒有教材是 null */
  material_paragraphs: number | null;
  /** 有「只選要用的段落」時，選到的段落還在教材裡的有幾段；全部都用是 null */
  material_selected: number | null;
  material_exam?: MaterialExam | null;
  /** 新的輪次是不是在用模型盲測 (#615) 比較的模型（頁面顯示一行提示） */
  comparing: boolean;
}

export interface PrepSessionList {
  sessions: PrepSessionSummary[];
}

export interface CreatePrepSessionRequest {
  /** ask、revise 已不能新建（伺服器回 400）；沒有選工具、只打字時送 chat */
  kind: Exclude<PrepKind, "ask" | "revise">;
  request?: string;
  material_id?: number;
  /** 貼上的文字：先存進教材庫 */
  material?: { title?: string; text: string };
  topic?: string;
  class_id?: number;
  /** 「這是哪個單元的？」：這次備課做的學習單會參考這個單元的單元想法 */
  unit_id?: number;
  template_id?: number;
  /**
   * 照我的學習單做：老師的一份有文字的教材（學習單範本）。只用於 kind worksheet；伺服器沿用或建立
   * 它的版型。同時給 template_id 時以 template_id 為準。
   */
  template_material_id?: number;
  /** 哪一頁開始的（只寫進研究紀錄；其他值伺服器會忽略） */
  entry?: "home" | "create";
  /** 帶進這次備課做的每一份學習單（省略＝全部層次、自動題數） */
  options?: PrepSessionOptions;
}

// =============================================================================================
// 內容目標與語言目標的草擬（SIOP G2、G3）。docs/API.md「SIOP 目標」。
// =============================================================================================

/** 草擬目標的工具（照我的學習單做是 worksheet） */
export type ObjectiveDraftKind = "comprehension" | "tiered" | "activity" | "kit" | "worksheet";

/** POST /api/objective-drafts */
export interface ObjectiveDraftRequest {
  kind: ObjectiveDraftKind;
  material_id?: number;
  /** 貼上的文字：只用來草擬，不存進教材庫 */
  material?: { title?: string; text: string };
  /** 只選要用的段落（與 material_id 一起）：只讀這些段落 */
  paragraph_ids?: string[];
  class_id?: number;
  request?: string;
  /**
   * 先決定內容目標，再依它擬語言目標：`content`（預設）只擬內容目標；`language` 只擬語言目標，
   * 並用 `content` 帶上教師已決定的內容目標。
   */
  stage?: "content" | "language";
  /** `stage: "language"`：教師已決定的內容目標（1–2 項），語言目標由它們推導 */
  content?: string[];
  /** 「換一組」：上一組的句子，不要重複 */
  avoid?: string[];
  /** 「換掉沒勾的」：教師留下來的目標（代號是目前這一組的 C1、C2、L1、L2，句子是她現在的版本）；新的要和它們搭配 */
  keep?: { code: string; text: string }[];
  /** 頁面自己取的鍵（8–64 個英數、- 或 _），等待時用 GET /api/objective-drafts/progress/:key 看進度 */
  progress_id?: string;
}

/** GET /api/objective-drafts/progress/:key */
export interface ObjectiveDraftProgress {
  /** 還沒開始、別人的鍵、或結束很久之後是 null */
  progress: RunProgress | null;
}

export interface ObjectiveDraft {
  /** 決定時的 item_index */
  index: number;
  kind: ObjectiveKind;
  /** C1、C2、L1、L2 */
  code: string;
  /** 給學生的 "I can …"：採用時放進欄位的句子 */
  text: string;
  /** 給老師的中文 */
  zh: string;
  /** 語言目標才有 */
  category?: LanguageCategory;
  /** 語言目標支持的內容目標代號 */
  supports?: string;
  /** 語言目標才有：「學生要用……，才能……」 */
  relation_zh?: string;
  /** 下課前怎麼檢核 */
  check_zh: string;
}

export interface ObjectiveDraftResult {
  /** 決定記在這一筆：POST /api/ai/:interaction_id/decision */
  interaction_id: number | null;
  status: "shown" | "blocked" | "timeout" | "error" | "disabled";
  message: string | null;
  /** 通過 R1 與 R3 檢查的草稿：內容目標在前 */
  objectives: ObjectiveDraft[];
  /** 沒有通過檢查、沒有列出的數量 */
  hidden: number;
  context: AiContextItem[];
}

export interface UpdatePrepSessionRequest {
  title?: string;
  class_id?: number | null;
  template_id?: number | null;
  options?: PrepSessionOptions;
}

export interface CreatePrepTurnRequest {
  /** 省略（下方輸入列）＝chat；ask、revise 已不能新建（伺服器回 400） */
  kind?: PrepKind;
  request: string;
  /**
   * chat：要改的學習單；tiered：差異化的來源；activity：課堂活動要搭配的學習單（#351）。
   * 省略時 chat 用這個對話最新的一份
   */
  worksheet_id?: number;
  /** 先用 POST /prep-sessions/:id/images 上傳；只用在 chat */
  image_ids?: number[];
}

// ---- 單字學習單：從文章挑字（#642）----

/** POST /api/word-suggestions：欄位和規則同 objective-drafts */
export type WordSuggestionRequest = Pick<
  ObjectiveDraftRequest,
  "material_id" | "material" | "paragraph_ids" | "class_id" | "request"
> & {
  /** How many words to pick from the article. */
  count?: number;
};

export interface WordSuggestion {
  word: string;
  /** 大考中心單字表的級數；不在表上是 null */
  level: number | null;
  pos: string;
  /** 文章裡有這個字的句子 */
  sentence: string;
  reason_zh: string;
}

export interface WordSuggestionResult {
  status: "shown" | "blocked" | "timeout" | "error" | "disabled";
  message: string | null;
  words: WordSuggestion[];
}

// ---- 句型學習單：挑句型、整理規則（#642）----

/** POST /api/pattern-suggestions：欄位同 word-suggestions */
export type PatternSuggestionRequest = WordSuggestionRequest;

export interface PatternSuggestion {
  pattern: string;
  /** 文章裡用到這個句型的句子 */
  sentences: string[];
  reason_zh: string;
}

export interface PatternSuggestionResult {
  status: WordSuggestionResult["status"];
  message: string | null;
  patterns: PatternSuggestion[];
}

/** POST /api/pattern-rule */
export type PatternRuleRequest = Pick<ObjectiveDraftRequest, "material_id" | "material" | "paragraph_ids" | "class_id"> & {
  pattern: string;
  examples: string[];
  /** 選了幾句歷屆試題 */
  real_examples?: number;
};

export interface PatternRuleResult {
  status: WordSuggestionResult["status"];
  message: string | null;
  form: string;
  meaning: string;
  function: string;
  article_sentences: string[];
  in_article: boolean;
}

// ---- 找例句（#643、#674）----

/** POST /api/example-sentences：words 和 pattern 擇一 */
export type ExampleSentenceRequest = { words: string[] } | { pattern: string };

/** 歷屆試題 (exam)、日常短句 (daily)、文章 (articles)、文學 (stories). */
export type ExampleShelf = "exam" | "daily" | "articles" | "stories";

export interface ExampleHit
  extends Pick<RealExample, "source" | "material_id" | "key" | "text" | "kind" | "blank" | "label" | "no" | "credit"> {
  /** 接起來就是 text */
  parts: { text: string; hit: boolean }[];
  /** 不是試題時，字裡最高的大考中心級別；null：沒有詞彙表或都查不到 */
  level: number | null;
  /** 文章、文學前後的句子 */
  before: string | null;
  after: string | null;
}

export interface ShelfHits {
  shelf: ExampleShelf;
  /** 只有 exam：平台還沒有試題 */
  message: string | null;
  /** 沒列出來的句數 */
  more: number;
  hits: ExampleHit[];
}

export interface ExampleGroup {
  /** 句型是 null（只有一組） */
  word: string | null;
  /** 固定四個，依 exam、daily、articles、stories（舊草稿可能只有三個） */
  shelves: ShelfHits[];
}

export interface ExampleResults {
  /** 關於整次搜尋 */
  message: string | null;
  groups: ExampleGroup[];
}

// ---- 隱藏的例句（知識庫管理）----

export interface HiddenExample {
  key: string;
  text: string;
  source: ExampleSource;
  hidden_at: string;
}
