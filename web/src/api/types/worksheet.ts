import type { AiContextItem } from "./ai";
import type { JobStatus } from "./common";
import type { CommunityRemixSource } from "./community";
import type { WorksheetDraftReview } from "./draftReviews";
import type { WsTemplateRef, MaterialExam } from "./materials";
import type { ExitKind, InfoFunction, ObjectiveKind } from "./sop";
import type { RunProgress } from "./worksheetRequests";

// ---- Phase 2.3：學習單產生器 ----

export type WsLevel = "basic" | "standard" | "advanced";

export type WsAudience = "student" | "teacher";

/** 教師寫的｜Manna 產生的｜Manna 產生後教師改過 */
export type WsOrigin = "teacher" | "ai" | "ai_edited";

export type WsBlockKind = "warmup" | "activity" | "exit_ticket";

/** 語言／教學／程序鷹架 */
export type WsScaffoldType = "verbal" | "instructional" | "procedural";

/** Bloom 認知層次（固定集合，順序一律由記憶到創造；伺服器只接受這些 id）。中文標籤在 lib/bloom.ts。 */
export type Bloom = "remember" | "understand" | "apply" | "analyze" | "evaluate" | "create";

/** 要做什麼：學習單（原本的流程）｜閱讀理解題｜差異化學習單（原名分層練習）｜單字學習單｜句型學習單 */
export type WsOutput = "worksheet" | "comprehension" | "tiered" | "vocabulary" | "pattern";

/** 句型學習單的做法：自己找規則｜先看規則再練習 */
export type WsPatternApproach = "discover" | "rule_first";

/** 句型學習單要教的句型與老師確認過的規則 */
export interface WsPatternAsk {
  pattern: string;
  /** 課本例句（0–8） */
  examples: string[];
  form: string;
  meaning: string;
  function: string;
  approach: WsPatternApproach;
}

/** 句型學習單的區塊是哪一步 */
export type WsPatternStep = "read" | "look" | "find" | "rule" | "check" | "practice" | "use" | "share";

/** 單字學習單的加選活動：同反義、分類、心智圖、概念圖、本義和比喻義 */
export type WsWordExtra = "synonyms" | "sorting" | "mind_map" | "relation_map" | "literal";

/** 單字學習單的區塊是哪一步 */
export type WsWordStep =
  | "rate"
  | "guess"
  | "family"
  | "chunks"
  | "synonyms"
  | "sorting"
  | "mind_map"
  | "relation_map"
  | "literal"
  | "exams"
  | "write"
  | "share"
  | "rate_again";

/** Where a sentence comes from: the past exams, Tatoeba, GUM, Global Voices, VOA or Gutenberg. */
export type ExampleSource = "exam" | "tatoeba" | "gum" | "global_voices" | "voa" | "gutenberg";

/**
 * 例句: what the client says of a pick; the server finds the sentence again and fills in the rest.
 * An exam pick names its paper, another one its `key`; no `source` is an exam's.
 */
export interface ExamplePick {
  source?: ExampleSource;
  material_id?: number;
  key?: string;
  text: string;
  /** 單字學習單: the word it was found for. */
  word?: string;
  /** 加入來源註記: print where a sentence that is not an exam's comes from. */
  note?: boolean;
}

/** Who wrote a sentence that is not from an exam, and under what licence. */
export interface ExampleCredit {
  site: string;
  title: string | null;
  author: string;
  url: string;
  licence: string;
  licence_url: string | null;
  /** The licence or the site asks for the source to be named. */
  attribution: boolean;
}

/** A stored pick. */
export interface RealExample extends ExamplePick {
  source: ExampleSource;
  /** The paper; 0 when it is not from an exam. */
  material_id: number;
  /** "" for an exam. */
  key?: string;
  /** `question`: the whole question with its options. */
  kind: "sentence" | "question";
  /** The sentence has a gap the students fill. */
  blank: boolean;
  /** What is printed, e.g. 「114 統測」. */
  label: string;
  /** 「第 12 題」; "" when unknown. */
  no: string;
  note?: boolean;
  /** null for an exam. */
  credit?: ExampleCredit | null;
}

/** 每個層次的題數（0–12，合計 3–30）；有值時取代 `bloom` 與 `question_count` */
export type BloomCounts = Partial<Record<Bloom, number>>;

/** 需要配圖的位置：暖身活動、任務（閱讀任務或閱讀理解題的題目）、Exit ticket。 */
export type WsPicturePlace = "warmup" | "tasks" | "exit_ticket";

/** 老師要求某一區一定要有圖；`what` 是要畫什麼（≤120 字，""＝Manna 決定）。 */
export interface WsPictureAsk {
  place: WsPicturePlace;
  what: string;
}

/** 三個區塊的選取（規格 §5 的標籤，逐字）；都可以是空陣列。 */
export interface WorksheetSettings {
  student_tasks: string[];
  answer_formats: string[];
  generation: string[];
  levels: WsLevel[];
  minutes: number | null;
  // Phase 2.7 (Bloom). Servers since 0014 always send these; older stored data may not have them.
  /** 預設 "worksheet"（原本的流程） */
  output?: WsOutput;
  /** 目標層次，依 Bloom 順序、不重複；空陣列＝六個都要 */
  bloom?: Bloom[];
  /** 3–30；null＝閱讀理解題 8 題、差異化學習單 6 題 */
  question_count?: number | null;
  /** 每個層次的題數；有值時取代 bloom 與 question_count（大於 0 的層次就是要出的層次） */
  bloom_counts?: BloomCounts | null;
  /** true＝學習單不要 Exit ticket（課例 SOP 的產生設定） */
  skip_exit_ticket?: boolean;
  /** 內容目標（≤300，一行一項）：教師寫的或採用 Manna 草擬的，送給每一步的模型。舊資料的 objective 讀成這一欄 */
  content_objective?: string | null;
  /** 語言目標（≤300，一行一項） */
  language_objective?: string | null;
  /** 需要配圖的位置（一個位置最多一筆，依 warmup、tasks、exit_ticket）；沒有要求時沒有這一欄 */
  pictures?: WsPictureAsk[];
  /** 單字學習單要教的字，老師的順序；沒有時沒有這一欄 */
  words?: string[];
  /** 單字學習單的加選活動 */
  word_extras?: WsWordExtra[];
  /** 句型學習單 */
  pattern?: WsPatternAsk;
  /** 單字／句型學習單: the picked 例句. Saved: a full replacement; absent: unchanged. */
  real_examples?: RealExample[];
}

/** 教材接縫：產生器只認這個形狀。 */
export interface WorksheetMaterial {
  title: string;
  paragraphs: { id: string; text: string }[];
  source: {
    /** library：從教材庫選或上傳的那一份（`material_id`） */
    kind: "pasted" | "lesson_sop" | "library";
    lesson_id: number | null;
    material_version_no: number | null;
    note: string;
    /** 教材庫裡的那一份（檢視與註記用）；舊資料可能沒有 */
    material_id?: number | null;
    /** 只選要用的段落：這份學習單只用這些段落（教材庫那份的段落 id）；全部都用時沒有這一欄 */
    selected_ids?: string[];
    /** 教材庫那份有幾段（有 selected_ids 時才有） */
    total_paragraphs?: number;
  };
}

export interface WsObjective {
  id: string;
  type: ObjectiveKind;
  text: string;
  student_facing_en: string;
  origin: WsOrigin;
  sop_id: string | null;
}

export interface WsSeedTask {
  id: string;
  paragraph_ids: string[];
  function: InfoFunction | null;
  text: string;
  sop_block_id: string | null;
  sop_task_id: string | null;
}

/** 產生前可以編修的「帶入內容」。 */
export interface WorksheetBrief {
  tasks: WsSeedTask[];
  warmup: string[];
  vocabulary: string[];
  exit_ticket: { kind: ExitKind; text: string }[];
}

export interface WsVocab {
  word: string;
  /** 由伺服器查詞彙表；查不到是 null */
  level: number | null;
  /** 英文字義 */
  definition: string;
  context: string;
  paragraph_id: string | null;
  /** 作答指示裡的功能詞（compare、support your answer…；Key Vocabulary 的 Academic 欄，SIOP V2）；一般關鍵字沒有這一欄 */
  task_word?: boolean;
  /** 詞性（n.、v.、adj.、adv.、prep.、conj.、pron.、det.、aux.、interj.、phr.）；舊學習單沒有 */
  pos?: string;
  /** 中文字義；還沒有時沒有這一欄（印英文字義） */
  meaning_zh?: string;
}

/** Key Vocabulary 字義的語言：en（預設）、zh，或 both（先英文再中文） */
export type WsVocabLang = "en" | "zh" | "both";

/** 字詞表鷹架（Word bank）的一個字 */
export interface WsBankWord {
  word: string;
  pos?: string;
  /** 英文字義 */
  definition?: string;
  meaning_zh?: string;
  /** 老師勾選：學生版這個字旁邊也印字義 */
  show_meaning?: boolean;
}

/** 字詞表鷹架的字（每個字都印詞性；勾選的字才印字義）。純文字的字詞表由伺服器讀成這個；不是一串單字的（Linking words for …）沒有 */
export interface WsWordBank {
  /** 印出來的字義語言（預設 en；沒有 both） */
  lang?: Exclude<WsVocabLang, "both">;
  words: WsBankWord[];
}

export interface WsItem {
  id: string;
  answer_format: string | null;
  prompt: string;
  options: string[];
  /** 只出現在教師參考版 */
  answer: string;
  /** 只出現在教師參考版 */
  evidence: string;
  purpose: ExitKind | null;
  levels: WsLevel[];
  origin: WsOrigin;
  /** Bloom 認知層次；舊題目與未標的是 null。教師改的值由伺服器重新驗證。 */
  bloom?: Bloom | null;
  /** 提示或句型開頭：只印在基礎版（閱讀理解題，與改版前的分層練習） */
  hint?: string;
  /**
   * 這一題自己的句型框架：一小段學生可以照著說或寫的話（招呼、帶理由的回答、結尾，空格用 ___），
   * 印在題目下面。沒有時是空字串或沒有這個鍵（舊資料）。
   */
  frame?: string;
  /** Manna 給一般版的「怎麼開始」建議：只在編輯器顯示，老師按「加入」才成為 hint；不印出 */
  suggested_start?: string;
  /** 同上，「怎麼分享」（加入後成為 frame） */
  suggested_share?: string;
  /**
   * 差異化學習單：這一題在三個版本的支持、參考答案與評分說明（依版本順序）；其他題目是 []。
   * 舊資料沒有這個鍵。
   */
  tiers?: WsItemTier[];
  /**
   * 表格整理：學生要填的表格（欄名與空白列數）。沒有這個鍵時用題目裡列出的欄（"…: Who? / Why?"），
   * 沒有列出就是兩個沒有欄名的欄、3 列。換成別的作答方式時留著，只在表格整理印出。
   */
  table?: WsItemTable | null;
  /** 改成是非題時收起來的選項（True／False 取代了它們）；改回選擇題或配對題時放回去。不會印出。 */
  kept_options?: string[];
  suggested_option_indices?: number[];
  /**
   * 圖像組織：題目的圖表（只在 answer_format 是「圖像組織」時印出）。舊題目與手寫的題目沒有這個鍵，
   * 印成一個空白方框。
   */
  organizer?: WsOrganizer | null;
}

export interface WsItemTable {
  /** 1–6 欄；有任何欄名時第一列印欄名 */
  columns: string[];
  /** 欄名下方的空白列數，1–12 */
  rows: number;
  /**
   * 每一列要學生寫什麼或比較什麼（"Claim"、"Supporting detail"），印在第一欄；沒有（或全空白）就是
   * 沒有列標籤的空白列，舊的表格也沒有這個鍵。第 i 列用第 i 個，沒有對到的列不印標籤。
   * 學習單投影（sheet）裡有列標籤時，columns 多一個第一欄（放標籤的那一欄，欄名是 label_heading，通常空白）。
   */
  row_labels?: string[];
  /**
   * 列標籤那一欄的欄名（"Study Detail"）；沒有就不印。模型把它寫成第一個欄名時，檢查會移到這裡，
   * 不再多印一整欄空白（issue #289）。
   */
  label_heading?: string;
}

// ---- 圖像組織（docs/API.md「圖像組織」）----

/** 九種圖像組織；概念圖的一組關係是一個 section：label 是左邊的字，cells 依序是連接詞和右邊的字或想法 */
export type WsOrganizerType =
  | "t_chart"
  | "venn"
  | "sequence"
  | "cause_effect"
  | "problem_solution"
  | "story_map"
  | "kwl"
  | "mind_map"
  | "concept_map";

/** 一個空格：參考答案（只在教師版）與在 prefilled 版本的學生版預填的文字 */
export interface WsOrganizerCell {
  answer: string;
  given: string;
  /** 學生版印出 given 的版本（基礎版預填最多，T3）；空陣列＝都不預填 */
  prefilled: WsLevel[];
}

/** 一格：欄標題、方框標題或分支，和它的空格 */
export interface WsOrganizerSection {
  label: string;
  cells: WsOrganizerCell[];
}

export interface WsOrganizer {
  type: WsOrganizerType;
  /** 印在圖表上方（"" 不印） */
  title: string;
  /** 只有心智圖：中心詞 */
  center: string;
  sections: WsOrganizerSection[];
}

/** 投影裡的圖像組織（某個版本、某個對象） */
export interface WsSheetOrganizer {
  type: WsOrganizerType;
  /** "T-chart"…（無障礙文字） */
  name: string;
  title: string;
  center: string;
  sections: Array<{
    label: string;
    /** given：學生版預填的文字（"" 是空白）；answer：只有教師版，學生要寫的格子的參考答案 */
    cells: Array<{ given: string; answer?: string }>;
  }>;
}

/** 支持的形式，由多到少：預填克漏字 → 字庫 → 句型框架 → 句首 → 不給支持（SIOP T3） */
export type WsSupportKind = "cloze" | "word_bank" | "sentence_frame" | "sentence_starter" | "none";

/** 差異化學習單的一題在一個版本的部分 */
export interface WsItemTier {
  level: WsLevel;
  support_kind: WsSupportKind;
  /** 克漏字與句型框架挖空前的完整範句（只在教師端） */
  model_sentence: string;
  /** 印在題目下方，一行一項；空格是 ___ */
  support: string[];
  word_bank: string[];
  /** 這個版本預期的答案（只在教師參考版） */
  answer: string;
  /** 這個版本的評分說明（中文，只在教師參考版） */
  scoring: string;
  /** 這個版本自己的題目用字；沒有時用題目的 */
  prompt?: string;
  /** 這個版本的選項用字（數目與順序同題目）；沒有時用題目的 */
  options?: string[];
  /** 怎麼開始：引導小問題，一行一個（只有基礎版） */
  start?: string[];
  /** 怎麼分享：分享句型（開場、空格、感謝詞） */
  share?: string;
}

export interface WsScaffold {
  id: string;
  type: WsScaffoldType;
  kind: string;
  content: string;
  steps: string[];
  levels: WsLevel[];
  /** 系統自動加入的程序鷹架 */
  auto: boolean;
  origin: WsOrigin;
  /** 印在它上面的標題（照版型產生時是原學習單的標題）；沒有時印種類的英文標題 */
  heading?: string;
  /** 字詞表鷹架的字與詞性、字義；其他鷹架沒有 */
  bank?: WsWordBank;
  /** 需要老師確認的步驟（細節在這一區的題目裡找不到，#584）；不印出 */
  review?: string[];
}

export interface WsSynonymChoice {
  word: string;
  meaning_zh: string;
  level: number | null;
  verified: boolean;
}

export interface WsSynonymReview {
  word: string;
  meaning_zh: string;
  level: number | null;
  context: string;
  similar: WsSynonymChoice[];
  opposite: WsSynonymChoice[];
}

export interface WsBlock {
  /** 編輯器待選的同反義建議。確認前不列印。 */
  synonym_review?: WsSynonymReview[];
  id: string;
  /** 單字學習單的區塊才有 */
  word_step?: WsWordStep;
  /** 句型學習單的區塊才有 */
  pattern_step?: WsPatternStep;
  kind: WsBlockKind;
  enabled: boolean;
  title: string;
  instructions: string;
  paragraph_ids: string[];
  info_function: InfoFunction | null;
  student_tasks: string[];
  objective_ids: string[];
  vocabulary: WsVocab[];
  items: WsItem[];
  scaffolds: WsScaffold[];
  teacher_notes: string;
  origin: WsOrigin;
  message: string | null;
  sop_block_id: string | null;
  /** The template section this block was generated from; keep it when saving (regenerate uses it). */
  template_section_id?: string | null;
  /** The teacher's own material this block's questions were written from. */
  supplied_material?: { material_id: number; title: string } | null;
  /** 舊的 Bloom 學習單用區塊上的認知層次區分版本。 */
  bloom?: Bloom | null;
  /** 完整學習單逐段任務的階段：示範 → 共同練習 → 同儕練習 → 獨立應用（SIOP Q4）；其他沒有這一欄 */
  practice?: WsPractice;
  /** 這一區需要的圖（最多 2 個；伺服器寫的，存檔時原樣送回）。沒有時沒有這個欄位。 */
  image_slots?: WsImageSlot[];
  /** 詞彙級別檢查「提供字義」：印在這一區最後的 Glossary，各自標出印在哪些版本。沒有時沒有這個欄位；存檔時原樣送回。 */
  glosses?: WsGloss[];
  /** 被刪掉的字詞表各列（老師按「刪除」、或請 Manna 拿掉）；「恢復字詞表」用它放回來。沒有時沒有這個欄位；存檔時原樣送回。 */
  vocabulary_removed?: WsVocab[];
  /** 被刪掉的鷹架（老師按「刪除」）；「恢復」用它放回來。沒有時沒有這個欄位；存檔時原樣送回。 */
  scaffolds_removed?: WsScaffold[];
}

/** 把素材交給 Manna: a material already in the library, or the material the teacher pastes for this block. */
export type SuppliedMaterialBody = { material_id: number } | { material: { title: string; text: string } };

/** Glossary 的一筆（詞彙級別檢查「提供字義」） */
export interface WsGloss {
  /** 原形，例如 abandon */
  word: string;
  /** 詞性（v.、adj.…），可以是 "" */
  pos: string;
  meaning_zh: string;
  /** 第 1 到目標級別以內的簡短英文解釋，可以是 "" */
  definition_en: string;
  levels: WsLevel[];
  origin: WsOrigin;
}

// ---- 學習單的圖片（docs/API.md「學習單的圖片」）----

/** photo_needed 只出現在舊的學習單（以前「需要真實照片、不產圖」的位置）；現在所有位置都會產圖 */
export type WsImageSlotKind = "scene" | "object" | "icon" | "photo_needed";

/** 區塊裡的一個圖片位置（寫區塊的模型一起寫的） */
export interface WsImageSlot {
  id: string;
  kind: WsImageSlotKind;
  /** 給老師看：這張圖在這裡做什麼 */
  purpose_zh: string;
  /** 給產圖模型的畫面描述 */
  prompt_en: string;
  alt_en: string;
  /** 印在圖下方（"" 表示沒有） */
  caption: string;
}

/** removed：老師拿掉了（不印）；skipped：沒有送去產圖（產圖沒開、沒有檔案儲存、到上限；舊學習單的「需要真實照片」） */
export type WsImageStatus = "queued" | JobStatus | "skipped" | "removed";

export type WsImageSource = "generated" | "upload" | "none";

/** 一個圖片位置目前的圖 */
export interface WsSlotImage {
  slot_id: string;
  block_id: string;
  status: WsImageStatus;
  source: WsImageSource;
  /** done 時：GET /api/worksheets/:id/images/:image_id */
  image_id: number | null;
  width: number | null;
  height: number | null;
  /** 為什麼沒有圖（給老師看） */
  message: string | null;
  updated_at: string;
}

export interface WorksheetImages {
  /** 這個環境有沒有開 AI 產圖 */
  enabled: boolean;
  /** 這份學習單還能重畫幾次 */
  regenerations_left: number;
  slots: WsSlotImage[];
}

/** 學習單投影裡的一張圖（或空框） */
export interface WsSheetImage {
  slot_id: string;
  status: Exclude<WsImageStatus, "removed">;
  image_id: number | null;
  width: number | null;
  height: number | null;
  alt: string;
  caption: string;
  /** AI 產生的圖（教師版標「AI 生成」） */
  ai_generated: boolean;
  /** 只有教師版：這張圖的用途 */
  purpose?: string;
  /** 只有教師版：為什麼沒有圖 */
  message?: string | null;
}

export type WsPractice = "model" | "guided" | "peer" | "independent";

export type WsAutoField = "student_tasks" | "answer_formats" | "generation" | "levels" | "minutes";

export interface WsChosen {
  settings: WorksheetSettings;
  auto: WsAutoField[];
  item_budget: number;
  reasons: string[];
}

export interface WorksheetContent {
  objectives: WsObjective[];
  show_objectives: boolean;
  blocks: WsBlock[];
  levels: WsLevel[];
  /** 學生版代碼的順序（T9）：第一個印「Version A」…；差異化學習單產生時隨機排，舊學習單沒有這個鍵（依 levels） */
  student_order?: WsLevel[];
  /** 「差異化學習單」做基礎版和進階版時的版本號；沒做過沒有這個鍵 */
  differentiated_from?: number;
  /** 字詞表放在學習單最後：每一區的字詞表合成一張，印在最後一區之後（預設印在各區裡）；沒有這個鍵就是各區裡 */
  vocabulary_at_end?: boolean;
  /** Key Vocabulary 印哪一種字義：沒有這個鍵就是英文 */
  vocabulary_language?: WsVocabLang;
  /** 差異化學習單：自己選了字義語言的版本；沒列出的版本照 vocabulary_language（讀的時候用 `vocabLanguage`） */
  vocabulary_language_by_level?: Partial<Record<WsLevel, WsVocabLang>>;
  chosen: WsChosen | null;
  notices: string[];
  /** 依班級特性做的安排與理由（#635）；班級沒有寫特性時沒有這個鍵。只給老師看 */
  class_design?: WsClassDesign;
}

export interface WsClassDesign {
  steps_zh: string;
  grouping_zh: string;
  share_zh: string;
  /** 給老師的一句設計理由 */
  reason_zh: string;
}

/** `template`: one job for a whole template generation (or one template block regenerate). */
export type WsJobStep = "tasks" | "warmup" | "scaffolds" | "exit_ticket" | "template" | "bloom" | "bloom_check" | "differentiate" | "words" | "pattern";

export type WsJobOutcome = "shown" | "blocked" | "timeout" | "error" | "disabled" | "skipped";

export interface WsJob {
  id: number;
  worksheet_id: number;
  run_no: number;
  step: WsJobStep;
  block_id: string | null;
  status: "queued" | "running" | "done";
  outcome: WsJobOutcome | null;
  phase: string;
  message: string | null;
  interaction_id: number | null;
  context: AiContextItem[];
  started_at: string | null;
  finished_at: string | null;
}

export interface WorksheetSummary {
  id: number;
  title: string;
  entry?: string | null;
  filename: string;
  lesson: { id: number; title: string; unit_id: number; unit_title: string } | null;
  class_id: number | null;
  generated: boolean;
  /** 在社群分享中（主持人隱藏時也是 true）；我的備課顯示「已分享」 */
  shared?: boolean;
  levels: WsLevel[];
  version_no: number;
  created_at: string;
  updated_at: string;
  /** 從哪一次備課對話產生（docs: 備課對話） */
  prep_session_id: number | null;
}

export interface WorksheetState extends WorksheetSummary {
  material: WorksheetMaterial;
  material_exam?: MaterialExam | null;
  settings: WorksheetSettings;
  /** 系統建議的（畫面上打星號） */
  suggested: WorksheetSettings;
  brief: WorksheetBrief;
  versions_count: number;
  saved_at: string;
  content: WorksheetContent;
  jobs: WsJob[];
  running: boolean;
  /** 最近一次產生的步驟（docs/API.md「產生進度」）；在進度功能之前產生的、或還沒產生過是 null */
  progress: RunProgress | null;
  /** 有上一版可以復原的區塊 id */
  undoable: string[];
  sop_sync: { linked: boolean; changes: number };
  /** 照哪個版型產生（docs/api/worksheets.md 「Phase 2.5：我的學習單版型」） */
  template: WsTemplateRef | null;
  /** 給 Manna 的要求（≤2000），送給每一步的模型 */
  request: string;
  /** 各圖片位置目前的圖 */
  images: WorksheetImages;
  /** 「改編自 …」：拿社群裡別人分享的學習單改的；原件還在分享、開關也開著時才有，否則是 null */
  remixed_from: CommunityRemixSource | null;
  /** 挑大題合成的學習單：仍在分享的來源（依合成順序）；其他是 [] */
  composed_from: CommunityRemixSource[];
  /** 合成的學習單：各區塊的來源（只列最新版本裡還有的區塊；別人的來源只在仍分享時列出） */
  block_sources: WsBlockSource[];
  /** 現在打得開原作者紀錄的區塊（`own`：裡面有她自己寫的說明） */
  explanations?: { block_id: string; own: boolean }[];
  /** 「回到初稿檢核」：由初稿檢核「轉入學習單」做出來的，那份初稿檢核還在時才有，否則是 null */
  draft_review: WorksheetDraftReview | null;
}

/** 合成的學習單裡一個區塊的來源（「來源：…」那一行） */
export interface WsBlockSource {
  block_id: string;
  id: number;
  title: string;
  /** 別人的來源：作者的代號、「王老師」或「一位老師」；自己的來源沒有這個鍵 */
  owner_name?: string;
  /** 別人的來源：名字連到的名片；匿名時是 null */
  owner_key?: string | null;
  is_mine: boolean;
}


export type WorksheetPolishTarget =
  | { field: "instructions"; block_id: string }
  | { field: "prompt"; block_id: string; item_id: string }
  | { field: "block_title"; block_id: string }
  | { field: "item_support"; block_id: string; item_id: string; kind: "hint" | "frame" }
  | { field: "objective"; objective_id: string }
  | { field: "objective_setting"; kind: ObjectiveKind };

export interface WorksheetPolishPreview {
  id: number;
  original: string;
  suggestion: string;
}

export type WorksheetPolishDecision =
  | { choice: "adopt" | "reject" }
  | { choice: "revise"; text: string };
